//! `settings-worker` thread (SPEC 10): every read and write of `config.json`
//! and theme files made by the settings screen happens here, never on the UI
//! thread. Writes go to disk only; the `config-watch` thread then reloads and
//! sends `SettingsReloaded` (one application path).
//!
//! - Patches are coalesced by path and written at most once every
//!   [`PATCH_INTERVAL`].
//! - Theme writes are debounced per file by [`THEME_DEBOUNCE`].
//! - `Validate` runs `parse_config` (the reload rules) and answers with
//!   diagnostics tagged with the request's `seq`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::config::init::write_atomic;
use crate::config::parse_config;
use crate::config::patch::{self, ConfigPatch, PatchError};
use crate::config::paths::Paths;
use crate::config::theme::Theme;
use crate::event::UserEvent;

use super::{Diagnostic, Severity, ThemeCard};

/// Minimum time between two writes of `config.json` from patches.
pub const PATCH_INTERVAL: Duration = Duration::from_millis(50);
/// Quiet time after the last edit of a theme before it is written.
pub const THEME_DEBOUNCE: Duration = Duration::from_millis(300);

/// Toast shown when a control cannot be applied because `config.json` does
/// not parse.
pub const SYNTAX_ERROR_TOAST: &str =
    "config.json has a syntax error — fix it in the config.json page";

#[allow(dead_code)] // Validate/SaveConfigText: Step 13.
pub enum SettingsJob {
    Patch(ConfigPatch),
    Validate {
        seq: u64,
        text: String,
    },
    SaveConfigText(String),
    LoadThemes,
    WriteTheme {
        file: PathBuf,
        theme: Theme,
    }, // debounced 300 ms per file
    /// Writes `theme` (renamed) to the file of its new name and removes
    /// `from`.
    RenameTheme {
        from: PathBuf,
        theme: Theme,
    },
    DeleteTheme(PathBuf),
}

/// Handle to the `settings-worker` thread. Dropping it stops the thread
/// after pending writes are flushed.
pub struct SettingsWorker {
    tx: Sender<SettingsJob>,
    _thread: JoinHandle<()>,
}

impl SettingsWorker {
    /// Starts the thread. `sink` delivers events to the UI thread and
    /// returns `false` once nobody listens. `None` (logged) when the thread
    /// cannot start.
    pub fn spawn(paths: Paths, sink: impl Fn(UserEvent) -> bool + Send + 'static) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("settings-worker".to_owned())
            .spawn(move || run(&paths, &rx, &sink))
            .map_err(|err| log::warn!("settings: cannot start the settings-worker thread: {err}"))
            .ok()?;
        Some(Self {
            tx,
            _thread: thread,
        })
    }

    pub fn send(&self, job: SettingsJob) {
        if self.tx.send(job).is_err() {
            log::warn!("settings: the settings-worker thread is gone; change dropped");
        }
    }
}

fn run(paths: &Paths, rx: &Receiver<SettingsJob>, sink: &dyn Fn(UserEvent) -> bool) {
    let mut pending = Pending::default();
    loop {
        let received = match pending.deadline() {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(deadline) => rx.recv_timeout(deadline.saturating_duration_since(Instant::now())),
        };
        let mut alive = true;
        match received {
            Ok(job) => alive = handle(paths, job, &mut pending, sink),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                // Flush what is pending before the thread ends.
                let now = Instant::now() + THEME_DEBOUNCE + PATCH_INTERVAL;
                flush(paths, &mut pending, now, sink);
                return;
            }
        }
        if !flush(paths, &mut pending, Instant::now(), sink) || !alive {
            return;
        }
    }
}

