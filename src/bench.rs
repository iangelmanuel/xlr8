//! `xlr8 --bench`: dumps a deterministic 100 MB file through the real PTY and
//! measures throughput and frame times. `xlr8 --bench drawing` (SPEC 11)
//! does the same with box drawing, block, mosaic, Braille and Powerline
//! characters, and reports the first-use rasterizing times. `xlr8 --bench
//! typing` (SPEC 12) injects key presses into the input editor and then in
//! classic mode, and measures from each key event to the `present` of the
//! frame that shows it.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use portable_pty::CommandBuilder;
use serde::Serialize;

use crate::session::BENCH_DONE_TITLE;

/// Size of the bench file: 100 MB (decimal).
pub const BENCH_BYTES: u64 = 100_000_000;

/// Which bench `--bench` runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BenchKind {
    /// `--bench` (SPEC 02): words, colors, attributes and CJK.
    Throughput,
    /// `--bench drawing` (SPEC 11): the built-in drawing characters.
    Drawing,
    /// `--bench typing` (SPEC 12): key-to-present latency.
    Typing,
}

impl BenchKind {
    /// Name of the bench file in the temp directory (`None`: the bench
    /// dumps no file).
    fn file_name(self) -> Option<&'static str> {
        match self {
            Self::Throughput => Some("xlr8-bench-100mb.txt"),
            Self::Drawing => Some("xlr8-bench-drawing-100mb.txt"),
            Self::Typing => None,
        }
    }
}

/// Printable keys injected by `--bench typing` in each mode.
pub const TYPING_PRINTABLE: usize = 2_000;
/// Backspaces injected by `--bench typing` in each mode: one after every
/// tenth printable key.
pub const TYPING_BACKSPACES: usize = 200;

/// One key injected by `--bench typing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BenchKey {
    Char(char),
    Backspace,
}

/// The deterministic key sequence of `--bench typing`: lowercase letters
/// and digits, with a Backspace after every tenth one.
pub fn typing_keys() -> Vec<BenchKey> {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = Lcg(SEED);
    let mut keys = Vec::with_capacity(TYPING_PRINTABLE + TYPING_BACKSPACES);
    for i in 1..=TYPING_PRINTABLE {
        let c = CHARS[rng.below(CHARS.len() as u32) as usize];
        keys.push(BenchKey::Char(char::from(c)));
        if i % (TYPING_PRINTABLE / TYPING_BACKSPACES) == 0 {
            keys.push(BenchKey::Backspace);
        }
    }
    keys
}

/// Code point ranges drawn in code (SPEC 11), used by the drawing bench.
const DRAWING_RANGES: [(u32, u32); 6] = [
    (0x2500, 0x257F),
    (0x2580, 0x259F),
    (0x2800, 0x28FF),
    (0xE0B0, 0xE0BF),
    (0x1FB00, 0x1FB8B),
    (0x1CD00, 0x1CDE5),
];

/// LCG seed; changing it changes the file (and invalidates old results).
const SEED: u64 = 0x786c_7238_6265_6e63; // "xlr8benc"

/// Rough line length in tokens; lines wrap freely in the terminal.
const TOKENS_PER_LINE: u32 = 14;

/// Instant `main` started, for `first_frame_ms`.
static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Records the process start; call first thing in `main`.
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

/// Time since [`mark_process_start`] (zero if it was never called).
pub fn since_process_start() -> Duration {
    PROCESS_START.get().map_or(Duration::ZERO, Instant::elapsed)
}

/// Per-frame CPU time: instance rebuild plus `RedrawRequested` → `present()`.
#[derive(Debug, Default)]
pub struct FrameStats {
    samples: Vec<Duration>,
}

