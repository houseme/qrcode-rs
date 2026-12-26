//! Competing CLI generation and validation inputs.

#![cfg(feature = "cli-bin")]

use std::process::Command;

#[test]
fn verify_requires_png_generation_before_reading_input() {
    for args in [
        &["--input", "missing"][..],
        &["-f", "svg", "--input", "missing"],
        &["-f", "json", "--input", "missing"],
        &["-f", "svg", "--batch", "missing", "-o", "out"],
        &["-f", "png", "validate", "missing"],
        &["-f", "png", "decode", "missing"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_qrencodes")).arg("--verify").args(args).output().unwrap();
        assert!(!result.status.success(), "{args:?}");
        assert!(result.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains("--verify") && !stderr.contains("missing"), "{args:?} {stderr}");
    }
}

#[test]
fn check_only_rejects_output_and_packaging_before_opening_input() {
    for args in [
        &["--batch-check"][..],
        &["--batch-check", "--batch", "missing", "-o", "out"],
        &["--batch-check", "--batch", "missing", "--batch-pack", "zip"],
        &["--batch-check", "--batch", "missing", "--batch-pack", "grid", "-f", "png"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_qrencodes")).args(args).output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!error.contains("open batch input") && error.contains("--batch-check"), "{error}");
    }
}

#[test]
fn generation_inputs_cannot_be_silently_ignored_by_the_validate_command() {
    for (arguments, expected) in [
        (vec!["alpha", "validate", "missing-image"], "TEXT cannot be used together with validate"),
        (
            vec!["--batch", "missing-records", "validate", "missing-image"],
            "--batch cannot be used together with validate",
        ),
        (
            vec!["alpha", "--batch", "missing-records", "validate", "missing-image"],
            "--batch cannot be used together with TEXT",
        ),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_qrencodes")).args(arguments).output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        assert_eq!(String::from_utf8(result.stderr).unwrap(), format!("error: {expected}\n"));
    }
}

#[test]
fn the_existing_batch_text_conflict_message_and_priority_are_preserved() {
    let result = Command::new(env!("CARGO_BIN_EXE_qrencodes"))
        .args(["alpha", "--batch", "missing-records", "--parallel", "-f", "png", "--size", "0"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(String::from_utf8(result.stderr).unwrap(), "error: --batch cannot be used together with TEXT\n");
}
