//! What the cursor is on, for `Tab` completion (SPEC 09): the token under
//! the cursor and the words before it in its pipeline segment, from the
//! editor's lexer ([`crate::editor::highlight::lex`]).

use std::ops::Range;

use crate::editor::highlight::{LexKind, is_env_assignment, lex};

/// Token under the cursor and its segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenContext {
    /// Byte range of the whole token (replaced on accept); empty at the
    /// cursor when the cursor is between tokens.
    pub replace: Range<usize>,
    /// What was typed of the token, up to the cursor, without its opening
    /// quote (or closing one).
    pub typed: String,
    /// Opening quote of the token, if quoted.
    pub quote: Option<char>,
    /// Words of the segment before the token, unquoted, without leading
    /// `NAME=value` assignments. Empty: the token is the command.
    pub words: Vec<String>,
}

impl TokenContext {
    /// The token is in command position (first word of its segment).
    pub fn is_command(&self) -> bool {
        self.words.is_empty()
    }

    /// Program of the segment (first word), when the token is an argument.
    pub fn program(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }
}

/// Context at byte `cursor` of `text`; `None` when `cursor` is out of range
/// or not on a character boundary.
pub fn analyze(text: &str, cursor: usize) -> Option<TokenContext> {
    if cursor > text.len() || !text.is_char_boundary(cursor) {
        return None;
    }
    let tokens = lex(text);
    // Token touching the cursor (cursor inside or right after it).
    let current = tokens.iter().position(|t| {
        matches!(t.kind, LexKind::Word | LexKind::Quoted) && t.start < cursor && cursor <= t.end
    });
    // Segment: tokens after the last command separator before the token.
    let limit = current.unwrap_or_else(|| tokens.iter().take_while(|t| t.end <= cursor).count());
    let seg_start = tokens[..limit]
        .iter()
        .rposition(|t| {
            matches!(
                t.kind,
                LexKind::Newline
                    | LexKind::Operator {
                        starts_command: true
                    }
            )
        })
        .map_or(0, |i| i + 1);
    let mut words = Vec::new();
    for t in &tokens[seg_start..limit] {
        let raw = &text[t.start..t.end];
        match t.kind {
            LexKind::Word if words.is_empty() && is_env_assignment(raw) => {}
            LexKind::Word => words.push(raw.to_owned()),
            LexKind::Quoted => words.push(unquote(raw).0.to_owned()),
            // Redirections (`>`, `2>`) and the like: not words.
            _ => {}
        }
    }
    let (replace, typed, quote) = match current.map(|i| tokens[i]) {
        Some(t) => {
            let before = &text[t.start..cursor];
            let (typed, quote) = if t.kind == LexKind::Quoted {
                unquote(before)
            } else {
                (before, None)
            };
            (t.start..t.end, typed.to_owned(), quote)
        }
        None => (cursor..cursor, String::new(), None),
    };
    Some(TokenContext {
        replace,
        typed,
        quote,
        words,
    })
}

/// `'abc'` → (`abc`, `'`); `"abc` (unclosed) → (`abc`, `"`).
fn unquote(raw: &str) -> (&str, Option<char>) {
    let Some(q) = raw.chars().next().filter(|c| *c == '\'' || *c == '"') else {
        return (raw, None);
    };
    let inner = &raw[1..];
    let inner = if !inner.is_empty() && inner.ends_with(q) {
        &inner[..inner.len() - 1]
    } else {
        inner
    };
    (inner, Some(q))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> TokenContext {
        analyze(text, text.len()).expect("context")
    }

    #[test]
    fn command_position() {
        let c = at_end("gi");
        assert!(c.is_command());
        assert_eq!((c.replace.clone(), c.typed.as_str()), (0..2, "gi"));

        let c = at_end("");
        assert!(c.is_command());
        assert_eq!(c.replace, 0..0);

        // After a separator, a new segment starts.
        for (text, typed) in [
            ("ls | gr", "gr"),
            ("make && car", "car"),
            ("a; b", "b"),
            ("x\ny", "y"),
        ] {
            let c = at_end(text);
            assert!(c.is_command(), "{text}");
            assert_eq!(c.typed, typed, "{text}");
        }
        // Assignments keep the command position.
        let c = at_end("FOO=1 RUST_LOG=x car");
        assert!(c.is_command());
        assert_eq!(c.typed, "car");
    }

    #[test]
    fn argument_position() {
        let c = at_end("git checkout ma");
        assert_eq!(c.words, ["git", "checkout"]);
        assert_eq!(c.program(), Some("git"));
        assert_eq!(c.typed, "ma");
        assert_eq!(c.replace, 13..15);

        // Cursor after a space: empty token at the cursor.
        let c = at_end("npm run ");
        assert_eq!(c.words, ["npm", "run"]);
        assert_eq!((c.replace.clone(), c.typed.as_str()), (8..8, ""));

        // Only the current segment counts.
        let c = at_end("cd src && cargo b");
        assert_eq!(c.words, ["cargo"]);
        // Redirections are not words.
        let c = at_end("cat x > ou");
        assert_eq!(c.words, ["cat", "x"]);
    }

    #[test]
    fn cursor_inside_a_token_replaces_it_all() {
        let text = "git status --short";
        let c = analyze(text, 7).expect("context");
        assert_eq!(c.replace, 4..10);
        assert_eq!(c.typed, "sta");
        assert_eq!(c.words, ["git"]);
    }

    #[test]
    fn quoted_tokens() {
        let c = at_end("cat 'my fi");
        assert_eq!(c.quote, Some('\''));
        assert_eq!(c.typed, "my fi");
        assert_eq!(c.replace, 4..10);

        let c = at_end("cat \"a b\"");
        assert_eq!(c.quote, Some('"'));
        assert_eq!(c.typed, "a b");

        let c = at_end("'my tool' ar");
        assert_eq!(c.words, ["my tool"]);
    }

    #[test]
    fn invalid_cursor() {
        assert!(analyze("abc", 4).is_none());
        assert!(analyze("é", 1).is_none());
    }
}
