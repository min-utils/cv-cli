use std::path::Path;

use clap::{ArgAction, Parser, Subcommand, ValueEnum, ValueHint};
use clap_complete::engine::{
    ArgValueCompleter, CompletionCandidate, PathCompleter, ValueCompleter,
};

use crate::config::{config_dir, read_config};
use crate::routes::{normalize_ext, supported_outputs_for};

fn complete_style_aliases(current: &std::ffi::OsStr) -> Vec<CompletionCandidate> {
    let prefix = current.to_string_lossy();
    let cfg = read_config(&config_dir());
    let mut candidates: Vec<CompletionCandidate> = cfg
        .styles
        .into_iter()
        .filter(|(name, _)| name.starts_with(prefix.as_ref()))
        .map(|(name, path)| CompletionCandidate::new(name).help(Some(path.into())))
        .collect();
    candidates.sort_by(|a, b| a.get_value().cmp(b.get_value()));
    candidates.extend(
        PathCompleter::file()
            .filter(|p| p.is_dir() || p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("css")))
            .complete(current),
    );
    candidates
}

fn complete_metadata_files(current: &std::ffi::OsStr) -> Vec<CompletionCandidate> {
    PathCompleter::file()
        .filter(|p| {
            p.is_dir()
                || p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        matches!(e.to_ascii_lowercase().as_str(), "yaml" | "yml" | "json" | "toml")
                    })
        })
        .complete(current)
}

fn find_previous_input_file(current: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let idx = args.iter().position(|a| a == "--")?;
    let cmd_args = &args[idx + 1..];
    // Skip binary name (cmd_args[0]) and flags.
    let mut skip_next = false;
    let mut positionals = Vec::new();
    for arg in cmd_args.iter().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if matches!(
            arg.as_str(),
            "--style" | "--metadata-file" | "--reference-doc" | "--wrap" | "--extract-media" | "--page-size"
        ) {
            skip_next = true;
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        positionals.push(arg.as_str());
    }
    if positionals.len() >= 2 && positionals.last().copied() == Some(current) {
        return Some(positionals[0].to_string());
    }
    if positionals.len() == 1 && current.is_empty() {
        return Some(positionals[0].to_string());
    }
    None
}

fn input_ext_of(input: &str) -> String {
    let path = Path::new(input);
    if path.is_dir() {
        return "dir".to_string();
    }
    let raw = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    normalize_ext(&raw).to_string()
}

fn complete_files_or_output(current: &std::ffi::OsStr) -> Vec<CompletionCandidate> {
    let cur = current.to_string_lossy();
    let Some(input) = find_previous_input_file(cur.as_ref()) else {
        return PathCompleter::any().complete(current);
    };

    let in_ext = input_ext_of(&input);
    let outs = supported_outputs_for(&in_ext);
    if outs.is_empty() {
        return PathCompleter::any().complete(current);
    }

    if cur.is_empty() {
        let stem = Path::new(&input)
            .with_extension("")
            .to_string_lossy()
            .into_owned();
        return outs
            .into_iter()
            .map(|ext| {
                CompletionCandidate::new(format!("{stem}.{ext}"))
                    .help(Some(format!("{in_ext} → {ext}").into()))
            })
            .collect();
    }

    if cur.starts_with('.') && !cur.contains('/') && !cur.starts_with("..") {
        return outs
            .into_iter()
            .map(|ext| (format!(".{ext}"), ext))
            .filter(|(cand, _)| cand.starts_with(cur.as_ref()))
            .map(|(cand, ext)| {
                CompletionCandidate::new(cand).help(Some(format!("{in_ext} → {ext}").into()))
            })
            .collect();
    }

    if let Some((base, typed_ext)) = cur.rsplit_once('.') {
        let ext_has_slash = typed_ext.contains('/');
        if !ext_has_slash {
            let mut candidates: Vec<CompletionCandidate> = outs
                .into_iter()
                .filter(|ext| ext.starts_with(typed_ext))
                .map(|ext| {
                    CompletionCandidate::new(format!("{base}.{ext}"))
                        .help(Some(format!("{in_ext} → {ext}").into()))
                })
                .collect();
            if !candidates.is_empty() {
                return candidates;
            }
            candidates.extend(PathCompleter::any().complete(current));
            return candidates;
        }
    }

    outs.into_iter()
        .map(|ext| {
            CompletionCandidate::new(format!("{cur}.{ext}"))
                .help(Some(format!("{in_ext} → {ext}").into()))
        })
        .collect()
}