impl FrameStats {
    pub fn push(&mut self, sample: Duration) {
        self.samples.push(sample);
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn mean(&self) -> Duration {
        let count = u32::try_from(self.samples.len()).unwrap_or(u32::MAX);
        if count == 0 {
            return Duration::ZERO;
        }
        self.samples.iter().sum::<Duration>() / count
    }

    /// 99th percentile, nearest-rank method.
    pub fn p99(&self) -> Duration {
        let mut sorted = self.samples.clone();
        sorted.sort_unstable();
        let Some(last) = sorted.len().checked_sub(1) else {
            return Duration::ZERO;
        };
        let rank = (sorted.len() * 99).div_ceil(100);
        sorted[rank.saturating_sub(1).min(last)]
    }

    pub fn max(&self) -> Duration {
        self.samples.iter().copied().max().unwrap_or_default()
    }
}

/// Result of one bench run, written as `xlr8-bench-<unix_secs>.json`.
#[derive(Debug, Serialize)]
pub struct BenchReport {
    pub kind: BenchKind,
    pub version: String,
    pub os: String,
    pub adapter: String,
    pub backend: String,
    pub present_mode: String,
    pub grid: [usize; 2],
    pub bytes: u64,
    pub seconds: f64,
    pub mb_per_s: f64,
    pub frames: usize,
    pub frame_mean_ms: f64,
    pub frame_p99_ms: f64,
    pub frame_max_ms: f64,
    /// `font.builtin_box_drawing` during the run.
    pub builtin_box_drawing: bool,
    /// Mean first-use time (lookup, rasterizing and upload) of a built-in
    /// drawing glyph, in microseconds.
    pub raster_builtin_us: f64,
    /// Mean first-use time (shaping, rasterizing and upload) of a font
    /// glyph, in microseconds.
    pub raster_font_us: f64,
    /// From process start to the first `present`.
    pub first_frame_ms: f64,
    /// `--bench typing` only (0 otherwise): key event to the `present` of
    /// the frame that shows it, in the input editor.
    pub key_to_present_editor_ms_mean: f64,
    pub key_to_present_editor_ms_p99: f64,
    /// Same, in classic mode (the key goes through the PTY and the shell
    /// echoes it).
    pub key_to_present_classic_ms_mean: f64,
    pub key_to_present_classic_ms_p99: f64,
}

impl BenchReport {
    /// Writes the report to `xlr8-bench-<unix_secs>.json` in the current
    /// directory and returns its path.
    pub fn write(&self) -> io::Result<PathBuf> {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let path = PathBuf::from(format!("xlr8-bench-{secs}.json"));
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(&path, json)?;
        Ok(path)
    }
}

/// Milliseconds as `f64`, for the report.
pub fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Path of the bench file of `kind`, generating it if it is missing or has
/// the wrong size. `None` for a bench without a file.
pub fn prepare_file(kind: BenchKind) -> io::Result<Option<PathBuf>> {
    let Some(name) = kind.file_name() else {
        return Ok(None);
    };
    let path = std::env::temp_dir().join(name);
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() == BENCH_BYTES => {
            log::info!("bench: reusing {}", path.display());
        }
        _ => {
            log::info!("bench: generating {}", path.display());
            let mut out = BufWriter::with_capacity(1 << 20, File::create(&path)?);
            match kind {
                BenchKind::Throughput => generate(&mut out, BENCH_BYTES)?,
                BenchKind::Drawing => generate_drawing(&mut out, BENCH_BYTES)?,
                BenchKind::Typing => return Ok(None),
            }
            out.flush()?;
        }
    }
    Ok(Some(path))
}

/// Command that dumps `file` through the PTY.
pub fn command(file: &Path) -> CommandBuilder {
    #[cfg(windows)]
    {
        let mut cmd = CommandBuilder::new("cmd.exe");
        cmd.arg("/c");
        cmd.arg("type");
        cmd.arg(file);
        cmd
    }
    #[cfg(not(windows))]
    {
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.arg("-c");
        cmd.arg(format!("cat '{}'", file.display()));
        cmd
    }
}

/// Writes exactly `size` bytes of deterministic terminal output: ASCII
/// words, SGR 16/256/truecolor colors, attributes and CJK text, ending with
/// the bench sentinel title. `size` must leave room for the final reset and
/// sentinel.
pub fn generate(out: &mut impl Write, size: u64) -> io::Result<()> {
    generate_lines(out, size, push_line)
}

/// Like [`generate`], with lines of characters from every built-in drawing
/// range (SPEC 11) in 256-color and truecolor SGR, plus some plain words.
pub fn generate_drawing(out: &mut impl Write, size: u64) -> io::Result<()> {
    generate_lines(out, size, push_drawing_line)
}

/// Writes exactly `size` bytes of lines made by `push`, then the sentinel.
fn generate_lines(
    out: &mut impl Write,
    size: u64,
    push: fn(&mut Lcg, &mut Vec<u8>),
) -> io::Result<()> {
    let tail = sentinel();
    let budget = size
        .checked_sub(tail.len() as u64)
        .ok_or_else(|| io::Error::other("bench size too small"))?;
    let mut rng = Lcg(SEED);
    let mut line = Vec::with_capacity(4096);
    let mut written = 0u64;
    loop {
        line.clear();
        push(&mut rng, &mut line);
        if written + line.len() as u64 > budget {
            break;
        }
        out.write_all(&line)?;
        written += line.len() as u64;
    }
    // Pad with plain text so the file ends exactly at `size`.
    let pad = usize::try_from(budget - written).map_err(io::Error::other)?;
    out.write_all(&vec![b'x'; pad])?;
    out.write_all(&tail)
}

/// Attribute reset, newline and the OSC 2 sentinel title.
fn sentinel() -> Vec<u8> {
    let mut tail = b"\x1b[0m\r\n\x1b]2;".to_vec();
    tail.extend_from_slice(BENCH_DONE_TITLE.as_bytes());
    tail.push(0x07);
    tail
}

