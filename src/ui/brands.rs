//! Tool and shell logos for the session avatars (SPEC 12).
//!
//! Each logo is one SVG path (24 × 24 view box) from simple-icons (CC0, see
//! `assets/brands/LICENSE.md`), rasterized on demand into the glyph atlas by
//! `zeno` and drawn as a mask in one color, like an icon glyph.
//!
//! [`detect`] maps a running command line (or a terminal title) to the tool
//! it runs; [`running_label`] gives the name a tab shows for it.

use crate::config::theme::Rgb;
use crate::shell::profiles::{Profile, ShellKind};

/// A logo the session avatar can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Brand {
    Claude,
    Gemini,
    OpenAi,
    OpenCode,
    Copilot,
    Ollama,
    Pnpm,
    Npm,
    Node,
    Yarn,
    Bun,
    Deno,
    Python,
    Docker,
    Git,
    Bash,
    PowerShell,
    Rust,
    Go,
    Vite,
    Windows,
}

impl Brand {
    pub const ALL: [Brand; 21] = [
        Brand::Claude,
        Brand::Gemini,
        Brand::OpenAi,
        Brand::OpenCode,
        Brand::Copilot,
        Brand::Ollama,
        Brand::Pnpm,
        Brand::Npm,
        Brand::Node,
        Brand::Yarn,
        Brand::Bun,
        Brand::Deno,
        Brand::Python,
        Brand::Docker,
        Brand::Git,
        Brand::Bash,
        Brand::PowerShell,
        Brand::Rust,
        Brand::Go,
        Brand::Vite,
        Brand::Windows,
    ];

    /// SVG path data in a 24 × 24 view box.
    pub fn path(self) -> &'static str {
        match self {
            Brand::Claude => include_str!("../../assets/brands/claude.path"),
            Brand::Gemini => include_str!("../../assets/brands/googlegemini.path"),
            Brand::OpenAi => include_str!("../../assets/brands/openai.path"),
            Brand::OpenCode => include_str!("../../assets/brands/opencode.path"),
            Brand::Copilot => include_str!("../../assets/brands/githubcopilot.path"),
            Brand::Ollama => include_str!("../../assets/brands/ollama.path"),
            Brand::Pnpm => include_str!("../../assets/brands/pnpm.path"),
            Brand::Npm => include_str!("../../assets/brands/npm.path"),
            Brand::Node => include_str!("../../assets/brands/nodedotjs.path"),
            Brand::Yarn => include_str!("../../assets/brands/yarn.path"),
            Brand::Bun => include_str!("../../assets/brands/bun.path"),
            Brand::Deno => include_str!("../../assets/brands/deno.path"),
            Brand::Python => include_str!("../../assets/brands/python.path"),
            Brand::Docker => include_str!("../../assets/brands/docker.path"),
            Brand::Git => include_str!("../../assets/brands/git.path"),
            Brand::Bash => include_str!("../../assets/brands/gnubash.path"),
            Brand::PowerShell => include_str!("../../assets/brands/powershell.path"),
            Brand::Rust => include_str!("../../assets/brands/rust.path"),
            Brand::Go => include_str!("../../assets/brands/go.path"),
            Brand::Vite => include_str!("../../assets/brands/vite.path"),
            Brand::Windows => include_str!("../../assets/brands/windows.path"),
        }
        .trim()
    }

    /// The brand's color, tuned to read on a near-black background: the
    /// logo is drawn in it on a disc tinted with it. Monochrome brands
    /// (OpenAI, OpenCode, Copilot, Ollama) are a soft white.
    pub fn color(self) -> Rgb {
        let hex = match self {
            Brand::Claude => 0xd97757,
            Brand::Gemini => 0x8f9bf6,
            Brand::OpenAi | Brand::OpenCode | Brand::Copilot | Brand::Ollama => 0xeceef3,
            Brand::Pnpm => 0xf69220,
            Brand::Npm => 0xe0484a,
            Brand::Node => 0x6cbf4f,
            Brand::Yarn => 0x3aa3d4,
            Brand::Bun => 0xfbf0df,
            Brand::Deno => 0x70ffaf,
            Brand::Python => 0xffd43b,
            Brand::Docker => 0x2496ed,
            Brand::Git => 0xf05032,
            Brand::Bash => 0x5cc32f,
            Brand::PowerShell => 0x5391fe,
            Brand::Rust => 0xdea584,
            Brand::Go => 0x00add8,
            Brand::Vite => 0x9499ff,
            Brand::Windows => 0x2a8fe0,
        };
        Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
    }

    /// Stable index, for the atlas key.
    pub fn index(self) -> u8 {
        Brand::ALL.iter().position(|&b| b == self).unwrap_or(0) as u8
    }
}