/// Runs one job. Returns `false` once the UI is gone.
fn handle(
    paths: &Paths,
    job: SettingsJob,
    pending: &mut Pending,
    sink: &dyn Fn(UserEvent) -> bool,
) -> bool {
    match job {
        SettingsJob::Patch(patch) => {
            pending.push_patch(patch, Instant::now());
            true
        }
        SettingsJob::WriteTheme { file, theme } => {
            pending.push_theme(file, theme, Instant::now());
            true
        }
        SettingsJob::Validate { seq, text } => sink(UserEvent::SettingsValidated {
            seq,
            diagnostics: validate(&text),
        }),
        SettingsJob::LoadThemes => {
            let (themes, warnings) = crate::config::theme::load_gallery(&paths.themes_dir());
            let cards = themes
                .into_iter()
                .map(|(theme, file)| ThemeCard {
                    bundled: file.is_none(),
                    theme: std::sync::Arc::new(theme),
                    file,
                })
                .collect();
            sink(UserEvent::ThemesLoaded { cards, warnings })
        }
        SettingsJob::RenameTheme { from, theme } => {
            // A debounced write of the old file must not bring it back.
            pending.themes.retain(|(f, _, _)| *f != from);
            let result = rename_theme(paths, &from, &theme);
            // A patch of `theme` sent with the rename lands after the file.
            if !force_patches(paths, pending, sink) {
                return false;
            }
            report(result, sink)
        }
        SettingsJob::DeleteTheme(file) => {
            // `theme` moves to xlr8 Dark (queued patch) before the file goes.
            if !force_patches(paths, pending, sink) {
                return false;
            }
            pending.themes.retain(|(f, _, _)| *f != file);
            let result = std::fs::remove_file(&file)
                .map_err(|err| format!("Cannot delete {}: {err}", file.display()));
            report(result, sink)
        }
        SettingsJob::SaveConfigText(text) => match save_config_text(paths, &text) {
            Ok(()) => true,
            Err(message) => sink(UserEvent::SettingsJobDone {
                message,
                error: true,
            }),
        },
    }
}

/// Writes the pending patches now, whatever their interval.
fn force_patches(paths: &Paths, pending: &mut Pending, sink: &dyn Fn(UserEvent) -> bool) -> bool {
    let Some(patches) = pending.take_patches(Instant::now() + PATCH_INTERVAL * 2) else {
        return true;
    };
    pending.wrote(Instant::now());
    match write_patches(paths, &patches) {
        Ok(()) => true,
        Err(message) => sink(UserEvent::SettingsJobDone {
            message,
            error: true,
        }),
    }
}

/// An error becomes a toast. Returns `false` once the UI is gone.
fn report(result: Result<(), String>, sink: &dyn Fn(UserEvent) -> bool) -> bool {
    match result {
        Ok(()) => true,
        Err(message) => {
            log::warn!("settings: {message}");
            sink(UserEvent::SettingsJobDone {
                message,
                error: true,
            })
        }
    }
}

/// Moves a user theme to the file of its new name (`<slug>.json`).
fn rename_theme(paths: &Paths, from: &Path, theme: &Theme) -> Result<(), String> {
    let dir = paths.themes_dir();
    let files = crate::config::theme::theme_files(&dir);
    let target = crate::config::theme::theme_file(&dir, &theme.name, &files, Some(from));
    write_theme(&target, theme)
        .map_err(|err| format!("Cannot write {}: {err}", target.display()))?;
    if target != from {
        std::fs::remove_file(from)
            .map_err(|err| format!("Cannot remove {}: {err}", from.display()))?;
    }
    Ok(())
}

/// Writes whatever is due. Returns `false` once the UI is gone.
fn flush(
    paths: &Paths,
    pending: &mut Pending,
    now: Instant,
    sink: &dyn Fn(UserEvent) -> bool,
) -> bool {
    for (file, theme) in pending.take_themes(now) {
        if let Err(err) = write_theme(&file, &theme) {
            log::warn!("settings: cannot write {}: {err}", file.display());
            if !sink(UserEvent::SettingsJobDone {
                message: format!("Cannot write {}: {err}", file.display()),
                error: true,
            }) {
                return false;
            }
        }
    }
    if let Some(patches) = pending.take_patches(now) {
        pending.wrote(now);
        if let Err(message) = write_patches(paths, &patches) {
            log::warn!("settings: {message}");
            return sink(UserEvent::SettingsJobDone {
                message,
                error: true,
            });
        }
    }
    true
}