/// 64-bit LCG (Knuth's MMIX constants); output from the high bits.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }

    fn byte(&mut self) -> u8 {
        (self.next() & 0xff) as u8
    }
}

fn push_line(rng: &mut Lcg, line: &mut Vec<u8>) {
    for token in 0..TOKENS_PER_LINE {
        if token > 0 {
            line.push(b' ');
        }
        match rng.below(10) {
            0..=4 => push_word(rng, line),
            5 => {
                // SGR 16: normal (30-37) or bright (90-97) foreground.
                let base = if rng.below(2) == 0 { 30 } else { 90 };
                push_sgr(line, &[base + rng.below(8) as u8]);
                push_word(rng, line);
                line.extend_from_slice(b"\x1b[39m");
            }
            6 => {
                line.extend_from_slice(b"\x1b[38;5;");
                push_u8(line, rng.byte());
                line.push(b'm');
                push_word(rng, line);
                line.extend_from_slice(b"\x1b[39m");
            }
            7 => {
                // Truecolor foreground and background.
                for (lead, rgb) in [(b"38", rng_rgb(rng)), (b"48", rng_rgb(rng))] {
                    line.extend_from_slice(b"\x1b[");
                    line.extend_from_slice(lead);
                    line.extend_from_slice(b";2");
                    for c in rgb {
                        line.push(b';');
                        push_u8(line, c);
                    }
                    line.push(b'm');
                }
                push_word(rng, line);
                line.extend_from_slice(b"\x1b[0m");
            }
            8 => {
                const ATTRS: [u8; 7] = [1, 2, 3, 4, 7, 8, 9];
                push_sgr(line, &[ATTRS[rng.below(ATTRS.len() as u32) as usize]]);
                push_word(rng, line);
                line.extend_from_slice(b"\x1b[0m");
            }
            _ => {
                // 2-4 CJK ideographs (wide, 3 bytes each in UTF-8).
                for _ in 0..2 + rng.below(3) {
                    let c = char::from_u32(0x4e00 + rng.below(0x5000)).unwrap_or('字');
                    let mut buf = [0; 4];
                    line.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                }
            }
        }
    }
    line.extend_from_slice(b"\x1b[0m\r\n");
}

