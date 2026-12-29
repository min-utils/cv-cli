use std::fs;
use std::process::Command;

fn cv_bin() -> &'static str {
    env!("CARGO_BIN_EXE_cv")
}

#[test]
fn dry_run_does_not_create_output_parent_dir_or_file() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let input = tmp.path().join("input.md");
    fs::write(&input, "# Hello\n").expect("write input");

    let out_dir = tmp.path().join("nested").join("new_dir");
    let output = out_dir.join("out.pdf");

    let status = Command::new(cv_bin())
        .args(["--dry-run"])
        .arg(&input)
        .arg(&output)
        .output()
        .expect("run cv");

    let stdout = String::from_utf8_lossy(&status.stdout);
    let stderr = String::from_utf8_lossy(&status.stderr);
    assert!(status.status.success(), "stderr: {stderr}\nstdout: {stdout}");
    assert!(!out_dir.exists(), "dry-run must not create output parent dir");
    assert!(!output.exists(), "dry-run must not create output file");
    assert!(stdout.contains("[dry-run]"), "stdout missing [dry-run]: {stdout}");
    assert!(stdout.contains("(dry-run)"), "stdout missing (dry-run): {stdout}");
}

#[test]
fn dry_run_two_step_md_to_doc_prints_both_commands() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let input = tmp.path().join("note.md");
    fs::write(&input, "# Title\n").expect("write input");

    let out_dir = tmp.path().join("out_doc_dir");
    let output = out_dir.join("note.doc");

    let status = Command::new(cv_bin())
        .args(["--dry-run"])
        .arg(&input)
        .arg(&output)
        .output()
        .expect("run cv");

    let stdout = String::from_utf8_lossy(&status.stdout);
    let stderr = String::from_utf8_lossy(&status.stderr);
    assert!(status.status.success(), "stderr: {stderr}\nstdout: {stdout}");
    assert!(!out_dir.exists(), "dry-run must not create output parent dir");
    assert!(stdout.contains("pandoc"), "stdout missing pandoc: {stdout}");
    assert!(stdout.contains("soffice"), "stdout missing soffice: {stdout}");
}

#[test]
fn dry_run_pdf_to_png_prints_planned_multipage_preview() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let input = tmp.path().join("slides.pdf");
    fs::write(&input, "%PDF-1.4\n").expect("write input");

    let out_dir = tmp.path().join("pages");
    let output = out_dir.join("slide.png");

    let status = Command::new(cv_bin())
        .args(["--dry-run"])
        .arg(&input)
        .arg(&output)
        .output()
        .expect("run cv");

    let stdout = String::from_utf8_lossy(&status.stdout);
    let stderr = String::from_utf8_lossy(&status.stderr);
    assert!(status.status.success(), "stderr: {stderr}\nstdout: {stdout}");
    assert!(!out_dir.exists(), "dry-run must not create output parent dir");
    assert!(stdout.contains("[dry-run preview]"), "stdout missing preview header: {stdout}");
    assert!(stdout.contains("slide-1.png [planned]"), "stdout missing slide-1.png: {stdout}");
    assert!(stdout.contains("slide-N.png [planned, one per page]"), "stdout missing slide-N.png: {stdout}");
}

#[test]
fn completions_generates_valid_scripts_for_major_shells() {
    for shell in ["bash", "zsh", "fish"] {
        let output = Command::new(cv_bin())
            .args(["completions", shell])
            .output()
            .expect("run cv completions");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "{shell} failed: stderr={stderr}"
        );
        assert!(!stdout.trim().is_empty(), "{shell} completion is empty");
        for token in ["dry-run", "list", "style", "init", "completions"] {
            assert!(
                stdout.contains(token),
                "{shell} completion missing '{token}'"
            );
        }
        if shell == "zsh" {
            for hint in [
                "--style=[CSS file path or alias from config.json]:STYLE:_files",
                "--metadata-file=[Pandoc metadata file]:METADATA_FILE:_files",
                "--reference-doc=[DOCX reference template file or alias]:REFERENCE_DOC:_files",
                "--extract-media=[Directory to extract embedded media into]:EXTRACT_MEDIA:_files -/",
                "::files -- Input file(s) followed by output file:_files",
            ] {
                assert!(
                    stdout.contains(hint),
                    "zsh completion missing value hint '{hint}'"
                );
            }
        }
    }
}