/// Applies `patches` to `config.json` (created when missing). A leading
/// `ResetAll` first keeps the current file as `config.json.bak` and ignores
/// its contents, so a reset works even when the file does not parse.
fn write_patches(paths: &Paths, patches: &[ConfigPatch]) -> Result<(), String> {
    let file = paths.config_file();
    let reset = patches.first() == Some(&ConfigPatch::ResetAll);
    let current = if reset {
        backup(&file).map_err(|err| format!("Cannot back up config.json: {err}"))?;
        None
    } else {
        read_optional(&file).map_err(|err| format!("Cannot read config.json: {err}"))?
    };
    let text = match patch::apply_to_text(current.as_deref(), patches) {
        Ok(text) => text,
        Err(PatchError::Syntax { .. }) => return Err(SYNTAX_ERROR_TOAST.to_owned()),
        Err(err @ PatchError::NotObject) => return Err(format!("{err}; change not applied")),
    };
    write_config(&file, text.as_bytes())
}

fn save_config_text(paths: &Paths, text: &str) -> Result<(), String> {
    if let Err(err) = serde_json::from_str::<serde_json::Value>(text) {
        return Err(format!("config.json not saved: syntax error: {err}"));
    }
    write_config(&paths.config_file(), text.as_bytes())
}

fn write_config(file: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("Cannot create {}: {err}", dir.display()))?;
    }
    write_atomic(file, bytes).map_err(|err| format!("Cannot write config.json: {err}"))
}