fn push_drawing_line(rng: &mut Lcg, line: &mut Vec<u8>) {
    for token in 0..TOKENS_PER_LINE {
        if token > 0 && rng.below(4) == 0 {
            line.push(b' ');
        }
        if rng.below(8) == 0 {
            push_word(rng, line);
            continue;
        }
        // A run of 3-10 characters from one range, sometimes colored.
        let color = rng.below(3);
        match color {
            0 => {}
            1 => {
                line.extend_from_slice(b"\x1b[38;5;");
                push_u8(line, rng.byte());
                line.push(b'm');
            }
            _ => {
                for (lead, rgb) in [(b"38", rng_rgb(rng)), (b"48", rng_rgb(rng))] {
                    line.extend_from_slice(b"\x1b[");
                    line.extend_from_slice(lead);
                    line.extend_from_slice(b";2");
                    for c in rgb {
                        line.push(b';');
                        push_u8(line, c);
                    }
                    line.push(b'm');
                }
            }
        }
        let (first, last) = DRAWING_RANGES[rng.below(DRAWING_RANGES.len() as u32) as usize];
        for _ in 0..3 + rng.below(8) {
            let c = char::from_u32(first + rng.below(last - first + 1)).unwrap_or('█');
            let mut buf = [0; 4];
            line.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
        if color != 0 {
            line.extend_from_slice(b"\x1b[0m");
        }
    }
    line.extend_from_slice(b"\x1b[0m\r\n");
}

fn rng_rgb(rng: &mut Lcg) -> [u8; 3] {
    [rng.byte(), rng.byte(), rng.byte()]
}

fn push_word(rng: &mut Lcg, line: &mut Vec<u8>) {
    for _ in 0..2 + rng.below(9) {
        line.push(b'a' + rng.below(26) as u8);
    }
}

fn push_sgr(line: &mut Vec<u8>, params: &[u8]) {
    line.extend_from_slice(b"\x1b[");
    for (i, p) in params.iter().enumerate() {
        if i > 0 {
            line.push(b';');
        }
        push_u8(line, *p);
    }
    line.push(b'm');
}

/// Decimal digits of `n`, without allocating.
fn push_u8(line: &mut Vec<u8>, n: u8) {
    if n >= 100 {
        line.push(b'0' + n / 100);
    }
    if n >= 10 {
        line.push(b'0' + (n / 10) % 10);
    }
    line.push(b'0' + n % 10);
}

#[cfg(test)]
mod tests {
    use std::hash::{DefaultHasher, Hasher};

    use super::*;

    /// Counts and hashes everything written to it.
    struct HashSink {
        hasher: DefaultHasher,
        len: u64,
        tail: Vec<u8>,
    }

    impl Write for HashSink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.hasher.write(buf);
            self.len += buf.len() as u64;
            self.tail.extend_from_slice(buf);
            let keep = self.tail.len().saturating_sub(64);
            self.tail.drain(..keep);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn digest(size: u64) -> (u64, u64, Vec<u8>) {
        let mut sink = HashSink {
            hasher: DefaultHasher::new(),
            len: 0,
            tail: Vec::new(),
        };
        generate(&mut sink, size).expect("generate");
        (sink.len, sink.hasher.finish(), sink.tail)
    }

    #[test]
    fn generator_is_exactly_100_mb_and_deterministic() {
        let (len_a, hash_a, tail) = digest(BENCH_BYTES);
        let (len_b, hash_b, _) = digest(BENCH_BYTES);
        assert_eq!(len_a, BENCH_BYTES);
        assert_eq!(len_b, BENCH_BYTES);
        assert_eq!(hash_a, hash_b);
        assert!(tail.ends_with(&sentinel()));
    }

    #[test]
    fn generator_covers_colors_attributes_and_cjk() {
        let mut out = Vec::new();
        generate(&mut out, 200_000).expect("generate");
        let text = String::from_utf8(out).expect("valid UTF-8");
        assert_eq!(text.len(), 200_000);
        for needle in [
            "\x1b[38;5;",
            "\x1b[38;2;",
            "\x1b[48;2;",
            "\x1b[1m",
            "\x1b[4m",
        ] {
            assert!(text.contains(needle), "missing {needle:?}");
        }
        assert!(text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
    }

    #[test]
    fn drawing_generator_covers_every_range() {
        let mut out = Vec::new();
        generate_drawing(&mut out, 400_000).expect("generate");
        assert_eq!(out.len(), 400_000);
        assert!(out.ends_with(&sentinel()));
        let text = String::from_utf8(out).expect("valid UTF-8");
        for (first, last) in DRAWING_RANGES {
            assert!(
                text.chars().any(|c| (first..=last).contains(&(c as u32))),
                "no U+{first:04X}..U+{last:04X}"
            );
        }
        for needle in ["\x1b[38;5;", "\x1b[38;2;", "\x1b[48;2;"] {
            assert!(text.contains(needle), "missing {needle:?}");
        }
        // Deterministic.
        let mut again = Vec::new();
        generate_drawing(&mut again, 400_000).expect("generate");
        assert_eq!(text.as_bytes(), again.as_slice());
    }

    #[test]
    fn drawing_bench_has_its_own_file() {
        assert_ne!(
            BenchKind::Drawing.file_name(),
            BenchKind::Throughput.file_name()
        );
        assert_eq!(BenchKind::Typing.file_name(), None);
        assert_eq!(
            serde_json::to_string(&BenchKind::Drawing).expect("json"),
            "\"drawing\""
        );
    }

    #[test]
    fn typing_keys_are_deterministic_with_backspaces() {
        let keys = typing_keys();
        assert_eq!(keys.len(), TYPING_PRINTABLE + TYPING_BACKSPACES);
        let backspaces = keys.iter().filter(|k| **k == BenchKey::Backspace).count();
        assert_eq!(backspaces, TYPING_BACKSPACES);
        assert!(keys.iter().all(|k| match k {
            BenchKey::Char(c) => c.is_ascii_alphanumeric(),
            BenchKey::Backspace => true,
        }));
        assert_eq!(keys[10], BenchKey::Backspace);
        assert_eq!(keys, typing_keys());
        assert_eq!(
            serde_json::to_string(&BenchKind::Typing).expect("json"),
            "\"typing\""
        );
    }

    #[test]
    fn p99_mean_and_max_of_known_sample() {
        let mut stats = FrameStats::default();
        // 1..=100 ms: nearest-rank p99 is the 99th value.
        for ms in 1..=100 {
            stats.push(Duration::from_millis(ms));
        }
        assert_eq!(stats.p99(), Duration::from_millis(99));
        assert_eq!(stats.max(), Duration::from_millis(100));
        assert_eq!(stats.mean(), Duration::from_micros(50_500));
        assert_eq!(stats.len(), 100);

        let mut small = FrameStats::default();
        small.push(Duration::from_millis(3));
        small.push(Duration::from_millis(9));
        assert_eq!(small.p99(), Duration::from_millis(9));
        assert_eq!(FrameStats::default().p99(), Duration::ZERO);
    }

    #[test]
    fn decimal_digits() {
        let mut out = Vec::new();
        for n in [0, 7, 42, 100, 255] {
            push_u8(&mut out, n);
            out.push(b',');
        }
        assert_eq!(out, b"0,7,42,100,255,");
    }
}