#[test]
fn dynamic_completion_env_outputs_registration_and_candidates() {
    for shell in ["bash", "zsh", "fish"] {
        let output = Command::new(cv_bin())
            .env("COMPLETE", shell)
            .output()
            .expect("run dynamic completion registration");

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "COMPLETE={shell} failed: stderr={stderr}"
        );
        assert!(
            !stdout.trim().is_empty(),
            "COMPLETE={shell} registration script is empty"
        );
        if shell == "zsh" {
            assert!(
                stdout.contains("_describe -t outputs 'outputs'"),
                "zsh registration script missing outputs group: {stdout}"
            );
            assert!(
                stdout.contains("_describe -t options 'options'"),
                "zsh registration script missing options group: {stdout}"
            );
        }
    }

    let tmp = tempfile::tempdir().expect("tempdir");
    let cfg_dir = tmp.path().join(".config").join("convert-file");
    fs::create_dir_all(&cfg_dir).expect("create config dir");
    fs::write(
        cfg_dir.join("config.json"),
        r#"{"styles":{"blog":"~/theme.css"},"referenceDocs":{"modern":"~/modern.docx"}}"#,
    )
    .expect("write config.json");

    let style_out = Command::new(cv_bin())
        .env("HOME", tmp.path())
        .env("COMPLETE", "zsh")
        .env("_CLAP_COMPLETE_INDEX", "2")
        .args(["--", "cv", "--style", ""])
        .output()
        .expect("run dynamic completion for --style");

    let stdout = String::from_utf8_lossy(&style_out.stdout);
    let stderr = String::from_utf8_lossy(&style_out.stderr);
    assert!(style_out.status.success(), "stderr={stderr}");
    assert!(
        stdout.contains("blog"),
        "expected style alias 'blog' in dynamic completion output: {stdout}"
    );
}

#[test]
fn output_shorthand_dot_ext_resolves_to_input_stem() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let input = tmp.path().join("note.md");
    fs::write(&input, "# Title\n").expect("write input");

    let output = Command::new(cv_bin())
        .args(["--dry-run"])
        .arg(&input)
        .arg(".pdf")
        .output()
        .expect("run cv with .pdf shorthand");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stderr={stderr}\nstdout={stdout}");
    let expected = tmp.path().join("note.pdf");
    assert!(
        stdout.contains(&expected.to_string_lossy().into_owned()),
        "expected resolved output '{}' in stdout: {stdout}",
        expected.display()
    );
}

#[test]
fn dynamic_output_completion_handles_three_modes() {
    let run_complete = |args: &[&str], index: &str| {
        let out = Command::new(cv_bin())
            .env("COMPLETE", "zsh")
            .env("_CLAP_COMPLETE_INDEX", index)
            .arg("--")
            .args(args)
            .output()
            .expect("run dynamic output completion");
        assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    // 1. Empty output -> <input_stem>.<ext>, without flags (--dry-run, --help, etc.)
    let empty_out = run_complete(&["cv", "note.md", ""], "2");
    assert!(
        empty_out.contains("note.pdf"),
        "empty output should suggest note.pdf: {empty_out}"
    );
    assert!(
        !empty_out.contains("--dry-run"),
        "empty output should not suggest flags without leading '-': {empty_out}"
    );

    // 1b. Leading '-' or '--' -> shows flags
    let flag_out = run_complete(&["cv", "note.md", "--"], "2");
    assert!(
        flag_out.contains("--dry-run"),
        "leading '--' should suggest flags: {flag_out}"
    );

    // 2. Output stem given -> <stem>.<ext>
    let stem_out = run_complete(&["cv", "note.md", "report"], "2");
    assert!(
        stem_out.contains("report.pdf"),
        "stem output should suggest report.pdf: {stem_out}"
    );

    // 3. Dot shorthand -> .<ext>
    let dot_out = run_complete(&["cv", "note.md", "."], "2");
    assert!(
        dot_out.contains(".pdf"),
        "dot output should suggest .pdf: {dot_out}"
    );

    // 4. Relative path prefix -> <path>.<ext> (not swallowed as dot shorthand)
    let rel_out = run_complete(&["cv", "note.md", "./report"], "2");
    assert!(
        rel_out.contains("./report.pdf"),
        "relative path output should suggest ./report.pdf: {rel_out}"
    );
}

#[test]
fn metadata_file_completion_filters_by_extension() {
    let tmp = tempfile::tempdir().expect("tempdir");
    fs::write(tmp.path().join("meta.yaml"), "title: Hi\n").expect("write meta.yaml");
    fs::write(tmp.path().join("meta.json"), "{}\n").expect("write meta.json");
    fs::write(tmp.path().join("notes.txt"), "ignore\n").expect("write notes.txt");

    let out = Command::new(cv_bin())
        .current_dir(tmp.path())
        .env("COMPLETE", "zsh")
        .env("_CLAP_COMPLETE_INDEX", "2")
        .args(["--", "cv", "--metadata-file", ""])
        .output()
        .expect("run metadata-file completion");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("meta.yaml"), "expected meta.yaml: {stdout}");
    assert!(stdout.contains("meta.json"), "expected meta.json: {stdout}");
    assert!(!stdout.contains("notes.txt"), "should filter out notes.txt: {stdout}");
}
