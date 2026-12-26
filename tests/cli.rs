//! Smoke tests for the `qrencodes` CLI binary.
//!
//! These only run when the `cli` feature is enabled (which is what builds the
//! binary under test). Run with `cargo test --all-features`.

#![cfg(feature = "cli")]

use std::io::Write;
use std::process::{Command, Stdio};
use std::time;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_qrencodes"))
}

fn temporary_directory(name: &str) -> std::path::PathBuf {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("qrencodes_cli_{name}_{}_{stamp}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    dir
}

// Decode stored local records to verify the archive contains complete rendered
// payloads, rather than checking only its signature or embedded file names.
fn stored_zip_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut offset = 0;
    let mut entries = Vec::new();
    while bytes.get(offset..offset + 4) == Some(b"PK\x03\x04") {
        let compression = u16::from_le_bytes(bytes[offset + 8..offset + 10].try_into().unwrap());
        assert_eq!(compression, 0);
        let size = u32::from_le_bytes(bytes[offset + 18..offset + 22].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes(bytes[offset + 26..offset + 28].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(bytes[offset + 28..offset + 30].try_into().unwrap()) as usize;
        let name_start = offset + 30;
        let payload_start = name_start + name_len + extra_len;
        let name = String::from_utf8(bytes[name_start..name_start + name_len].to_vec()).unwrap();
        let payload = bytes[payload_start..payload_start + size].to_vec();
        entries.push((name, payload));
        offset = payload_start + size;
    }
    assert_eq!(&bytes[offset..offset + 4], b"PK\x01\x02");
    assert_eq!(&bytes[bytes.len() - 22..bytes.len() - 18], b"PK\x05\x06");
    entries
}

#[test]
fn batch_check_reports_all_selected_records_in_order_without_values() {
    let good = "https://example.com/01/09520123456788/10/private";
    let bad = "https://example.com/01/09520123456789/10/private";
    for (format, input, positions) in [
        ("lines", format!("\n{good}\n{bad}\n\n{good}\n{bad}\n"), [2, 3, 5, 6]),
        ("csv", format!("\n{good},\"a\nb\"\n{bad},b\n{good},c\n{bad},d"), [2, 4, 5, 6]),
        ("jsonl", format!("{{}}\n\"{good}\"\n{{\"text\":42}}\n\n\"{good}\"\n{{bad"), [2, 3, 5, 6]),
        ("json", format!(r#"[{{}},"{good}",42,"",{{"text":"{good}"}},"{bad}"]"#), [2, 3, 5, 6]),
    ] {
        let mut reports = Vec::new();
        for parallel in [false, true] {
            let mut command = bin();
            command.args([
                "--batch",
                "-",
                "--batch-format",
                format,
                "--batch-check",
                "--gs1-digital-link",
                "--verify",
                "-f",
                "png",
                "--size",
                "4",
            ]);
            if parallel {
                command.arg("--parallel");
            }
            let mut child =
                command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            let result = child.wait_with_output().unwrap();
            assert_eq!(result.status.code(), Some(1));
            let error = String::from_utf8(result.stderr).unwrap();
            assert!(error.contains("2 of 4"), "{format}: {error}");
            let report = String::from_utf8(result.stdout).unwrap();
            for value in ["private", "0952012345678", "example.com"] {
                assert!(!report.contains(value) && !error.contains(value));
            }
            assert_eq!(report.lines().count(), 4);
            for (i, row) in report.lines().enumerate() {
                let item: serde_json::Value = serde_json::from_str(row).unwrap();
                assert_eq!(item["record"], i + 1);
                assert_eq!(item[if format == "json" { "item" } else { "line" }], positions[i]);
                assert_eq!(item["ok"], i % 2 == 0);
                assert_eq!(item["file"], format!("qr-{:04}.png", i + 1));
                assert_eq!(item["error"].is_string(), i % 2 == 1);
            }
            reports.push(report);
        }
        assert_eq!(reports[0], reports[1]);
    }
}

#[test]
fn batch_check_recovers_after_bad_utf8_in_independent_records() {
    let dir = temporary_directory("batch_utf8");
    let input = dir.join("records");
    for (format, bytes) in
        [("lines", &b"first\n\nprivate\xff\nlast"[..]), ("jsonl", &b"\"first\"\r\n\r\n\"private\xff\"\r\n\"last\""[..])]
    {
        std::fs::write(&input, bytes).unwrap();
        for parallel in [false, true] {
            let mut command = bin();
            command.arg("--batch").arg(&input).args(["--batch-format", format, "--batch-check", "-f", "svg"]);
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            let error = String::from_utf8(result.stderr).unwrap();
            assert_eq!(result.status.code(), Some(1));
            assert!(error.contains("1 of 3"), "{error}");
            let report = String::from_utf8(result.stdout).unwrap();
            assert!(!report.contains("private") && !error.contains("private"));
            let rows: Vec<serde_json::Value> = report.lines().map(|s| serde_json::from_str(s).unwrap()).collect();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[1]["line"], 3);
            assert!(rows[1]["error"].as_str().unwrap().contains("UTF-8"));
            assert_eq!(rows[2]["line"], 4);
            assert_eq!(rows[2]["record"], 3);
            assert_eq!(rows[2]["ok"], true);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn checked_batches_keep_the_first_bad_label_and_publish_nothing() {
    let dir = temporary_directory("checked_failure");
    let input = dir.join("records");
    let good = "https://example.com/01/09520123456788";
    std::fs::write(&input, format!("{}\n{good}/10/secret%\n{good}?17=991332\n", format!("{good}\n").repeat(66)))
        .unwrap();
    for pack in ["directory", "zip", "grid"] {
        let path = dir.join(pack);
        let existing = if pack == "directory" {
            std::fs::create_dir(&path).unwrap();
            path.join("qr-0001.png")
        } else {
            path.clone()
        };
        std::fs::write(&existing, b"unchanged").unwrap();
        for parallel in [false, true] {
            let mut command = bin();
            command
                .args(["--batch"])
                .arg(&input)
                .args(["--gs1-digital-link", "--batch-pack", pack, "-f", "png", "--size", "3", "-o"])
                .arg(&path);
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            assert_eq!(result.status.code(), Some(1));
            assert!(result.stdout.is_empty());
            let error = String::from_utf8(result.stderr).unwrap();
            assert!(error.contains("record 67 (line 68)") && error.contains("invalid 10"), "{error}");
            assert!(!error.contains("secret"));
            assert_eq!(std::fs::read(&existing).unwrap(), b"unchanged");
            if pack == "directory" {
                assert_eq!(std::fs::read_dir(&path).unwrap().count(), 1);
            }
        }
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn verified_micro_labels_match_unchecked_outputs_in_every_package() {
    let dir = temporary_directory("verified_micro");
    let input = dir.join("records");
    std::fs::write(&input, "12345\nA\n12345\na\n12345678901234567890\n").unwrap();
    for pack in ["directory", "zip", "grid"] {
        let mut results = Vec::new();
        for (verify, parallel) in [(false, false), (true, false), (true, true)] {
            let output = dir.join(format!("{pack}-{verify}-{parallel}"));
            let mut command = bin();
            command
                .arg("--batch")
                .arg(&input)
                .args(["--batch-pack", pack, "--micro", "-e", "L", "--invert", "-f", "png", "-o"])
                .arg(&output);
            if verify {
                command.arg("--verify");
            }
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            assert!(result.status.success(), "{pack}: {}", String::from_utf8_lossy(&result.stderr));
            let files = if pack == "directory" {
                (1..=5).map(|n| std::fs::read(output.join(format!("qr-{n:04}.png"))).unwrap()).collect::<Vec<_>>()
            } else {
                vec![std::fs::read(output).unwrap()]
            };
            results.push(files);
        }
        assert!(results[0] == results[1] && results[0] == results[2], "{pack}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn verified_sheet_budget_includes_unused_cells_before_publication() {
    let dir = temporary_directory("grid_budget");
    let input = dir.join("records");
    let output = dir.join("sheet.png");
    std::fs::write(&input, "a\n").unwrap();
    std::fs::write(&output, "original").unwrap();
    // Empty cells count toward both the total area and the decoded side length.
    for (columns, size, message) in [("2", "100", "pixel limit"), ("1200", "1", "side limit")] {
        let result = bin()
            .arg("--batch")
            .arg(&input)
            .args(["--batch-pack", "grid", "--grid-columns", columns, "-f", "png", "--size", size, "--verify", "-o"])
            .arg(&output)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains(message));
        assert_eq!(std::fs::read(&output).unwrap(), b"original");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_describes_the_encoded_symbol_without_disclosing_the_payload() {
    for (args, kind, number, width, mode) in [
        (vec!["--micro", "-e", "L", "12345"], "micro", 1, 11, "Numeric"),
        (vec!["-v", "5", "-e", "L", "private"], "normal", 5, 37, "Byte"),
    ] {
        let result = bin().args(["-f", "json"]).args(&args).output().unwrap();
        assert!(result.status.success(), "{:?}", result.stderr);
        let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(value["version"], serde_json::json!({"kind":kind,"number":number}));
        assert_eq!(value["ec_level"], "L");
        assert_eq!(value["width"], width);
        assert_eq!(value["modes"], serde_json::json!([mode]));
        assert!(value["remaining_capacity_bits"].is_u64());
        assert!(value["mask_penalty_score"].is_u64());
        assert!(!value.to_string().contains(args.last().unwrap()));
    }
}

#[test]
fn parallel_micro_batch_selects_versions_per_record() {
    let dir = temporary_directory("micro_json");
    let file = dir.join("records.txt");
    std::fs::write(&file, "12345\nA\na\n").unwrap();
    let result = bin()
        .args(["--micro", "-e", "L", "--parallel", "--batch"])
        .arg(file)
        .args(["-f", "json", "-o"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    for index in 1..=3 {
        let bytes = std::fs::read(dir.join(format!("qr-{index:04}.json"))).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(value["version"], serde_json::json!({"kind":"micro","number":index}));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn encoding_options_reject_conflicts_before_reading_input() {
    for args in [
        vec!["-i", "missing", "text"],
        vec!["-i", "missing", "--batch", "records"],
        vec!["-i", "missing", "decode", "image.png"],
        vec!["--micro", "validate", "image.png"],
        vec!["--micro", "--qr-version", "2", "text"],
        vec!["--micro", "--input", "missing"],
    ] {
        let result = bin().args(&args).output().unwrap();
        assert!(!result.status.success(), "{args:?}");
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains("cannot be used"), "{args:?}");
    }
}

#[test]
fn help_exits_zero() {
    let out = bin().arg("--help").output().expect("spawn qrencodes");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("Usage:"));
}

#[test]
fn version_flag_exits_zero() {
    let out = bin().arg("--version").output().expect("spawn qrencodes");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("qrencodes"));
}

#[test]
fn string_format_to_stdout() {
    let out = bin().args(["-f", "string", "--no-quiet-zone", "hi"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains('#'));
}

#[test]
fn unicode_invert_swaps_palette_in_all_modes() {
    use qrcode_rs::render::{Pixel, unicode};
    use qrcode_rs::{Color, EcLevel, QrCode};

    fn expected<P: Pixel<Image = String>>(code: &QrCode, quiet_zone: bool, invert: bool) -> String {
        let mut renderer = code.render::<P>();
        renderer.quiet_zone(quiet_zone);
        if invert {
            renderer.dark_color(P::default_color(Color::Light)).light_color(P::default_color(Color::Dark));
        }
        renderer.build()
    }

    let text = "issue 42";
    let code = QrCode::with_error_correction_level(text, EcLevel::M).unwrap();
    for quiet_zone in [true, false] {
        for invert in [false, true] {
            let cases = [
                ("dense1x2", expected::<unicode::Dense1x2>(&code, quiet_zone, invert)),
                ("dense2x2", expected::<unicode::Dense2x2>(&code, quiet_zone, invert)),
                ("dense3x2", expected::<unicode::Dense3x2>(&code, quiet_zone, invert)),
                ("braille", expected::<unicode::Braille>(&code, quiet_zone, invert)),
            ];
            for (mode, expected) in cases {
                let mut command = bin();
                command.args(["-f", "unicode", "--unicode-mode", mode, text]);
                if !quiet_zone {
                    command.arg("--no-quiet-zone");
                }
                if invert {
                    command.arg("--invert");
                }
                let out = command.output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                let actual = String::from_utf8(out.stdout).unwrap();
                assert!(actual == expected, "wrong palette for {mode}, quiet_zone={quiet_zone}, invert={invert}");
            }
        }
    }
}

#[test]
fn svg_to_file() {
    let path = std::env::temp_dir().join(format!("qrencodes_cli_{}.svg", line!()));
    let out = bin().args(["-f", "svg", "-o"]).arg(&path).arg("hello").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains("<svg"));
}

#[test]
fn png_to_file_is_valid_png() {
    let path = std::env::temp_dir().join(format!("qrencodes_cli_{}.png", line!()));
    let out = bin().args(["-f", "png", "-o"]).arg(&path).arg("hello").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let bytes = std::fs::read(&path).unwrap();
    // PNG signature: 89 50 4E 47 0D 0A 1A 0A
    assert_eq!(&bytes[..8], &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
}

#[test]
fn verify_preserves_png_bytes_after_text_stdin_normalization() {
    let cases: &[(&str, &[&str])] = &[("中文标签", &[]), ("12345", &["--micro", "-e", "L", "--invert"]), ("", &[])];
    for &(text, options) in cases {
        let baseline = bin().args(["-f", "png", text]).args(options).output().unwrap();
        assert!(baseline.status.success(), "{}", String::from_utf8_lossy(&baseline.stderr));
        assert!(baseline.stdout.starts_with(b"\x89PNG\r\n\x1a\n"));

        let mut child = bin()
            .args(["-f", "png", "--verify"])
            .args(options)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        write!(child.stdin.take().unwrap(), "{text}\r\n").unwrap();
        let verified = child.wait_with_output().unwrap();
        assert!(verified.status.success(), "{}", String::from_utf8_lossy(&verified.stderr));
        assert!(verified.stdout == baseline.stdout, "changed PNG for {text:?}");
    }
}

#[test]
fn stdin_input() {
    let mut child =
        bin().args(["-f", "string", "--no-quiet-zone"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"piped").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains('#'));
}

#[test]
fn invalid_version_errors() {
    let out = bin().args(["-v", "99", "hi"]).output().unwrap();
    assert!(!out.status.success(), "expected non-zero exit for -v 99");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("1 and 40") || stderr.contains("QR version"));
}

#[test]
fn batch_writes_multiple_files() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("qrencodes_cli_batch_{stamp}"));
    let list = std::env::temp_dir().join(format!("qrencodes_cli_list_{stamp}.txt"));
    std::fs::write(&list, "aaa\nbbb\n").unwrap();

    let out = bin().args(["--batch"]).arg(&list).args(["-f", "svg", "-o"]).arg(&dir).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(dir.join("qr-0001.svg").exists(), "missing qr-0001.svg");
    assert!(dir.join("qr-0002.svg").exists(), "missing qr-0002.svg");
    std::fs::remove_file(list).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn csv_batch_writes_selected_column_in_parallel() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("qrencodes_cli_csv_batch_{stamp}"));
    let list = std::env::temp_dir().join(format!("qrencodes_cli_csv_list_{stamp}.csv"));
    std::fs::write(&list, "1,alpha\n2,\"beta, payload\"\n").unwrap();

    let out = bin()
        .args(["--batch"])
        .arg(&list)
        .args(["--batch-format", "csv", "--batch-column", "2", "--parallel", "-f", "svg", "-o"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(dir.join("qr-0001.svg").exists(), "missing qr-0001.svg");
    assert!(dir.join("qr-0002.svg").exists(), "missing qr-0002.svg");
    std::fs::remove_file(list).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn csv_multiline_records_match_rendered_payloads_in_directory_and_zip_modes() {
    let dir = temporary_directory("csv_multiline");
    let input = dir.join("records.csv");
    std::fs::write(&input, "\n1,\"alpha\nbeta\"\n2,\"say \"\"hello\"\"\r\nnext\"\r\n3,\"\"\r\n").unwrap();
    let expected = ["alpha\nbeta", "say \"hello\"\r\nnext"].map(|text| {
        qrcode_rs::QrCode::new(text)
            .unwrap()
            .render::<qrcode_rs::render::svg::Color>()
            .dark_color(qrcode_rs::render::svg::Color("#000000"))
            .light_color(qrcode_rs::render::svg::Color("#ffffff"))
            .build()
            .into_bytes()
    });
    for pack in ["directory", "zip"] {
        for parallel in [false, true] {
            let output = dir.join(format!("{pack}-{parallel}"));
            let mut command = bin();
            command
                .args(["--batch"])
                .arg(&input)
                .args(["--batch-format", "csv", "--batch-column", "2", "--batch-pack", pack, "-f", "svg", "-o"])
                .arg(&output);
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
            let actual = if pack == "zip" {
                stored_zip_entries(&std::fs::read(&output).unwrap())
            } else {
                assert_eq!(std::fs::read_dir(&output).unwrap().count(), 2);
                (1..=2)
                    .map(|index| {
                        let name = format!("qr-{index:04}.svg");
                        let bytes = std::fs::read(output.join(&name)).unwrap();
                        (name, bytes)
                    })
                    .collect()
            };
            assert_eq!(actual.len(), expected.len());
            for (index, ((name, actual), expected)) in actual.iter().zip(&expected).enumerate() {
                assert_eq!(name, &format!("qr-{:04}.svg", index + 1));
                assert_eq!(actual, expected);
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn csv_invalid_quotes_and_unclosed_multiline_records_preserve_zip_output() {
    let dir = temporary_directory("csv_errors");
    let input = dir.join("records.csv");
    let output = dir.join("output.zip");
    for record in ["2,bad\"quote\"\n", "2,\"closed\"extra\n", "2,\"unclosed\ncontinued\n"] {
        std::fs::write(&input, format!("1,valid\n{record}")).unwrap();
        std::fs::write(&output, b"existing output").unwrap();
        for parallel in [false, true] {
            let mut command = bin();
            command
                .args(["--batch"])
                .arg(&input)
                .args(["--batch-format", "csv", "--batch-column", "2", "--batch-pack", "zip", "-f", "svg", "-o"])
                .arg(&output);
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            assert!(!result.status.success());
            assert!(String::from_utf8_lossy(&result.stderr).contains("batch line 2:"));
            assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn jsonl_batch_writes_named_key() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("qrencodes_cli_jsonl_batch_{stamp}"));
    let list = std::env::temp_dir().join(format!("qrencodes_cli_jsonl_list_{stamp}.jsonl"));
    std::fs::write(&list, "{\"payload\":\"alpha\"}\n{\"payload\":\"beta\"}\n").unwrap();

    let out = bin()
        .args(["--batch"])
        .arg(&list)
        .args(["--batch-format", "jsonl", "--batch-key", "payload", "-f", "svg", "-o"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(dir.join("qr-0001.svg").exists(), "missing qr-0001.svg");
    assert!(dir.join("qr-0002.svg").exists(), "missing qr-0002.svg");
    std::fs::remove_file(list).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_batch_writes_array_payloads() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("qrencodes_cli_json_batch_{stamp}"));
    let list = std::env::temp_dir().join(format!("qrencodes_cli_json_list_{stamp}.json"));
    std::fs::write(&list, r#"[{"payload":"alpha"},"beta",{"payload":""}]"#).unwrap();

    let out = bin()
        .args(["--batch"])
        .arg(&list)
        .args(["--batch-format", "json", "--batch-key", "payload", "-f", "svg", "-o"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(dir.join("qr-0001.svg").exists(), "missing qr-0001.svg");
    assert!(dir.join("qr-0002.svg").exists(), "missing qr-0002.svg");

    std::fs::remove_file(list).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn zip_batch_writes_archive_entries() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let archive = std::env::temp_dir().join(format!("qrencodes_cli_zip_batch_{stamp}.zip"));
    let list = std::env::temp_dir().join(format!("qrencodes_cli_zip_list_{stamp}.txt"));
    std::fs::write(&list, "alpha\nbeta\n").unwrap();

    let out = bin()
        .args(["--batch"])
        .arg(&list)
        .args(["--batch-pack", "zip", "-f", "svg", "-o"])
        .arg(&archive)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let bytes = std::fs::read(&archive).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"));
    assert!(bytes.windows(b"qr-0001.svg".len()).any(|window| window == b"qr-0001.svg"));
    assert!(bytes.windows(b"qr-0002.svg".len()).any(|window| window == b"qr-0002.svg"));

    std::fs::remove_file(list).unwrap();
    std::fs::remove_file(archive).unwrap();
}

#[test]
fn zip_batch_can_replace_its_input_after_reading_all_records() {
    let dir = temporary_directory("zip_same_path");
    let path = dir.join("records.txt");
    std::fs::write(&path, "alpha\nbeta\n").unwrap();

    let out = bin()
        .args(["--batch"])
        .arg(&path)
        .args(["--batch-pack", "zip", "-f", "svg", "-o"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let entries = stored_zip_entries(&std::fs::read(&path).unwrap());
    assert_eq!(entries.len(), 2);
    for ((name, payload), (expected_name, text)) in
        entries.iter().zip([("qr-0001.svg", "alpha"), ("qr-0002.svg", "beta")])
    {
        let expected = qrcode_rs::QrCode::new(text)
            .unwrap()
            .render::<qrcode_rs::render::svg::Color>()
            .dark_color(qrcode_rs::render::svg::Color("#000000"))
            .light_color(qrcode_rs::render::svg::Color("#ffffff"))
            .build();
        assert_eq!(name, expected_name);
        assert_eq!(payload, expected.as_bytes());
    }
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "temporary ZIP file was not removed");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn zip_batch_preserves_existing_output_on_input_and_render_errors() {
    let dir = temporary_directory("zip_failure");
    let input = dir.join("records.txt");
    let output = dir.join("output.zip");
    let invalid_payload = format!("alpha\n{}\n", "x".repeat(4_000));
    for (format, content, parallel) in [
        ("lines", invalid_payload.as_str(), false),
        ("lines", invalid_payload.as_str(), true),
        ("jsonl", "{\"text\":\"alpha\"}\n{\"text\":42}\n", false),
        ("json", "[\"alpha\", 42]", false),
        ("lines", "\n \n", false),
    ] {
        std::fs::write(&input, content).unwrap();
        std::fs::write(&output, b"existing output").unwrap();
        let mut command = bin();
        command
            .args(["--batch"])
            .arg(&input)
            .args(["--batch-format", format, "--batch-pack", "zip", "-f", "svg", "-o"])
            .arg(&output);
        if parallel {
            command.arg("--parallel");
        }
        let out = command.output().unwrap();
        assert!(!out.status.success(), "expected failure for {format}, parallel={parallel}");
        assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "temporary ZIP file was not removed");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failed_zip_batch_does_not_create_an_output_archive() {
    let dir = temporary_directory("zip_no_output");
    let input = dir.join("records.json");
    let output = dir.join("output.zip");
    std::fs::write(&input, "{invalid json").unwrap();
    let out = bin()
        .args(["--batch"])
        .arg(&input)
        .args(["--batch-format", "json", "--batch-pack", "zip", "-f", "svg", "-o"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!output.exists());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sequential_json_zip_contains_complete_ordered_payloads() {
    let dir = temporary_directory("json_zip");
    let input = dir.join("records.json");
    let output = dir.join("output.zip");
    std::fs::write(&input, r#"["alpha","beta"]"#).unwrap();
    let out = bin()
        .args(["--batch"])
        .arg(&input)
        .args(["--batch-format", "json", "--batch-pack", "zip", "-f", "svg", "-o"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let entries = stored_zip_entries(&std::fs::read(&output).unwrap());
    assert_eq!(entries.len(), 2);
    for ((name, payload), (expected_name, text)) in
        entries.iter().zip([("qr-0001.svg", "alpha"), ("qr-0002.svg", "beta")])
    {
        let expected = qrcode_rs::QrCode::new(text)
            .unwrap()
            .render::<qrcode_rs::render::svg::Color>()
            .dark_color(qrcode_rs::render::svg::Color("#000000"))
            .light_color(qrcode_rs::render::svg::Color("#ffffff"))
            .build();
        assert_eq!(name, expected_name);
        assert_eq!(payload, expected.as_bytes());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn parallel_zip_chunks_keep_global_order_and_complete_payloads() {
    let dir = temporary_directory("zip_chunks");
    let input = dir.join("records.txt");
    let output = dir.join("output.zip");
    let payloads = (0..131).map(|index| format!("payload-{index:04}")).collect::<Vec<_>>();
    for format in ["lines", "json", "jsonl", "csv"] {
        let content = match format {
            "json" => serde_json::to_string(&payloads).unwrap(),
            "jsonl" => payloads
                .iter()
                .map(|text| format!("{{\"text\":{}}}", serde_json::to_string(text).unwrap()))
                .collect::<Vec<_>>()
                .join("\n"),
            "csv" => payloads.iter().map(|text| format!("\"{text}\"")).collect::<Vec<_>>().join("\n"),
            _ => payloads.join("\n"),
        };
        std::fs::write(&input, content).unwrap();
        let result = bin()
            .args(["--batch"])
            .arg(&input)
            .args(["--batch-format", format, "--batch-pack", "zip", "--parallel", "-f", "svg", "-o"])
            .arg(&output)
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let entries = stored_zip_entries(&std::fs::read(&output).unwrap());
        assert_eq!(entries.len(), payloads.len());
        for (index, ((name, actual), text)) in entries.iter().zip(&payloads).enumerate() {
            let expected = qrcode_rs::QrCode::new(text)
                .unwrap()
                .render::<qrcode_rs::render::svg::Color>()
                .dark_color(qrcode_rs::render::svg::Color("#000000"))
                .light_color(qrcode_rs::render::svg::Color("#ffffff"))
                .build();
            assert_eq!(name, &format!("qr-{:04}.svg", index + 1));
            assert_eq!(actual, expected.as_bytes());
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn parallel_zip_error_after_completed_chunks_preserves_existing_output() {
    let dir = temporary_directory("zip_chunk_error");
    let input = dir.join("records.txt");
    let output = dir.join("output.zip");
    let mut payloads = (0..130).map(|index| format!("payload-{index:04}")).collect::<Vec<_>>();
    payloads.push("x".repeat(4_000));
    std::fs::write(&input, payloads.join("\n")).unwrap();
    std::fs::write(&output, b"existing output").unwrap();
    let result = bin()
        .args(["--batch"])
        .arg(&input)
        .args(["--batch-pack", "zip", "--parallel", "-f", "svg", "-o"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("data too long"));
    assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_stream_errors_and_trailing_garbage_never_publish_zip_output() {
    let dir = temporary_directory("json_stream_errors");
    let input = dir.join("records.json");
    let output = dir.join("output.zip");
    let prefix = (0..70).map(|index| format!("payload-{index}")).collect::<Vec<_>>();
    let complete = serde_json::to_string(&prefix).unwrap();
    let truncated = &complete[..complete.len() - 1];
    for content in [
        format!("{complete} garbage"),
        format!("{complete} []"),
        truncated.to_owned(),
        format!("{truncated},42]"),
        format!("{truncated} \"missing comma\"]"),
    ] {
        std::fs::write(&input, content).unwrap();
        std::fs::write(&output, b"existing output").unwrap();
        for parallel in [false, true] {
            let mut command = bin();
            command
                .args(["--batch"])
                .arg(&input)
                .args(["--batch-format", "json", "--batch-pack", "zip", "-f", "svg", "-o"])
                .arg(&output);
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            assert_eq!(result.status.code(), Some(1), "{}", String::from_utf8_lossy(&result.stderr));
            assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pending_render_errors_take_priority_over_later_record_parse_errors() {
    let dir = temporary_directory("stream_error_order");
    let input = dir.join("records.txt");
    let output = dir.join("output.zip");
    let oversized = "x".repeat(4_000);
    for (format, content) in [
        ("json", format!("[\"{oversized}\",42]")),
        ("json", format!("[\"{oversized}\"] trailing")),
        ("jsonl", format!("\"{oversized}\"\n{{\"text\":42}}\n")),
        ("csv", format!("{oversized}\n\"broken\"quote\n")),
    ] {
        std::fs::write(&input, content).unwrap();
        std::fs::write(&output, b"existing output").unwrap();
        for parallel in [false, true] {
            let mut command = bin();
            command
                .args(["--batch"])
                .arg(&input)
                .args(["--batch-format", format, "--batch-pack", "zip", "-f", "svg", "-o"])
                .arg(&output);
            if parallel {
                command.arg("--parallel");
            }
            let result = command.output().unwrap();
            assert_eq!(result.status.code(), Some(1));
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("data too long"),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert_eq!(std::fs::read(&output).unwrap(), b"existing output");
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_zip_accepts_single_records_from_stdin() {
    let dir = temporary_directory("json_zip_stdin");
    let output = dir.join("output.zip");
    for content in [r#""alpha""#, r#"{"text":"alpha","ignored":{"nested":true}}"#] {
        let mut child = bin()
            .args(["--batch", "-", "--batch-format", "json", "--batch-pack", "zip", "--parallel", "-f", "svg", "-o"])
            .arg(&output)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(content.as_bytes()).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let entries = stored_zip_entries(&std::fs::read(&output).unwrap());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "qr-0001.svg");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn grid_batch_writes_contact_sheet_png() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let image = std::env::temp_dir().join(format!("qrencodes_cli_grid_batch_{stamp}.png"));
    let list = std::env::temp_dir().join(format!("qrencodes_cli_grid_list_{stamp}.txt"));
    std::fs::write(&list, "alpha\nbeta\ngamma\n").unwrap();

    let out = bin()
        .args(["--batch"])
        .arg(&list)
        .args(["--batch-pack", "grid", "--grid-columns", "2", "-f", "png", "-o"])
        .arg(&image)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let bytes = std::fs::read(&image).unwrap();
    assert_eq!(&bytes[..8], &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

    std::fs::remove_file(list).unwrap();
    std::fs::remove_file(image).unwrap();
}

#[test]
fn symbol_grid_matches_tile_pixels_for_streamed_json_and_csv() {
    use qrcode_rs::batch::{BatchEntry, BatchGridOptions, BatchOutput};
    use qrcode_rs::render::image::{Rgba, image};

    let dir = temporary_directory("symbol_grid_pixels");
    let input = dir.join("records.txt");
    let output = dir.join("output.png");
    let payloads = ["alpha".to_owned(), "x".repeat(180), "gamma\ndelta".to_owned()];
    for format in ["json", "csv"] {
        let content = if format == "json" {
            serde_json::to_string(&payloads).unwrap()
        } else {
            payloads.iter().map(|text| format!("\"{}\"", text.replace('"', "\"\""))).collect::<Vec<_>>().join("\n")
        };
        std::fs::write(&input, content).unwrap();
        for (no_quiet, invert, columns) in [(false, false, 0), (true, false, 2), (false, true, 2), (true, true, 0)] {
            let (dark, light) = if invert {
                ([171, 205, 239, 255], [18, 52, 86, 255])
            } else {
                ([18, 52, 86, 255], [171, 205, 239, 255])
            };
            let tiles = BatchOutput::from_entries(payloads.iter().map(|text| {
                let image = qrcode_rs::QrCode::new(text)
                    .unwrap()
                    .render::<Rgba<u8>>()
                    .module_dimensions(2, 2)
                    .quiet_zone(!no_quiet)
                    .dark_color(Rgba(dark))
                    .light_color(Rgba(light))
                    .build();
                BatchEntry::new("", image)
            }));
            let expected = image::load_from_memory(
                &tiles.to_png_grid(BatchGridOptions::default().columns(columns).background(light)).unwrap(),
            )
            .unwrap()
            .to_rgba8();
            for parallel in [false, true] {
                let mut command = bin();
                command
                    .args(["--batch"])
                    .arg(&input)
                    .args([
                        "--batch-format",
                        format,
                        "--batch-pack",
                        "grid",
                        "-f",
                        "png",
                        "--size",
                        "2",
                        "--dark",
                        "#123456",
                        "--light",
                        "#abcdef",
                        "--grid-columns",
                    ])
                    .arg(columns.to_string())
                    .arg("-o")
                    .arg(&output);
                if no_quiet {
                    command.arg("--no-quiet-zone");
                }
                if invert {
                    command.arg("--invert");
                }
                if parallel {
                    command.arg("--parallel");
                }
                let result = command.output().unwrap();
                assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
                let actual = image::open(&output).unwrap().to_rgba8();
                assert_eq!(actual.dimensions(), expected.dimensions());
                assert!(
                    actual.as_raw() == expected.as_raw(),
                    "pixel mismatch for {format}, {parallel}, {no_quiet}, {invert}, {columns}"
                );
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn symbol_grid_rejects_aggregate_canvas_budget_before_allocating_tiles() {
    let dir = temporary_directory("symbol_grid_budget");
    let input = dir.join("records.txt");
    let output = dir.join("output.png");
    std::fs::write(&input, "alpha\n".repeat(70)).unwrap();
    std::fs::write(&output, b"existing image").unwrap();
    for parallel in [false, true] {
        let mut command = bin();
        command
            .args(["--batch"])
            .arg(&input)
            .args(["--batch-pack", "grid", "-f", "png", "--size", "40", "-o"])
            .arg(&output);
        if parallel {
            command.arg("--parallel");
        }
        let result = command.output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&result.stderr).contains("resource limits"));
        assert_eq!(std::fs::read(&output).unwrap(), b"existing image");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn grid_batch_rejects_excessive_sheet_size_and_preserves_output() {
    let dir = temporary_directory("grid_budget");
    let input = dir.join("records.txt");
    let output = dir.join("output.png");
    std::fs::write(&input, "alpha\n").unwrap();
    std::fs::write(&output, b"existing image").unwrap();
    let out = bin()
        .args(["--batch"])
        .arg(&input)
        .args(["--batch-pack", "grid", "--grid-columns", "1000000", "-f", "png", "--size", "1", "-o"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("PNG grid dimensions"));
    assert_eq!(std::fs::read(&output).unwrap(), b"existing image");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn png_backend_budget_returns_a_cli_error_and_preserves_existing_output() {
    let dir = temporary_directory("png_backend_budget");
    let input = dir.join("records.txt");
    let output = dir.join("output.png");
    std::fs::write(&input, "alpha\n").unwrap();
    std::fs::write(&output, b"existing image").unwrap();
    for pack in [None, Some("grid")] {
        let mut command = bin();
        command.args(["-f", "png", "--size", "300", "-o"]).arg(&output);
        if let Some(pack) = pack {
            command.args(["--batch"]).arg(&input).args(["--batch-pack", pack]);
        } else {
            command.arg("alpha");
        }
        let result = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("resource limits"), "{stderr}");
        assert!(!stderr.contains("panicked"), "{stderr}");
        assert_eq!(std::fs::read(&output).unwrap(), b"existing image");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn later_png_backend_budget_error_preserves_zip_output() {
    let dir = temporary_directory("zip_png_backend_budget");
    let input = dir.join("records.txt");
    let output = dir.join("output.zip");
    // The prefix renders to about 7 MiB; the later version-40 image exceeds the
    // backend budget and must be rejected before allocating its pixel buffer.
    std::fs::write(&input, format!("alpha\n{}\n", "x".repeat(2_900))).unwrap();
    std::fs::write(&output, b"existing archive").unwrap();
    for parallel in [false, true] {
        let mut command = bin();
        command
            .args(["--batch"])
            .arg(&input)
            .args(["--batch-pack", "zip", "-f", "png", "--size", "45", "-e", "L", "-o"])
            .arg(&output);
        if parallel {
            command.arg("--parallel");
        }
        let result = command.output().unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(1), "{stderr}");
        assert!(stderr.contains("resource limits"), "{stderr}");
        assert!(!stderr.contains("panicked"), "{stderr}");
        assert_eq!(std::fs::read(&output).unwrap(), b"existing archive");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn validate_decodes_generated_png() {
    let stamp = time::SystemTime::now().duration_since(time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let path = std::env::temp_dir().join(format!("qrencodes_cli_validate_{stamp}.png"));
    let generate = bin().args(["-f", "png", "-o"]).arg(&path).arg("decode me").output().unwrap();
    assert!(generate.status.success(), "{}", String::from_utf8_lossy(&generate.stderr));

    let validate = bin().args(["validate", "--expect", "decode me"]).arg(&path).output().unwrap();
    assert!(validate.status.success(), "{}", String::from_utf8_lossy(&validate.stderr));
    assert!(String::from_utf8_lossy(&validate.stdout).contains("valid: decoded"));
    std::fs::remove_file(path).unwrap();
}
