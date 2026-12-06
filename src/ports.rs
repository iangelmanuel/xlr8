//! Browser preview (SPEC 14): local server URLs found in the output by the
//! reader thread, checked on the `port-probe` thread, and opened in the
//! system browser from the top bar's Browser button.
//!
//! Detection runs on every byte the reader gets, so it stays cheap: a
//! small state machine drops the escape sequences (Vite colors the port
//! inside the URL, so the raw bytes would not hold it) and copies plain
//! text by runs (`memchr`); a finished line is only parsed when it has a
//! `:` and one of the local hosts (`memmem`).

use std::sync::mpsc::Sender;

use memchr::memmem;

use crate::event::TabId;

/// Longest line kept; the rest of a longer line is dropped up to its `\n`.
pub const MAX_LINE: usize = 4 * 1024;

/// Hosts that mean "this machine". `0.0.0.0` and `[::]` (every interface)
/// open as `localhost`.
const HOSTS: [&[u8]; 5] = [b"localhost", b"127.0.0.1", b"0.0.0.0", b"[::1]", b"[::]"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Esc {
    Ground,
    /// After `ESC`.
    Escape,
    /// `ESC` followed by intermediates (`ESC ( B`).
    Intermediate,
    /// `ESC [` … final byte.
    Csi,
    /// `ESC ]` … `BEL` or `ESC \`.
    Osc,
    OscEnd,
    /// `ESC P`, `ESC X`, `ESC ^`, `ESC _` … `ESC \`.
    Str,
    StrEnd,
}

/// Strips escape sequences and splits the output into plain-text lines.
#[derive(Debug)]
pub struct PlainLineFilter {
    state: Esc,
    line: Vec<u8>,
    /// The current line passed [`MAX_LINE`]: dropped up to its `\n`.
    overflow: bool,
}

impl Default for PlainLineFilter {
    fn default() -> Self {
        Self {
            state: Esc::Ground,
            line: Vec::with_capacity(256),
            overflow: false,
        }
    }
}

impl PlainLineFilter {
    /// Feeds output bytes; `on_line` gets every finished line (without its
    /// `\n` nor `\r`).
    pub fn feed(&mut self, bytes: &[u8], mut on_line: impl FnMut(&[u8])) {
        let mut i = 0;
        while i < bytes.len() {
            if self.state == Esc::Ground {
                let rest = &bytes[i..];
                match memchr::memchr3(0x1b, b'\n', b'\r', rest) {
                    Some(at) => {
                        self.push_text(&rest[..at]);
                        match rest[at] {
                            0x1b => self.state = Esc::Escape,
                            b'\n' => self.end_line(&mut on_line),
                            _ => {} // `\r`
                        }
                        i += at + 1;
                    }
                    None => {
                        self.push_text(rest);
                        return;
                    }
                }
                continue;
            }
            self.escape_byte(bytes[i]);
            i += 1;
        }
    }

    fn push_text(&mut self, text: &[u8]) {
        if self.overflow || text.is_empty() {
            return;
        }
        if self.line.len() + text.len() > MAX_LINE {
            self.overflow = true;
            self.line.clear();
            return;
        }
        self.line.extend_from_slice(text);
    }

    fn end_line(&mut self, on_line: &mut impl FnMut(&[u8])) {
        if !self.overflow && !self.line.is_empty() {
            on_line(&self.line);
        }
        self.line.clear();
        self.overflow = false;
    }

    fn escape_byte(&mut self, b: u8) {
        self.state = match self.state {
            Esc::Ground => Esc::Ground,
            Esc::Escape => match b {
                b'[' => Esc::Csi,
                b']' => Esc::Osc,
                b'P' | b'X' | b'^' | b'_' => Esc::Str,
                0x20..=0x2f => Esc::Intermediate,
                _ => Esc::Ground,
            },
            Esc::Intermediate => match b {
                0x20..=0x2f => Esc::Intermediate,
                _ => Esc::Ground,
            },
            Esc::Csi => match b {
                0x1b => Esc::Escape,
                0x40..=0x7e => Esc::Ground,
                // CAN / SUB abort the sequence.
                0x18 | 0x1a => Esc::Ground,
                _ => Esc::Csi,
            },
            Esc::Osc => match b {
                0x07 => Esc::Ground,
                0x1b => Esc::OscEnd,
                _ => Esc::Osc,
            },
            Esc::OscEnd | Esc::StrEnd if b == b'\\' => Esc::Ground,
            // `ESC` then something else: a new sequence starts.
            Esc::OscEnd | Esc::StrEnd => {
                self.state = Esc::Escape;
                return self.escape_byte(b);
            }
            Esc::Str => match b {
                0x1b => Esc::StrEnd,
                0x07 => Esc::Ground,
                _ => Esc::Str,
            },
        };
    }
}

/// The local server URLs in a plain-text line: the URL to open (`http`
/// when it had no scheme, `0.0.0.0` and `[::]` as `localhost`, without
/// trailing punctuation) and its port. A port without a host (`port 3000`)
/// does not count.
pub fn scan_line(line: &[u8]) -> Vec<(String, u16)> {
    let mut found: Vec<(String, u16)> = Vec::new();
    if memchr::memchr(b':', line).is_none() {
        return found;
    }
    for host in HOSTS {
        for at in memmem::find_iter(line, host) {
            if let Some((url, port)) = parse_at(line, at, host) {
                if !found.iter().any(|(_, p)| *p == port) {
                    found.push((url, port));
                }
            }
        }
    }
    found
}

fn parse_at(line: &[u8], at: usize, host: &[u8]) -> Option<(String, u16)> {
    // An optional scheme right before the host.
    let before = &line[..at];
    let (scheme, start) = if before.ends_with(b"https://") {
        ("https", at - 8)
    } else if before.ends_with(b"http://") {
        ("http", at - 7)
    } else {
        ("http", at)
    };
    // Not part of a longer word or address (`1127.0.0.1`, `xlocalhost`).
    if start > 0 {
        let prev = line[start - 1];
        if prev.is_ascii_alphanumeric() || matches!(prev, b'.' | b'-' | b'_' | b'/' | b'@') {
            return None;
        }
    }
    let after = &line[at + host.len()..];
    let digits = after.strip_prefix(b":")?;
    let len = digits.iter().take_while(|b| b.is_ascii_digit()).count();
    if len == 0 || len > 5 {
        return None;
    }
    let port: u16 = std::str::from_utf8(&digits[..len]).ok()?.parse().ok()?;
    if port == 0 {
        return None;
    }
    let rest = &digits[len..];
    if rest.first().is_some_and(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let path_end = rest
        .iter()
        .position(|b| b.is_ascii_whitespace())
        .unwrap_or(rest.len());
    let path = std::str::from_utf8(&rest[..path_end]).unwrap_or("");
    let path = if path.starts_with('/') {
        crate::links::trim_url(path)
    } else {
        ""
    };
    let host = match host {
        b"0.0.0.0" | b"[::]" => "localhost",
        other => std::str::from_utf8(other).ok()?,
    };
    Some((format!("{scheme}://{host}:{port}{path}"), port))
}

/// What the reader sends to the `port-probe` thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeRequest {
    /// A local server URL appeared in the output of `tab`.
    Detected { tab: TabId, url: String, port: u16 },
}

/// The reader's side of the detection: the filter and where URLs go.
pub struct PortScanner {
    filter: PlainLineFilter,
    tab: TabId,
    tx: Sender<ProbeRequest>,
}

impl PortScanner {
    // Created by the app once the `port-probe` thread runs (step 14).
    #[allow(dead_code)]
    pub fn new(tab: TabId, tx: Sender<ProbeRequest>) -> Self {
        Self {
            filter: PlainLineFilter::default(),
            tab,
            tx,
        }
    }

    /// Feeds new output (after the shell marks were applied).
    pub fn feed(&mut self, bytes: &[u8]) {
        let (tab, tx) = (self.tab, &self.tx);
        self.filter.feed(bytes, |line| {
            for (url, port) in scan_line(line) {
                let _ = tx.send(ProbeRequest::Detected { tab, url, port });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(bytes: &[u8]) -> Vec<String> {
        let mut filter = PlainLineFilter::default();
        let mut out = Vec::new();
        filter.feed(bytes, |l| out.push(String::from_utf8_lossy(l).into_owned()));
        out
    }

    fn urls(output: &[u8]) -> Vec<(String, u16)> {
        let mut filter = PlainLineFilter::default();
        let mut out = Vec::new();
        filter.feed(output, |l| out.extend(scan_line(l)));
        out
    }

    fn url(s: &str, port: u16) -> (String, u16) {
        (s.to_owned(), port)
    }

    #[test]
    fn filter_strips_escapes_and_splits_lines() {
        let out = lines(
            b"\x1b[1;32mgreen\x1b[0m\r\n\x1b]0;title\x07plain\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\\n\x1bPdcs\x1b\\\x1b(Bafter\nlast",
        );
        assert_eq!(out, ["green", "plainlink", "after"]);
    }

    #[test]
    fn filter_keeps_state_across_reads() {
        let mut filter = PlainLineFilter::default();
        let mut out = Vec::new();
        for chunk in [
            &b"http://localhost:\x1b["[..],
            b"1m51",
            b"73\x1b[22",
            b"m/\n",
        ] {
            filter.feed(chunk, |l| out.push(String::from_utf8_lossy(l).into_owned()));
        }
        assert_eq!(out, ["http://localhost:5173/"]);
    }

    #[test]
    fn long_lines_are_dropped_up_to_their_end() {
        let mut long = vec![b'x'; MAX_LINE + 10];
        long.extend_from_slice(b" http://localhost:3000\nhttp://localhost:4000\n");
        assert_eq!(urls(&long), [url("http://localhost:4000", 4000)]);
    }

    #[test]
    fn vite_with_colors() {
        let out = b"\r\n  \x1b[32m\x1b[1mVITE\x1b[22m v5.2.0\x1b[39m  \x1b[2mready in \x1b[0m\x1b[1m312\x1b[22m\x1b[2m\x1b[0m ms\x1b[22m\r\n\r\n  \x1b[32m\xe2\x9e\x9c\x1b[39m  \x1b[1mLocal\x1b[22m:   \x1b[36mhttp://localhost:\x1b[1m5173\x1b[22m/\x1b[39m\r\n  \x1b[32m\xe2\x9e\x9c\x1b[39m  \x1b[1mNetwork\x1b[22m\x1b[2m: use \x1b[22m\x1b[1m--host\x1b[22m\x1b[2m to expose\x1b[22m\r\n";
        assert_eq!(urls(out), [url("http://localhost:5173/", 5173)]);
    }

    #[test]
    fn nextjs() {
        let out = b"  \xe2\x96\xb2 Next.js 14.2.3\n  - Local:        http://localhost:3000\n  - Environments: .env.local\n\n \xe2\x9c\x93 Ready in 1.8s\n";
        assert_eq!(urls(out), [url("http://localhost:3000", 3000)]);
    }

    #[test]
    fn axum_and_actix() {
        let axum = b"\x1b[2m2026-12-05T14:00:00.000Z\x1b[0m \x1b[32m INFO\x1b[0m \x1b[2mserver\x1b[0m\x1b[2m:\x1b[0m listening on 127.0.0.1:3000\n";
        assert_eq!(urls(axum), [url("http://127.0.0.1:3000", 3000)]);
        let actix = b"[2026-12-05T14:00:00Z INFO  actix_server::builder] starting 8 workers\n[2026-12-05T14:00:00Z INFO  actix_server::server] starting service: \"actix-web-service-0.0.0.0:8080\", workers: 8, listening on: 0.0.0.0:8080\n";
        assert_eq!(urls(actix), [url("http://localhost:8080", 8080)]);
    }

    #[test]
    fn python_http_server() {
        let out = b"Serving HTTP on 0.0.0.0 port 8000 (http://0.0.0.0:8000/) ...\n";
        assert_eq!(urls(out), [url("http://localhost:8000/", 8000)]);
    }

    #[test]
    fn ipv6_https_without_scheme_and_punctuation() {
        assert_eq!(
            urls(b"Listening on http://[::1]:4000\n"),
            [url("http://[::1]:4000", 4000)]
        );
        assert_eq!(
            urls(b"bound to [::]:9000, ready\n"),
            [url("http://localhost:9000", 9000)]
        );
        assert_eq!(
            urls(b"Open https://localhost:8443/app/index.html.\n"),
            [url("https://localhost:8443/app/index.html", 8443)]
        );
        assert_eq!(
            urls(b"Server running at localhost:5000.\n"),
            [url("http://localhost:5000", 5000)]
        );
        // Two servers on one line.
        assert_eq!(
            urls(b"api http://localhost:3001 web http://127.0.0.1:3000/\n"),
            [
                url("http://localhost:3001", 3001),
                url("http://127.0.0.1:3000/", 3000)
            ]
        );
    }

    #[test]
    fn lines_without_a_local_host() {
        for line in [
            &b"Compiled successfully in 1.2s"[..],
            b"Listening on port 3000",
            b"http://example.com:8080/",
            b"see https://docs.rs/localhostish:9",
            b"version 127.0.0.10:5 and 1127.0.0.1:80",
            b"localhost without a port",
            b"localhost:99999 is not a port",
            b"localhost:0",
            b"mylocalhost:3000",
            b"localhost:3000abc",
        ] {
            let mut line = line.to_vec();
            line.push(b'\n');
            assert!(urls(&line).is_empty(), "{}", String::from_utf8_lossy(&line));
        }
    }
}
