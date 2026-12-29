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