/// Copies `file` to `<file>.bak` when it exists.
fn backup(file: &Path) -> io::Result<()> {
    let mut bak = file.as_os_str().to_owned();
    bak.push(".bak");
    match std::fs::copy(file, PathBuf::from(bak)) {
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn read_optional(file: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Writes the whole theme (every key), 2-space indented.
fn write_theme(file: &Path, theme: &Theme) -> io::Result<()> {
    let mut text = serde_json::to_vec_pretty(theme).map_err(io::Error::other)?;
    text.push(b'\n');
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_atomic(file, &text)
}

/// Runs the reload parser on `text`: a syntax error, or one warning per
/// corrected field.
pub fn validate(text: &str) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    match parse_config(text, &mut warnings) {
        Err(err) => vec![Diagnostic {
            line: err.line().saturating_sub(1),
            col: err.column().saturating_sub(1),
            severity: Severity::Error,
            message: err.to_string(),
        }],
        Ok(_) => warnings
            .into_iter()
            .map(|w| Diagnostic {
                // Mapped to the line of its key with the config.json page.
                line: 0,
                col: 0,
                severity: Severity::Warning,
                message: if w.path.is_empty() {
                    w.message
                } else {
                    format!("{}: {}", w.path, w.message)
                },
            })
            .collect(),
    }
}

/// Pending writes, with injected instants so the timing is testable.
#[derive(Default)]
struct Pending {
    patches: Vec<ConfigPatch>,
    /// When the oldest pending patch arrived.
    first_pending: Option<Instant>,
    last_write: Option<Instant>,
    themes: Vec<(PathBuf, Theme, Instant)>,
}

impl Pending {
    /// Queues `patch`, replacing a pending one for the same path (and
    /// dropping everything before a `ResetAll`).
    fn push_patch(&mut self, patch: ConfigPatch, now: Instant) {
        self.first_pending.get_or_insert(now);
        match &patch {
            ConfigPatch::ResetAll => self.patches.clear(),
            ConfigPatch::SetProfiles(_) => self
                .patches
                .retain(|p| !matches!(p, ConfigPatch::SetProfiles(_))),
            ConfigPatch::Set { path, .. } | ConfigPatch::Remove { path } => {
                self.patches.retain(|p| p.path() != Some(path.as_slice()))
            }
        }
        self.patches.push(patch);
    }

    fn push_theme(&mut self, file: PathBuf, theme: Theme, now: Instant) {
        self.themes.retain(|(f, _, _)| *f != file);
        self.themes.push((file, theme, now + THEME_DEBOUNCE));
    }

    /// When pending patches may be written.
    fn patch_due(&self) -> Option<Instant> {
        let first = self.first_pending.filter(|_| !self.patches.is_empty())?;
        Some(match self.last_write {
            Some(last) => first.max(last + PATCH_INTERVAL),
            // Nothing written yet: right away.
            None => first,
        })
    }

    /// Next instant something is due; `None` when idle.
    fn deadline(&self) -> Option<Instant> {
        let theme = self.themes.iter().map(|(_, _, due)| *due).min();
        match (self.patch_due(), theme) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn take_patches(&mut self, now: Instant) -> Option<Vec<ConfigPatch>> {
        if self.patch_due()? > now {
            return None;
        }
        self.first_pending = None;
        Some(std::mem::take(&mut self.patches))
    }

    fn wrote(&mut self, now: Instant) {
        self.last_write = Some(now);
    }

    fn take_themes(&mut self, now: Instant) -> Vec<(PathBuf, Theme)> {
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.themes)
            .into_iter()
            .partition(|(_, _, at)| *at <= now);
        self.themes = waiting;
        due.into_iter().map(|(f, t, _)| (f, t)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::patch::parse_path;
    use crate::config::theme::Variant;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn set(path: &str, value: serde_json::Value) -> ConfigPatch {
        ConfigPatch::Set {
            path: parse_path(path),
            value,
        }
    }

    fn temp_paths(tag: &str) -> Paths {
        let dir = std::env::temp_dir().join(format!(
            "xlr8-test-settings-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Paths {
            config_dir: dir.join("config"),
            data_dir: dir.join("data"),
        }
    }

    #[test]
    fn patches_for_the_same_path_coalesce() {
        let t0 = Instant::now();
        let mut p = Pending::default();
        p.push_patch(set("font.size", json!(14)), t0);
        p.push_patch(set("padding", json!(8)), t0);
        p.push_patch(set("font.size", json!(16)), t0);
        p.push_patch(
            ConfigPatch::Remove {
                path: parse_path("padding"),
            },
            t0,
        );
        let out = p.take_patches(t0).unwrap();
        assert_eq!(
            out,
            [
                set("font.size", json!(16)),
                ConfigPatch::Remove {
                    path: parse_path("padding")
                }
            ]
        );
        assert!(p.take_patches(t0).is_none());
    }

    #[test]
    fn reset_all_drops_earlier_patches() {
        let t0 = Instant::now();
        let mut p = Pending::default();
        p.push_patch(set("theme", json!("Nord")), t0);
        p.push_patch(ConfigPatch::ResetAll, t0);
        p.push_patch(set("padding", json!(8)), t0);
        assert_eq!(
            p.take_patches(t0).unwrap(),
            [ConfigPatch::ResetAll, set("padding", json!(8))]
        );
    }

    #[test]
    fn at_most_one_write_every_50_ms() {
        let t0 = Instant::now();
        let mut p = Pending::default();
        p.push_patch(set("font.size", json!(14)), t0);
        assert!(p.take_patches(t0).is_some(), "first write is immediate");
        p.wrote(t0);
        p.push_patch(set("font.size", json!(15)), t0 + ms(10));
        assert_eq!(p.deadline(), Some(t0 + PATCH_INTERVAL));
        assert!(p.take_patches(t0 + ms(49)).is_none());
        assert!(p.take_patches(t0 + ms(50)).is_some());
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn theme_writes_are_debounced_per_file() {
        let t0 = Instant::now();
        let mut p = Pending::default();
        let theme = Theme::base(Variant::Dark);
        p.push_theme("a.json".into(), theme.clone(), t0);
        p.push_theme("b.json".into(), theme.clone(), t0 + ms(100));
        p.push_theme("a.json".into(), theme.clone(), t0 + ms(200));
        assert_eq!(p.deadline(), Some(t0 + ms(400)));
        assert!(p.take_themes(t0 + ms(399)).is_empty());
        let due: Vec<_> = p
            .take_themes(t0 + ms(400))
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        assert_eq!(due, [PathBuf::from("b.json")]);
        let due: Vec<_> = p
            .take_themes(t0 + ms(500))
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        assert_eq!(due, [PathBuf::from("a.json")]);
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn validate_reports_syntax_errors_and_warnings() {
        let d = validate("{\n  \"theme\": \"Nord\",,\n}");
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].severity, Severity::Error);
        assert_eq!(d[0].line, 1, "0-based line of the error");

        let d = validate("{ \"font\": { \"size\": 500 } }");
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].severity, Severity::Warning);
        assert!(d[0].message.starts_with("font.size"), "{d:?}");

        assert!(validate("{ \"version\": 1 }").is_empty());
    }

    #[test]
    fn write_patches_creates_missing_file_and_rejects_syntax_errors() {
        let paths = temp_paths("write");
        write_patches(&paths, &[set("theme", json!("Nord"))]).unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(text, "{\n  \"version\": 1,\n  \"theme\": \"Nord\"\n}\n");

        std::fs::write(paths.config_file(), "{ \"theme\": ,}").unwrap();
        let err = write_patches(&paths, &[set("padding", json!(8))]).unwrap_err();
        assert_eq!(err, SYNTAX_ERROR_TOAST);
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(text, "{ \"theme\": ,}", "nothing written");

        // Reset works on a broken file and keeps it as .bak.
        write_patches(&paths, &[ConfigPatch::ResetAll]).unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(text, "{\n  \"version\": 1\n}\n");
        let bak = std::fs::read_to_string(paths.config_dir.join("config.json.bak")).unwrap();
        assert_eq!(bak, "{ \"theme\": ,}");
        let _ = std::fs::remove_dir_all(paths.config_dir.parent().unwrap());
    }

    #[test]
    fn save_config_text_rejects_syntax_errors() {
        let paths = temp_paths("save");
        assert!(save_config_text(&paths, "{ nope").is_err());
        assert!(!paths.config_file().exists());
        save_config_text(&paths, "{ \"version\": 1 }\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(paths.config_file()).unwrap(),
            "{ \"version\": 1 }\n"
        );
        let _ = std::fs::remove_dir_all(paths.config_dir.parent().unwrap());
    }

    #[test]
    fn rename_theme_moves_the_file_to_the_new_slug() {
        let paths = temp_paths("rename");
        let dir = paths.themes_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("mine.json");
        std::fs::write(&from, "{ \"name\": \"Mine\" }").unwrap();
        let mut theme = Theme::base(Variant::Dark);
        theme.name = "Solar Flare".to_owned();
        rename_theme(&paths, &from, &theme).unwrap();
        assert!(!from.exists());
        let text = std::fs::read_to_string(dir.join("solar-flare.json")).unwrap();
        assert!(text.contains("\"name\": \"Solar Flare\""));
        assert!(
            text.contains("\"background\""),
            "the whole theme is written"
        );
        let _ = std::fs::remove_dir_all(paths.config_dir.parent().unwrap());
    }

    /// End to end: a patch sent to the worker writes config.json and the
    /// SPEC 04 watcher turns it into `SettingsReloaded`.
    #[test]
    fn patch_reaches_the_watcher_as_settings_reloaded() {
        let paths = temp_paths("e2e");
        std::fs::create_dir_all(paths.themes_dir()).unwrap();
        std::fs::write(paths.config_file(), "{ \"version\": 1 }\n").unwrap();

        let (tx, rx) = mpsc::channel::<UserEvent>();
        let tx = Arc::new(Mutex::new(tx));
        let watch_tx = Arc::clone(&tx);
        let _watcher = crate::config::watcher::spawn_with(paths.clone(), move |event| {
            watch_tx
                .lock()
                .map(|tx| tx.send(event).is_ok())
                .unwrap_or(false)
        })
        .expect("watcher starts");
        // Let the OS watcher settle before the write.
        std::thread::sleep(ms(100));

        let worker_tx = Arc::clone(&tx);
        let worker = SettingsWorker::spawn(paths.clone(), move |event| {
            worker_tx
                .lock()
                .map(|tx| tx.send(event).is_ok())
                .unwrap_or(false)
        })
        .expect("worker starts");
        worker.send(SettingsJob::Patch(set("font.size", json!(21.0))));

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut reloaded = None;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(UserEvent::SettingsReloaded { settings, .. }) => {
                    if (settings.config.font.size - 21.0).abs() < f32::EPSILON {
                        reloaded = Some(settings);
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        assert!(reloaded.is_some(), "no SettingsReloaded with font.size 21");
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(
            text,
            "{\n  \"version\": 1,\n  \"font\": {\n    \"size\": 21.0\n  }\n}\n"
        );
        drop(worker);
        let _ = std::fs::remove_dir_all(paths.config_dir.parent().unwrap());
    }
}
