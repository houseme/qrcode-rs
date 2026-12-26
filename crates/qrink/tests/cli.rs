use std::io::Write;
use std::process::{Command, Stdio};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_qrink"))
}

#[test]
fn version_uses_the_installed_name() {
    let output = cli().arg("--version").output().unwrap();
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), concat!("qrink ", env!("CARGO_PKG_VERSION")));
}

#[test]
fn check_only_reports_the_second_csv_column_and_recovers_from_a_missing_field() {
    let mut child = cli()
        .args([
            "--batch",
            "-",
            "--batch-format",
            "csv",
            "--batch-column",
            "2",
            "--batch-check",
            "--parallel",
            "-f",
            "png",
            "--verify",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"1,private\n2\n3,other\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(!report.contains("private") && !report.contains("other"));
    let rows = report.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].contains("\"ok\":true") && rows[2].contains("\"ok\":true"));
    assert!(rows[1].contains("\"ok\":false") && rows[1].contains("no column 2"));
}

#[test]
fn verify_rejects_excess_pixels_before_rendering() {
    // A 29 × 300 pixel side exceeds both budgets. The scanner limit should
    // be reported before the renderer attempts to allocate an RGBA buffer.
    let result = cli().args(["-f", "png", "--verify", "--size", "300", "alpha"]).output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("verification") && stderr.contains("pixel"), "{stderr}");
}

#[test]
fn raw_stdin_and_file_round_trip_without_text_conversion() {
    let dir = std::env::temp_dir().join(format!("qrink-roundtrip-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let data = b"\x00\xff\x80hello\r\n";
    std::fs::write(dir.join("data.bin"), data).unwrap();
    for (input, image, options) in [
        ("data.bin", "file.png", &[][..]),
        ("-", "pipe.png", &[][..]),
        ("data.bin", "verified-file.png", &["--verify"][..]),
        ("-", "verified-pipe.png", &["--verify"][..]),
    ] {
        let mut child = cli()
            .current_dir(&dir)
            .args(["--input", input, "-f", "png", "-o", image])
            .args(options)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        if input == "-" {
            child.stdin.take().unwrap().write_all(data).unwrap();
        }
        assert!(child.wait().unwrap().success());
        let decoded = cli().current_dir(&dir).args(["decode", image, "--format", "raw"]).output().unwrap();
        assert!(decoded.status.success(), "{:?}", decoded.stderr);
        assert_eq!(decoded.stdout, data);
    }
    let baseline = std::fs::read(dir.join("file.png")).unwrap();
    for image in ["pipe.png", "verified-file.png", "verified-pipe.png"] {
        assert!(std::fs::read(dir.join(image)).unwrap() == baseline, "changed PNG for {image}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn text_stdin_accepts_capacity_with_crlf_and_rejects_truncation() {
    for len in [7089, 7090] {
        let mut child = cli()
            .args(["-e", "L", "-f", "json"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = vec![b'1'; len];
        input.extend_from_slice(b"\r\n");
        child.stdin.take().unwrap().write_all(&input).unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.success(), len == 7089);
        assert_eq!(result.stdout.is_empty(), len != 7089);
    }
}

#[test]
fn binary_stdin_checks_the_v40_l_byte_limit() {
    for len in [2953, 2954] {
        let mut child = cli()
            .args(["-i", "-", "-e", "L", "-f", "json"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&vec![b'1'; len]).unwrap();
        let result = child.wait_with_output().unwrap();
        if len == 2953 {
            assert!(result.status.success());
            let output = String::from_utf8(result.stdout).unwrap();
            assert!(output.contains("\"Byte\"") && output.contains("\"number\":40"));
            continue;
        }
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains("too long"));
    }
}
