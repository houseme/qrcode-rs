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
fn raw_stdin_and_file_round_trip_without_text_conversion() {
    let dir = std::env::temp_dir().join(format!("qrink-roundtrip-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let data = b"\x00\xff\x80hello\r\n";
    std::fs::write(dir.join("data.bin"), data).unwrap();
    for (input, image) in [("data.bin", "file.png"), ("-", "pipe.png")] {
        let mut child = cli()
            .current_dir(&dir)
            .args(["--input", input, "-f", "png", "-o", image])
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
