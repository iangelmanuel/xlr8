//! Reinjection of a saved tab's output (SPEC 14). The reader thread feeds
//! the `.ansi` file to the new `Term` before its first PTY read (same thread
//! as the VT parser, so the order is guaranteed and the UI thread never
//! reads the file). The lines reflow to the current width on their own.
//!
//! Then it scrolls everything, plus one blank separator line, into the
//! scrollback, so the visible screen starts empty: ConPTY's first repaint
//! or a `clear` from the shell only touch the screen.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::vte::ansi::Processor;

use super::model::BlockSnapshot;
use crate::shell::record::{
    CommandRecord, CommandState, InterruptCause, LineRange, RecordOrigin, RestoredOutput,
};
use crate::shell::tracker::{LineCounter, LineTracker};

/// What a restored tab's reader feeds before reading the PTY.
#[derive(Debug, Clone)]
pub struct Prelude {
    /// `session/<key>.ansi`; `None` when no output was saved.
    pub ansi: Option<PathBuf>,
    /// The output itself, in the `.ansi` format (a reopened closed
    /// terminal, v0.17.0); read instead of `ansi` when set.
    pub text: Option<String>,
    pub blocks: Vec<BlockSnapshot>,
    /// The saved session ended with an orderly close.
    pub clean_shutdown: bool,
    pub saved_at: SystemTime,
    /// `folder not found, started in <dir>`.
    pub note: Option<String>,
}

impl Prelude {
    /// Reads the `.ansi` file (on the reader thread). A missing or
    /// unreadable file restores the tab without output.
    pub fn read_output(&self) -> String {
        if let Some(text) = &self.text {
            return text.clone();
        }
        let Some(path) = &self.ansi else {
            return String::new();
        };
        match std::fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => {
                log::warn!("session: cannot read {}: {err}", path.display());
                String::new()
            }
        }
    }
}

/// Feeds `text` (one logical line per `\r\n`) to `term`, pushes it into the
/// scrollback with a blank separator line after it, and returns the saved
/// blocks mapped to the new lines.
pub fn replay<T: EventListener>(
    prelude: &Prelude,
    text: &str,
    term: &mut Term<T>,
    counter: &mut LineCounter,
    processor: &mut Processor,
) -> (Vec<CommandRecord>, RestoredOutput) {
    let mut tracker = LineTracker::new(term, counter);
    let mut starts = Vec::new();
    for line in text.split_terminator("\r\n") {
        starts.push(tracker.cursor_line());
        processor.advance(&mut tracker, line.as_bytes());
        // Back to the defaults whatever the line left open.
        processor.advance(&mut tracker, b"\x1b[0m\x1b]8;;\x1b\\\r\n");
    }
    // The cursor's (empty) line becomes the separator: it and everything
    // above it scroll into the history, and the screen starts empty.
    let separator = tracker.cursor_line();
    let row = tracker.term().grid().cursor.point.line.0.max(0) as usize;
    let rows = tracker.term().screen_lines();
    let push = format!("\x1b[{rows};1H{}\x1b[H", "\n".repeat(row + 1));
    processor.advance(&mut tracker, push.as_bytes());
    drop(tracker);
    counter.keep_history = true;

    let line = |i: u32| starts.get(i as usize).copied();
    let records = prelude
        .blocks
        .iter()
        .map(|block| {
            let prompt = line(block.prompt_line).unwrap_or(separator);
            let output = line(block.output_start).unwrap_or(prompt).max(prompt);
            let (state, end, interrupted) = if block.state == CommandState::Running {
                let cause = if prelude.clean_shutdown {
                    InterruptCause::ClosedByXlr8
                } else {
                    InterruptCause::UncleanExit
                };
                (CommandState::Interrupted, separator, Some(cause))
            } else {
                let end = line(block.end_line).unwrap_or(separator);
                // Stopped with Ctrl+C by the safe close.
                let cause = block
                    .interrupted_on_close
                    .then_some(InterruptCause::ClosedByXlr8);
                (block.state, end, cause)
            };
            CommandRecord {
                id: 0,
                command: block.command.clone(),
                cwd: block.cwd.clone(),
                started_at: block.started_at,
                finished_at: block.finished_at,
                duration: block.duration_ms.map(Duration::from_millis),
                exit_code: block.exit_code,
                lines: LineRange {
                    prompt,
                    input: None,
                    output,
                    end: Some(end.max(output)),
                },
                state,
                origin: RecordOrigin::Restored { interrupted },
            }
        })
        .collect();
    let output = RestoredOutput {
        separator,
        saved_at: prelude.saved_at,
        note: prelude.note.clone(),
    };
    (records, output)
}

