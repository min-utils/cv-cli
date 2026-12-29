mod cli;
mod config;
mod converters;
mod core;
mod defaults_css;
mod dry_run_preview;
mod error;
mod routes;
mod ui;

use std::io;
use std::path::Path;

use clap::{CommandFactory, Parser};

use crate::cli::{Cli, Commands};
use crate::config::{cmd_init, config_dir, load_defaults, read_config, resolve_alias};
use crate::converters::mermaid::{has_mermaid_blocks, try_preprocess_mermaid};
use crate::converters::obsidian::{
    find_obsidian_vault_root, get_obsidian_resource_paths, has_obsidian_embeds,
    preprocess_obsidian_embeds,
};
use crate::converters::{ConversionFlags, ConvertContext};
use crate::defaults_css::{BLUE, GREEN, NC, RED};
use crate::dry_run_preview::format_dry_run_preview;
use crate::error::CvError;
use crate::routes::{dispatch, is_supported, normalize_ext, required_tool, supported_routes};
use crate::ui::spinner::with_spinner;

fn ext_of(path: &str) -> String {
    let raw = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    normalize_ext(&raw).to_string()
}

fn resolve_output_shorthand(input: &str, output: &str) -> String {
    if let Some(ext) = output.strip_prefix('.')
        && !ext.is_empty() && !ext.contains('/') && !ext.contains('.') {
            return Path::new(input)
                .with_extension(ext)
                .to_string_lossy()
                .into_owned();
        }
    output.to_string()
}

fn assert_tool_available(tool: &str, dry_run: bool) -> Result<(), CvError> {
    if dry_run {
        return Ok(());
    }
    if which::which(tool).is_err() {
        return Err(CvError::cli(format!(
            "{RED}Missing dependency:{NC} '{tool}' was not found in PATH."
        )));
    }
    Ok(())
}

async fn run(cli: Cli) -> Result<(), CvError> {
    if let Some(cmd) = cli.command {
        match cmd {
            Commands::Init => return cmd_init(),
            Commands::Completions { shell } => {
                let mut command = Cli::command();
                clap_complete::generate(shell, &mut command, "cv", &mut io::stdout());
                return Ok(());
            }
        }
    }

    if cli.list {
        println!("{BLUE}Supported conversions:{NC}");
        for route in supported_routes() {
            println!("- {route}");
        }
        return Ok(());
    }

    if cli.files.len() < 2 {
        Cli::command().print_help().ok();
        println!();
        return Err(CvError::cli("Input and output files are required."));
    }

    let (input, raw_output, multi_inputs) = if cli.files.len() > 2 {
        let out = cli.files.last().unwrap().clone();
        let ins = cli.files[..cli.files.len() - 1].to_vec();
        (ins[0].clone(), out, ins)
    } else {
        (cli.files[0].clone(), cli.files[1].clone(), Vec::new())
    };
    let output = resolve_output_shorthand(&input, &raw_output);

    if !Path::new(&input).exists() {
        return Err(CvError::cli(format!(
            "{RED}Error:{NC} Input file '{input}' not found."
        )));
    }

    let is_dir = Path::new(&input).is_dir();
    let in_ext = if is_dir {
        "dir".to_string()
    } else {
        ext_of(&input)
    };
    let out_ext = ext_of(&output);
    if in_ext.is_empty() || out_ext.is_empty() {
        return Err(CvError::cli(format!(
            "{RED}Error:{NC} Both input and output need file extensions."
        )));
    }

    let route = format!("{in_ext}:{out_ext}");
    if !is_supported(&route) {
        return Err(CvError::cli(format!("{RED}Unsupported conversion:{NC} {route}")));
    }
    let tool = required_tool(&route);

    let cfg_dir = config_dir();
    let cfg = read_config(&cfg_dir);
    let mut flags = ConversionFlags {
        style: cli.style.clone(),
        metadata_file: cli.metadata_file.clone(),
        reference_doc: cli.reference_doc.clone(),
        toc: cli.toc_override(),
        number_sections: cli.number_sections_override(),
        wrap: cli.wrap.map(|w| w.as_str().to_string()),
        extract_media: cli.extract_media.clone(),
        page_size: cli.page_size.clone(),
    };

    if let Some(ref s) = flags.style
        && let Some(alias) = resolve_alias(s, &cfg.styles) {
            flags.style = Some(alias.to_string());
        }
    if let Some(ref r) = flags.reference_doc
        && let Some(alias) = resolve_alias(r, &cfg.reference_docs) {
            flags.reference_doc = Some(alias.to_string());
        }

    let defaults = load_defaults(&route, &cfg_dir);
    if flags.style.is_none() {
        flags.style = defaults.css;
    }
    if flags.metadata_file.is_none() {
        flags.metadata_file = defaults.metadata_file;
    }
    if flags.reference_doc.is_none() {
        flags.reference_doc = defaults.reference_doc;
    }
    if flags.toc.is_none() {
        flags.toc = defaults.toc;
    }
    if flags.number_sections.is_none() {
        flags.number_sections = defaults.number_sections;
    }
    if flags.wrap.is_none() {
        flags.wrap = defaults.wrap;
    }
    if flags.extract_media.is_none() {
        flags.extract_media = defaults.extract_media;
    }
    if flags.page_size.is_none() {
        flags.page_size = defaults.page_size;
    }

    let mut resource_paths = Vec::new();
    let mut _temp_md_dir = None;
    let mut actual_input = input.clone();

    if !is_dir && matches!(in_ext.as_str(), "md" | "markdown") {
        resource_paths = get_obsidian_resource_paths(Path::new(&input));
        if !cli.dry_run {
            let original = tokio::fs::read_to_string(&input).await?;
            let mut content = original.clone();
            if has_obsidian_embeds(&content) {
                let abs = std::fs::canonicalize(&input).unwrap_or_else(|_| Path::new(&input).to_path_buf());
                let input_dir = abs.parent().unwrap_or_else(|| Path::new("."));
                let vault = find_obsidian_vault_root(input_dir);
                content = preprocess_obsidian_embeds(&content, input_dir, vault.as_deref());
            }
            if has_mermaid_blocks(&content) {
                content = try_preprocess_mermaid(&content, false).await?;
            }
            if content != original {
                let td = tempfile::Builder::new().prefix("cv-md-").tempdir()?;
                let tmp_path = td.path().join("input.md");
                tokio::fs::write(&tmp_path, content).await?;
                actual_input = tmp_path.to_string_lossy().into_owned();
                _temp_md_dir = Some(td);
            }
        }
    }

    if let Some(t) = tool {
        assert_tool_available(t, cli.dry_run)?;
    }
    if !cli.dry_run
        && let Some(parent) = Path::new(&output).parent()
            && !parent.as_os_str().is_empty() {
                tokio::fs::create_dir_all(parent).await?;
            }

    let mut ctx = ConvertContext {
        dry_run: cli.dry_run,
        passthrough_args: cli.passthrough,
        flags,
        inputs: multi_inputs,
        resource_paths,
    };

    let label = format!("Converting {route}...");
    let extract_media = ctx.flags.extract_media.clone();
    with_spinner(&label, cli.dry_run, dispatch(&route, &actual_input, &output, &mut ctx)).await?;

    if cli.dry_run {
        println!(
            "\n{}",
            format_dry_run_preview(&route, &input, &output, extract_media.as_deref())
        );
    }

    let suffix = if cli.dry_run { " (dry-run)" } else { "" };
    println!("\n{GREEN}Conversion successful:{NC} {output}{suffix}");
    Ok(())
}