/// Program name of a command line: the first word that is not an
/// environment assignment, without its directory or `.exe`/`.cmd`, in
/// lowercase. `npx`, `pnpm dlx` and `bunx` wrappers are looked through.
fn program(command: &str) -> Option<(String, Vec<&str>)> {
    let mut words = command
        .split_whitespace()
        .skip_while(|w| w.contains('=') && !w.starts_with('-'));
    let first = words.next()?;
    let rest: Vec<&str> = words.collect();
    let name = first
        .trim_matches(['"', '\''])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let name = ["exe", "cmd", "ps1", "bat"]
        .iter()
        .find_map(|ext| name.strip_suffix(&format!(".{ext}")).map(str::to_owned))
        .unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    Some((name, rest))
}

/// The AI agent a program name is, with its display name.
fn agent(name: &str) -> Option<(Brand, &'static str)> {
    let name = name.trim_start_matches('@');
    Some(match name {
        "claude" | "anthropic-ai/claude-code" | "claude-code" => (Brand::Claude, "Claude Code"),
        "gemini" | "google/gemini-cli" | "gemini-cli" => (Brand::Gemini, "Gemini CLI"),
        "codex" | "openai/codex" => (Brand::OpenAi, "Codex CLI"),
        "opencode" | "opencode-ai" => (Brand::OpenCode, "OpenCode"),
        "copilot" | "github/copilot" => (Brand::Copilot, "Copilot CLI"),
        "ollama" => (Brand::Ollama, "Ollama"),
        _ => return None,
    })
}

/// The tool a command line runs, if xlr8 has its logo.
pub fn detect(command: &str) -> Option<Brand> {
    let (name, rest) = program(command)?;
    // `npx claude`, `pnpm dlx @google/gemini-cli`, `bunx opencode`.
    let wrapped = match name.as_str() {
        "npx" | "bunx" => rest.iter().find(|w| !w.starts_with('-')).copied(),
        "pnpm" | "yarn" if rest.first() == Some(&"dlx") => rest.get(1).copied(),
        _ => None,
    };
    if let Some((brand, _)) = wrapped.and_then(|w| agent(&w.to_ascii_lowercase())) {
        return Some(brand);
    }
    if let Some((brand, _)) = agent(&name) {
        return Some(brand);
    }
    Some(match name.as_str() {
        "pnpm" => Brand::Pnpm,
        "npm" | "npx" => Brand::Npm,
        "node" | "nodemon" | "tsx" | "ts-node" => Brand::Node,
        "yarn" => Brand::Yarn,
        "bun" | "bunx" => Brand::Bun,
        "deno" => Brand::Deno,
        "python" | "python3" | "py" | "pip" | "pip3" | "uv" | "uvx" | "poetry" => Brand::Python,
        "docker" | "docker-compose" | "podman" => Brand::Docker,
        "git" | "lazygit" | "gh" => Brand::Git,
        "cargo" | "rustc" | "rustup" => Brand::Rust,
        "go" => Brand::Go,
        "vite" => Brand::Vite,
        "bash" | "sh" => Brand::Bash,
        "pwsh" | "powershell" => Brand::PowerShell,
        _ => return None,
    })
}

/// The name a tab shows while `command` runs: the agent's name for an AI
/// agent (`Claude Code`), otherwise the program and its first argument
/// (`pnpm dev`, `cargo run`).
pub fn running_label(command: &str) -> Option<String> {
    let (name, rest) = program(command)?;
    let wrapped = match name.as_str() {
        "npx" | "bunx" => rest.iter().find(|w| !w.starts_with('-')).copied(),
        "pnpm" | "yarn" if rest.first() == Some(&"dlx") => rest.get(1).copied(),
        _ => None,
    };
    if let Some((_, label)) = wrapped
        .and_then(|w| agent(&w.to_ascii_lowercase()))
        .or_else(|| agent(&name))
    {
        return Some(label.to_owned());
    }
    let mut label = name;
    if let Some(arg) = rest.iter().find(|w| !w.starts_with('-'))
        && arg.chars().count() <= 24
        && !arg.contains(['/', '\\'])
    {
        label.push(' ');
        label.push_str(arg);
    }
    Some(label)
}

/// The logo of a shell profile: Bash, PowerShell, `cmd` (Windows); other
/// shells keep the generic terminal icon.
pub fn shell_brand(profile: &Profile) -> Option<Brand> {
    match profile.kind() {
        ShellKind::Bash => Some(Brand::Bash),
        ShellKind::Pwsh | ShellKind::PowerShell => Some(Brand::PowerShell),
        ShellKind::Other => {
            let text = profile.command.to_string_lossy().to_ascii_lowercase();
            let name = text.rsplit(['/', '\\']).next().unwrap_or_default();
            (name == "cmd" || name == "cmd.exe").then_some(Brand::Windows)
        }
        ShellKind::Zsh | ShellKind::Fish => None,
    }
}