fn complete_reference_doc_aliases(current: &std::ffi::OsStr) -> Vec<CompletionCandidate> {
    let prefix = current.to_string_lossy();
    let cfg = read_config(&config_dir());
    let mut candidates: Vec<CompletionCandidate> = cfg
        .reference_docs
        .into_iter()
        .filter(|(name, _)| name.starts_with(prefix.as_ref()))
        .map(|(name, path)| CompletionCandidate::new(name).help(Some(path.into())))
        .collect();
    candidates.sort_by(|a, b| a.get_value().cmp(b.get_value()));
    candidates.extend(
        PathCompleter::file()
            .filter(|p| p.is_dir() || p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("docx")))
            .complete(current),
    );
    candidates
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum WrapMode {
    None,
    Preserve,
}

impl WrapMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Preserve => "preserve",
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "cv",
    version,
    about = "Modular CLI format converter tool using system binaries"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Simulate without executing external tools
    #[arg(long)]
    pub dry_run: bool,

    /// Print supported conversion routes
    #[arg(long, exclusive = true)]
    pub list: bool,

    /// CSS file path or alias from config.json
    #[arg(long, value_hint = ValueHint::FilePath, add = ArgValueCompleter::new(complete_style_aliases))]
    pub style: Option<String>,

    /// Pandoc metadata file
    #[arg(long, value_hint = ValueHint::FilePath, add = ArgValueCompleter::new(complete_metadata_files))]
    pub metadata_file: Option<String>,

    /// DOCX reference template file or alias
    #[arg(long, value_hint = ValueHint::FilePath, add = ArgValueCompleter::new(complete_reference_doc_aliases))]
    pub reference_doc: Option<String>,

    /// Generate table of contents
    #[arg(long, action = ArgAction::SetTrue, overrides_with = "no_toc")]
    pub toc: bool,

    /// Disable table of contents
    #[arg(long, action = ArgAction::SetTrue, overrides_with = "toc")]
    pub no_toc: bool,

    /// Number section headings
    #[arg(long, action = ArgAction::SetTrue, overrides_with = "no_number_sections")]
    pub number_sections: bool,

    /// Disable section numbering
    #[arg(long, action = ArgAction::SetTrue, overrides_with = "number_sections")]
    pub no_number_sections: bool,

    /// Text wrapping mode for pandoc
    #[arg(long, value_enum)]
    pub wrap: Option<WrapMode>,

    /// Directory to extract embedded media into
    #[arg(long, value_hint = ValueHint::DirPath)]
    pub extract_media: Option<String>,

    /// Page size for PDF output
    #[arg(long, value_parser = ["a3", "a4", "a5", "letter", "legal"])]
    pub page_size: Option<String>,

    /// Input file(s) followed by output file
    #[arg(value_hint = ValueHint::AnyPath, add = ArgValueCompleter::new(complete_files_or_output))]
    pub files: Vec<String>,

    /// Extra arguments forwarded to the underlying tool (after --)
    #[arg(last = true, allow_hyphen_values = true)]
    pub passthrough: Vec<String>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Initialize ~/.config/convert-file/config.json and default styles
    Init,
    /// Generate shell completion script
    Completions { shell: clap_complete::Shell },
}

impl Cli {
    pub fn toc_override(&self) -> Option<bool> {
        if self.no_toc {
            Some(false)
        } else if self.toc {
            Some(true)
        } else {
            None
        }
    }

    pub fn number_sections_override(&self) -> Option<bool> {
        if self.no_number_sections {
            Some(false)
        } else if self.number_sections {
            Some(true)
        } else {
            None
        }
    }
}