/// The text of the separator band: `Session restored · 2026-12-05 14:32`.
pub fn separator_label(output: &RestoredOutput, utc_offset_secs: i32) -> String {
    let secs = output
        .saved_at
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    let date = crate::localtime::date_string(secs, utc_offset_secs);
    let mut time = crate::localtime::time_string(secs, utc_offset_secs);
    time.truncate(5);
    let when = format!("{date} {time}");
    match &output.note {
        Some(note) => format!("Session restored · {when} · {note}"),
        None => format!("Session restored · {when}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::TermSize;
    use crate::shell::record::AbsLine;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::index::{Column, Line};
    use alacritty_terminal::term::Config;

    fn new_term(cols: usize, rows: usize) -> Term<VoidListener> {
        Term::new(Config::default(), &TermSize { cols, rows }, VoidListener)
    }

    fn text_of(term: &Term<VoidListener>, line: i32) -> String {
        let row = &term.grid()[Line(line)];
        (0..term.columns())
            .map(|c| row[Column(c)].c)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    fn block(prompt: u32, output: u32, end: u32, state: CommandState) -> BlockSnapshot {
        BlockSnapshot {
            command: Some("cmd".to_owned()),
            cwd: None,
            started_at: SystemTime::UNIX_EPOCH,
            finished_at: None,
            duration_ms: Some(1_500),
            exit_code: None,
            state,
            interrupted_on_close: false,
            prompt_line: prompt,
            output_start: output,
            end_line: end,
        }
    }

    fn prelude(blocks: Vec<BlockSnapshot>, clean: bool) -> Prelude {
        Prelude {
            ansi: None,
            text: None,
            blocks,
            clean_shutdown: clean,
            saved_at: SystemTime::UNIX_EPOCH,
            note: None,
        }
    }

    fn feed(term: &mut Term<VoidListener>, counter: &mut LineCounter, bytes: &[u8]) {
        let mut processor: Processor = Processor::new();
        let mut tracker = LineTracker::new(term, counter);
        processor.advance(&mut tracker, bytes);
    }

    #[test]
    fn restored_output_is_in_the_scrollback_and_survives_clear() {
        let mut term = new_term(20, 5);
        let mut counter = LineCounter::default();
        let mut processor: Processor = Processor::new();
        let text = "$ ls\r\n\x1b[0;31ma\x1b[0m\r\nb\r\n$ make\r\nbuilding\r\n";
        let blocks = vec![
            block(0, 1, 3, CommandState::Succeeded),
            block(3, 4, 4, CommandState::Running),
        ];
        let (records, output) = replay(
            &prelude(blocks, true),
            text,
            &mut term,
            &mut counter,
            &mut processor,
        );
        // Five lines, then the separator; all in the history.
        assert_eq!(output.separator, AbsLine(5));
        assert_eq!(term.grid().history_size(), 6);
        assert_eq!(counter.lines_to_history(), 6);
        assert_eq!(text_of(&term, -6), "$ ls");
        assert_eq!(text_of(&term, -2), "building");
        assert_eq!(text_of(&term, 0), "");
        assert_eq!(term.grid().cursor.point.line, Line(0));

        assert_eq!(records[0].lines.prompt, AbsLine(0));
        assert_eq!(records[0].lines.output, AbsLine(1));
        assert_eq!(records[0].lines.end, Some(AbsLine(3)));
        assert_eq!(
            records[0].origin,
            RecordOrigin::Restored { interrupted: None }
        );
        assert_eq!(records[1].state, CommandState::Interrupted);
        assert_eq!(records[1].lines.end, Some(AbsLine(5)));
        assert_eq!(
            records[1].origin,
            RecordOrigin::Restored {
                interrupted: Some(InterruptCause::ClosedByXlr8)
            }
        );
        assert_eq!(records[1].duration, Some(Duration::from_millis(1_500)));

        // ConPTY's repaint and `clear` (with `CSI 3 J`): the screen is
        // wiped, the restored scrollback stays.
        feed(&mut term, &mut counter, b"PS> \x1b[H\x1b[2J\x1b[3J\x1b[H");
        assert!(term.grid().history_size() >= 6);
        let history = term.grid().history_size() as i32;
        let all: Vec<String> = (-history..0).map(|l| text_of(&term, l)).collect();
        assert!(all.iter().any(|l| l == "$ ls"), "{all:?}");
        assert!(all.iter().any(|l| l == "building"), "{all:?}");
    }

    #[test]
    fn blocks_stopped_by_the_close_get_its_label() {
        let mut term = new_term(20, 4);
        let mut counter = LineCounter::default();
        let mut processor: Processor = Processor::new();
        let mut stopped = block(0, 1, 2, CommandState::Interrupted);
        stopped.interrupted_on_close = true;
        let (records, _) = replay(
            &prelude(vec![stopped], true),
            "$ ping\r\nreply\r\n^C\r\n",
            &mut term,
            &mut counter,
            &mut processor,
        );
        assert_eq!(records[0].state, CommandState::Interrupted);
        assert_eq!(
            records[0].origin,
            RecordOrigin::Restored {
                interrupted: Some(InterruptCause::ClosedByXlr8)
            }
        );
    }

    #[test]
    fn unclean_shutdown_label_and_long_lines_reflow() {
        let mut term = new_term(10, 4);
        let mut counter = LineCounter::default();
        let mut processor: Processor = Processor::new();
        let long = "x".repeat(25);
        let text = format!("{long}\r\nend\r\n");
        let (records, output) = replay(
            &prelude(vec![block(1, 1, 1, CommandState::Running)], false),
            &text,
            &mut term,
            &mut counter,
            &mut processor,
        );
        // The long line took three rows at 10 columns.
        assert_eq!(records[0].lines.prompt, AbsLine(3));
        assert_eq!(output.separator, AbsLine(4));
        assert_eq!(
            records[0].origin,
            RecordOrigin::Restored {
                interrupted: Some(InterruptCause::UncleanExit)
            }
        );
    }

    #[test]
    fn separator_label_has_the_date_and_the_note() {
        let mut output = RestoredOutput {
            separator: AbsLine(0),
            saved_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_457_600 + 3_725),
            note: None,
        };
        assert_eq!(
            separator_label(&output, 0),
            "Session restored · 2026-12-05 09:02"
        );
        output.note = Some("folder not found, started in C:/Users/me".to_owned());
        assert_eq!(
            separator_label(&output, 3_600),
            "Session restored · 2026-12-05 10:02 · folder not found, started in C:/Users/me"
        );
    }

    #[test]
    fn no_output_still_places_the_blocks_and_the_separator() {
        let mut term = new_term(20, 4);
        let mut counter = LineCounter::default();
        let mut processor: Processor = Processor::new();
        let (records, output) = replay(
            &prelude(vec![block(0, 0, 0, CommandState::Succeeded)], true),
            "",
            &mut term,
            &mut counter,
            &mut processor,
        );
        assert_eq!(output.separator, AbsLine(0));
        assert_eq!(records[0].lines.prompt, AbsLine(0));
        assert_eq!(term.grid().history_size(), 1);
    }
}
