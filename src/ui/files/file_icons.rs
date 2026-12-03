//! File type → (Lucide icon, color) for the file tree (SPEC 13).
//!
//! Generic Lucide icons colored by type: no brand logos (no image
//! primitive, and their weight). Colors are ANSI palette indices, so they
//! follow the active theme; `None` is `ui.text_muted`.

use crate::ui::icons::Icon;

/// How a tree row draws its file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIcon {
    pub icon: Icon,
    /// ANSI palette index (0..=15); `None`: `ui.text_muted`.
    pub ansi: Option<u8>,
}

const RED: u8 = 1;
const GREEN: u8 = 2;
const YELLOW: u8 = 3;
const BLUE: u8 = 4;
const MAGENTA: u8 = 5;
const CYAN: u8 = 6;

const fn of(icon: Icon, ansi: Option<u8>) -> FileIcon {
    FileIcon { icon, ansi }
}

/// A folder (open while expanded).
pub fn folder_icon(expanded: bool) -> FileIcon {
    of(
        if expanded {
            Icon::FolderOpen
        } else {
            Icon::Folder
        },
        Some(BLUE),
    )
}

/// The icon of a file named `name`: by full name first (`Cargo.lock`,
/// `Dockerfile`…), then by extension, else a plain file.
pub fn file_icon(name: &str) -> FileIcon {
    let lower = name.to_ascii_lowercase();
    if let Some(icon) = by_name(&lower) {
        return icon;
    }
    let ext = lower.rsplit_once('.').map_or("", |(stem, ext)| {
        // `.env`, `.gitignore`: a leading dot is not an extension.
        if stem.is_empty() { "" } else { ext }
    });
    by_extension(ext).unwrap_or(of(Icon::File, None))
}

fn by_name(lower: &str) -> Option<FileIcon> {
    Some(match lower {
        "cargo.lock" | "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" | "bun.lockb"
        | "bun.lock" | "poetry.lock" | "composer.lock" | "gemfile.lock" | "flake.lock"
        | "go.sum" => of(Icon::FileLock, None),
        "dockerfile" | "containerfile" | "makefile" | "gnumakefile" | "justfile"
        | "cmakelists.txt" | "rakefile" | "gemfile" | "procfile" => of(Icon::FileCog, Some(BLUE)),
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".ignore" | ".dockerignore"
        | ".editorconfig" | ".npmrc" | ".prettierrc" | ".eslintrc" => of(Icon::FileCog, None),
        "license" | "licence" | "copying" | "notice" | "authors" => {
            of(Icon::FileText, Some(YELLOW))
        }
        "readme" => of(Icon::FileText, Some(BLUE)),
        _ if lower == ".env" || lower.starts_with(".env.") => of(Icon::FileLock, Some(YELLOW)),
        _ => return None,
    })
}

fn by_extension(ext: &str) -> Option<FileIcon> {
    Some(match ext {
        // Code.
        "rs" | "zig" | "js" | "mjs" | "cjs" | "jsx" => of(Icon::FileCode, Some(YELLOW)),
        "ts" | "mts" | "cts" | "tsx" | "py" | "pyi" | "c" | "h" | "cc" | "cpp" | "cxx" | "hpp"
        | "hh" | "lua" | "css" | "fs" | "fsx" => of(Icon::FileCode, Some(BLUE)),
        "go" | "sql" | "dart" | "ex" | "exs" | "erl" | "clj" | "nix" => {
            of(Icon::FileCode, Some(CYAN))
        }
        "java" | "rb" | "swift" | "html" | "htm" | "svelte" | "scala" | "ml" | "mli" => {
            of(Icon::FileCode, Some(RED))
        }
        "kt" | "kts" | "php" | "scss" | "sass" | "less" | "hs" | "elm" | "jl" | "r" => {
            of(Icon::FileCode, Some(MAGENTA))
        }
        "cs" | "vue" | "sh" | "bash" | "zsh" | "fish" | "ps1" | "psm1" | "bat" | "cmd" | "vim"
        | "pl" | "asm" | "s" | "wasm" | "wat" | "proto" | "graphql" | "gql" => {
            of(Icon::FileCode, Some(GREEN))
        }
        // Data and configuration.
        "json" | "jsonc" | "json5" | "jsonl" | "ndjson" | "ipynb" => {
            of(Icon::FileJson, Some(YELLOW))
        }
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "xml" | "plist" | "properties"
        | "env" | "service" | "desktop" => of(Icon::FileCog, Some(CYAN)),
        "lock" => of(Icon::FileLock, None),
        "pem" | "key" | "crt" | "cer" | "p12" | "pfx" | "pub" | "gpg" | "asc" => {
            of(Icon::FileLock, Some(YELLOW))
        }
        // Text.
        "md" | "markdown" | "mdx" | "rst" | "adoc" | "org" | "tex" => {
            of(Icon::FileText, Some(BLUE))
        }
        "txt" | "log" | "csv" | "tsv" | "diff" | "patch" => of(Icon::FileText, None),
        // Media and archives.
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg" | "tif" | "tiff"
        | "avif" | "heic" | "psd" => of(Icon::FileImage, Some(MAGENTA)),
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "jar" | "war"
        | "deb" | "rpm" | "crate" | "whl" | "nupkg" => of(Icon::FileArchive, Some(RED)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_win_over_extensions() {
        assert_eq!(file_icon("Cargo.lock").icon, Icon::FileLock);
        assert_eq!(file_icon("package-lock.json").icon, Icon::FileLock);
        assert_eq!(file_icon("Dockerfile").icon, Icon::FileCog);
        assert_eq!(file_icon(".env.local").icon, Icon::FileLock);
        assert_eq!(file_icon("LICENSE").icon, Icon::FileText);
    }

    #[test]
    fn extensions_are_case_insensitive() {
        assert_eq!(file_icon("main.rs"), of(Icon::FileCode, Some(YELLOW)));
        assert_eq!(file_icon("App.TSX"), of(Icon::FileCode, Some(BLUE)));
        assert_eq!(file_icon("config.json").icon, Icon::FileJson);
        assert_eq!(file_icon("logo.PNG").icon, Icon::FileImage);
        assert_eq!(file_icon("dist.tar.gz").icon, Icon::FileArchive);
        assert_eq!(file_icon("README.md").icon, Icon::FileText);
    }

    #[test]
    fn unknown_and_dotfiles_are_plain_files() {
        assert_eq!(file_icon("data.bin"), of(Icon::File, None));
        assert_eq!(file_icon("noext"), of(Icon::File, None));
        // A leading dot is a name, not an extension.
        assert_eq!(file_icon(".rs"), of(Icon::File, None));
        assert_eq!(file_icon(".gitignore").icon, Icon::FileCog);
    }

    #[test]
    fn folders_are_blue_and_open_when_expanded() {
        assert_eq!(folder_icon(false), of(Icon::Folder, Some(BLUE)));
        assert_eq!(folder_icon(true).icon, Icon::FolderOpen);
    }
}