fn completion_command() -> clap::Command {
    let cmd = Cli::command();
    let args: Vec<String> = std::env::args().collect();
    if let Some(dd) = args.iter().position(|a| a == "--") {
        let index: Option<usize> = std::env::var("_CLAP_COMPLETE_INDEX")
            .ok()
            .and_then(|s| s.parse().ok());
        let cur = index
            .and_then(|i| args.get(dd + 1 + i))
            .map(String::as_str)
            .unwrap_or("");
        if !cur.starts_with('-') {
            return cmd.mut_args(|arg| {
                if arg.is_positional() {
                    arg
                } else {
                    arg.hide(true)
                }
            });
        }
    }
    cmd
}

fn print_grouped_zsh_completer() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let is_zsh = std::env::var("COMPLETE").ok().as_deref() == Some("zsh");
    let is_registration = !args.iter().any(|a| a == "--");
    if !is_zsh || !is_registration {
        return false;
    }
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "cv".to_string());
    print!(
        r#"#compdef cv
function _clap_dynamic_completer_cv() {{
    local _CLAP_COMPLETE_INDEX=$(expr $CURRENT - 1)
    local _CLAP_IFS=$'\n'

    local completions=("${{(@f)$( \
        _CLAP_IFS="$_CLAP_IFS" \
        _CLAP_COMPLETE_INDEX="$_CLAP_COMPLETE_INDEX" \
        COMPLETE="zsh" \
        {exe} -- "${{words[@]}}" 2>/dev/null \
    )}}")

    if [[ -n $completions ]]; then
        local -a dirs=()
        local -a flags=()
        local -a outputs=()
        local completion
        for completion in $completions; do
            local value="${{completion%%:*}}"
            if [[ "$value" == */ ]]; then
                local dir_no_slash="${{value%/}}"
                if [[ "$completion" == *:* ]]; then
                    local desc="${{completion#*:}}"
                    dirs+=("$dir_no_slash:$desc")
                else
                    dirs+=("$dir_no_slash")
                fi
            elif [[ "$value" == -* ]]; then
                flags+=("$completion")
            else
                outputs+=("$completion")
            fi
        done
        [[ -n $dirs ]] && _describe -t directories 'directories' dirs -S '/' -r '/'
        [[ -n $outputs ]] && _describe -t outputs 'outputs' outputs
        [[ -n $flags ]] && _describe -t options 'options' flags
    fi
}}

compdef _clap_dynamic_completer_cv cv
"#
    );
    true
}

#[tokio::main]
async fn main() {
    if print_grouped_zsh_completer() {
        return;
    }
    clap_complete::CompleteEnv::with_factory(completion_command).complete();
    let cli = Cli::parse();
    if let Err(err) = run(cli).await {
        eprintln!("{err}");
        std::process::exit(err.exit_code());
    }
}