/// Display name of a shell profile's program: `Bash`, `PowerShell`,
/// `Command Prompt`, `Zsh`, `Fish`.
pub fn shell_label(profile: &Profile) -> Option<&'static str> {
    match profile.kind() {
        ShellKind::Bash => Some("Bash"),
        ShellKind::Pwsh | ShellKind::PowerShell => Some("PowerShell"),
        ShellKind::Zsh => Some("Zsh"),
        ShellKind::Fish => Some("Fish"),
        ShellKind::Other => {
            let text = profile.command.to_string_lossy().to_ascii_lowercase();
            let name = text.rsplit(['/', '\\']).next().unwrap_or_default();
            (name == "cmd" || name == "cmd.exe").then_some("Command Prompt")
        }
    }
}

/// Whether a terminal title is only a path or an executable (`C:/Program
/// Files/Git/bin/bash.exe`, `MINGW64:/c/Users/me`, `~/dev`): such titles say
/// nothing a tab does not already show and are not used.
pub fn is_path_title(title: &str) -> bool {
    let t = title.trim();
    let lower = t.to_ascii_lowercase();
    lower.ends_with(".exe")
        || t.starts_with('/')
        || t.starts_with('~')
        || t.contains(":\\")
        || t.contains(":/")
        || (t.contains('\\') && !t.contains(' '))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn every_logo_rasterizes() {
        for brand in Brand::ALL {
            let (mask, placement) = zeno::Mask::new(brand.path())
                .transform(Some(zeno::Transform::scale(1.0, 1.0)))
                .size(24, 24)
                .render();
            assert_eq!((placement.width, placement.height), (24, 24));
            let ink: u32 = mask.iter().map(|&a| u32::from(a)).sum();
            assert!(
                ink > 255 * 4,
                "{brand:?} is empty: {ink} max {:?}",
                mask.iter().max()
            );
        }
    }

    #[test]
    fn detects_agents_servers_and_wrappers() {
        assert_eq!(detect("claude"), Some(Brand::Claude));
        assert_eq!(detect("claude --resume"), Some(Brand::Claude));
        assert_eq!(detect("npx @google/gemini-cli"), Some(Brand::Gemini));
        assert_eq!(detect("gemini"), Some(Brand::Gemini));
        assert_eq!(detect("codex exec fix"), Some(Brand::OpenAi));
        assert_eq!(detect("opencode"), Some(Brand::OpenCode));
        assert_eq!(detect("pnpm dev"), Some(Brand::Pnpm));
        assert_eq!(detect("pnpm dlx opencode"), Some(Brand::OpenCode));
        assert_eq!(detect("NODE_ENV=dev node server.js"), Some(Brand::Node));
        assert_eq!(detect(r"C:\tools\Cargo.EXE run"), Some(Brand::Rust));
        assert_eq!(detect("ls -la"), None);
        assert_eq!(detect("   "), None);
    }

    #[test]
    fn running_labels() {
        assert_eq!(running_label("claude").as_deref(), Some("Claude Code"));
        assert_eq!(
            running_label("npx @google/gemini-cli").as_deref(),
            Some("Gemini CLI")
        );
        assert_eq!(
            running_label("pnpm dev --port 3000").as_deref(),
            Some("pnpm dev")
        );
        assert_eq!(running_label("cargo run").as_deref(), Some("cargo run"));
        assert_eq!(running_label("vim src/main.rs").as_deref(), Some("vim"));
        assert_eq!(running_label("htop").as_deref(), Some("htop"));
    }

    #[test]
    fn shells_and_path_titles() {
        let bash = Profile::detected(
            "Git Bash",
            PathBuf::from(r"C:\Program Files\Git\bin\bash.exe"),
        );
        assert_eq!(shell_brand(&bash), Some(Brand::Bash));
        assert_eq!(shell_label(&bash), Some("Bash"));
        let cmd = Profile::detected("cmd", PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        assert_eq!(shell_brand(&cmd), Some(Brand::Windows));
        assert!(is_path_title("C:/Program Files/Git/bin/bash.exe"));
        assert!(is_path_title("MINGW64:/c/Users/me/dev"));
        assert!(is_path_title("~/dev/xlr8"));
        assert!(is_path_title(r"C:\Windows\system32\cmd.exe"));
        assert!(!is_path_title("vim main.rs"));
        assert!(!is_path_title("✳ Fix the parser"));
    }
}
