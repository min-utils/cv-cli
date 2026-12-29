use clap::{ArgAction, Parser, Subcommand, ValueEnum, ValueHint};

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
    #[arg(long)]
    pub list: bool,

    /// CSS file path or alias from config.json
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub style: Option<String>,

    /// Pandoc metadata file
    #[arg(long, value_hint = ValueHint::FilePath)]
    pub metadata_file: Option<String>,

    /// DOCX reference template file or alias
    #[arg(long, value_hint = ValueHint::FilePath)]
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
    #[arg(value_hint = ValueHint::FilePath)]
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
