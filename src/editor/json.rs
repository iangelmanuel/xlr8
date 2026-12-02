//! JSON lexer of the `config.json` editor (SPEC 10): token kinds for the
//! highlighting and the line of a key path (`font.size`,
//! `profiles[2].command`) for the diagnostics. Tolerant: text being typed
//! never panics, unknown characters become `Invalid` tokens.

use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonKind {
    /// A string followed by `:`.
    Key,
    String,
    Number,
    /// `true`, `false`, `null`.
    Keyword,
    /// `{ } [ ] : ,`
    Punct,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonToken {
    pub range: Range<usize>,
    pub kind: JsonKind,
}

/// Tokens of `text` in order (whitespace skipped).
pub fn lex(text: &str) -> Vec<JsonToken> {
    let bytes = text.as_bytes();
    let mut tokens: Vec<JsonToken> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        let start = i;
        let kind = match b {
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
                continue;
            }
            b'{' | b'}' | b'[' | b']' | b':' | b',' => {
                i += 1;
                if b == b':' {
                    // The string before a colon is a key.
                    if let Some(last) = tokens.last_mut()
                        && last.kind == JsonKind::String
                    {
                        last.kind = JsonKind::Key;
                    }
                }
                JsonKind::Punct
            }
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\n' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                }
                i = i.min(bytes.len());
                JsonKind::String
            }
            b'-' | b'0'..=b'9' => {
                i += 1;
                while i < bytes.len()
                    && matches!(bytes[i], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                {
                    i += 1;
                }
                JsonKind::Number
            }
            b'a'..=b'z' | b'A'..=b'Z' => {
                while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                    i += 1;
                }
                match &text[start..i] {
                    "true" | "false" | "null" => JsonKind::Keyword,
                    _ => JsonKind::Invalid,
                }
            }
            _ => {
                // One whole (possibly multibyte) character.
                i += text[i..].chars().next().map_or(1, char::len_utf8);
                JsonKind::Invalid
            }
        };
        // Keep ranges on char boundaries (an escape at the very end).
        while !text.is_char_boundary(i) {
            i += 1;
        }
        tokens.push(JsonToken {
            range: start..i,
            kind,
        });
    }
    tokens
}

/// 0-based line of byte `at`.
pub fn line_of(text: &str, at: usize) -> usize {
    text.as_bytes()[..at.min(text.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
}

enum Frame {
    Object(Option<String>),
    Array(usize),
}

fn path_of(stack: &[Frame]) -> String {
    let mut out = String::new();
    for frame in stack {
        match frame {
            Frame::Object(Some(key)) => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            Frame::Object(None) => {}
            Frame::Array(i) => out.push_str(&format!("[{i}]")),
        }
    }
    out
}

/// Line of every key path of `text` (`font.size` → 3).
pub fn key_lines(text: &str) -> HashMap<String, usize> {
    let mut lines = HashMap::new();
    let mut stack: Vec<Frame> = Vec::new();
    for token in lex(text) {
        let slice = &text[token.range.clone()];
        match (token.kind, slice) {
            (JsonKind::Punct, "{") => stack.push(Frame::Object(None)),
            (JsonKind::Punct, "[") => stack.push(Frame::Array(0)),
            (JsonKind::Punct, "}" | "]") => {
                stack.pop();
            }
            (JsonKind::Punct, ",") => match stack.last_mut() {
                Some(Frame::Array(i)) => *i += 1,
                Some(Frame::Object(key)) => *key = None,
                None => {}
            },
            (JsonKind::Key, _) => {
                let name = serde_json::from_str::<String>(slice)
                    .unwrap_or_else(|_| slice.trim_matches('"').to_owned());
                if let Some(Frame::Object(key)) = stack.last_mut() {
                    *key = Some(name);
                }
                lines
                    .entry(path_of(&stack))
                    .or_insert_with(|| line_of(text, token.range.start));
            }
            _ => {}
        }
    }
    lines
}

/// Line of the key at `path`, else of its nearest parent that exists,
/// else 0 (the first line).
pub fn path_line(text: &str, path: &str) -> usize {
    let lines = key_lines(text);
    let mut path = path.to_owned();
    loop {
        if path.is_empty() {
            return 0;
        }
        if let Some(&line) = lines.get(&path) {
            return line;
        }
        // Drop the last segment: `.key` or `[i]`.
        let cut = path.rfind(['.', '[']).unwrap_or(0);
        path.truncate(cut);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(JsonKind, &str)> {
        lex(text)
            .into_iter()
            .map(|t| (t.kind, &text[t.range]))
            .collect()
    }

    #[test]
    fn lexes_every_token_kind() {
        use JsonKind::*;
        assert_eq!(
            kinds(r#"{ "a": "x\"y", "n": -1.5e3, "b": [true, null] }"#),
            [
                (Punct, "{"),
                (Key, r#""a""#),
                (Punct, ":"),
                (String, r#""x\"y""#),
                (Punct, ","),
                (Key, r#""n""#),
                (Punct, ":"),
                (Number, "-1.5e3"),
                (Punct, ","),
                (Key, r#""b""#),
                (Punct, ":"),
                (Punct, "["),
                (Keyword, "true"),
                (Punct, ","),
                (Keyword, "null"),
                (Punct, "]"),
                (Punct, "}"),
            ]
        );
    }

    #[test]
    fn broken_text_never_panics() {
        use JsonKind::*;
        assert_eq!(kinds(r#""open"#), [(String, r#""open"#)]);
        assert_eq!(kinds("\"esc\\"), [(String, "\"esc\\")]);
        assert_eq!(
            kinds("tru€ /"),
            [(Invalid, "tru"), (Invalid, "€"), (Invalid, "/")]
        );
        assert_eq!(
            kinds("\"a\nb\""),
            [(String, "\"a"), (Invalid, "b"), (String, "\"")]
        );
    }

    const DOC: &str = r#"{
  "version": 1,
  "font": {
    "size": 500
  },
  "profiles": [
    { "name": "a" },
    {
      "name": "b",
      "command": "bash"
    }
  ],
  "keybindings": { "windows": { "new_tab": null } }
}"#;

    #[test]
    fn paths_map_to_their_key_line() {
        assert_eq!(path_line(DOC, "font.size"), 3);
        assert_eq!(path_line(DOC, "font"), 2);
        assert_eq!(path_line(DOC, "profiles[0].name"), 6);
        assert_eq!(path_line(DOC, "profiles[1].command"), 9);
        assert_eq!(path_line(DOC, "keybindings.windows.new_tab"), 12);
    }

    #[test]
    fn missing_paths_use_the_nearest_parent_or_the_first_line() {
        assert_eq!(path_line(DOC, "font.weight"), 2);
        assert_eq!(
            path_line(DOC, "profiles[1].args"),
            5,
            "no key for [1]: profiles"
        );
        assert_eq!(path_line(DOC, "nope.deeper"), 0);
        assert_eq!(path_line(DOC, ""), 0);
    }
}
