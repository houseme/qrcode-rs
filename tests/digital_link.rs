//! Offline GS1 Digital Link generation through the shared CLI.

#![cfg(feature = "cli-bin")]

use std::fs;
use std::path::Path;
use std::process::Command;

use qrcode_rs::parse::gs1::DigitalLink;

fn cli() -> Command {
    let path = std::env::var_os("QRCODE_TEST_CLI_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_qrencodes").into());
    Command::new(path)
}

fn decode_raw(image: &Path) -> Vec<u8> {
    let output = cli().arg("decode").arg(image).args(["--format", "raw"]).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

#[test]
fn all_optional_fields_round_trip_through_verified_png() {
    let dir = std::env::temp_dir().join(format!("digital-link-roundtrip-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let input = dir.join("link.txt");
    let image = dir.join("label.png");
    for mask in 0..8 {
        let lot = (mask & 1 != 0).then_some("ABC/1");
        let serial = (mask & 2 != 0).then_some("0123456789abcdefghij");
        let expiry = (mask & 4 != 0).then_some("271231");
        let link = DigitalLink::new("example.com", "09520123456788", lot, serial, expiry).unwrap();
        let uri = link.to_string();
        assert_eq!(uri.contains("/10/ABC%2F1"), lot.is_some());

        let mut command = cli();
        command.args(["--gs1-digital-link", "-f", "png", "--verify", "-o"]).arg(&image);
        if mask == 7 {
            fs::write(&input, &uri).unwrap();
            command.arg("--input").arg(&input);
        } else {
            command.arg(&uri);
        }
        let result = command.output().unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let bytes = decode_raw(&image);
        assert_eq!(bytes, uri.as_bytes());
        let parsed = DigitalLink::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
        assert_eq!(parsed, link);
        assert_eq!((parsed.domain(), parsed.gtin()), ("example.com", "09520123456788"));
        assert_eq!((parsed.lot(), parsed.serial(), parsed.expiry()), (lot, serial, expiry));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_fields_are_rejected_only_on_request_without_disclosing_or_replacing_data() {
    let dir = std::env::temp_dir().join(format!("digital-link-errors-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let image = dir.join("label.png");
    let invalid_gtin = "https://example.com/01/09520123456789/10/private";
    let plain = cli().args([invalid_gtin, "-f", "png", "-o"]).arg(&image).output().unwrap();
    assert!(plain.status.success());
    assert_eq!(decode_raw(&image), invalid_gtin.as_bytes());
    fs::write(&image, b"previous label").unwrap();

    for uri in [
        invalid_gtin,
        "https://example.com/10/private",
        "https://example.com/01/0952012345678/10/private",
        "https://example.com/01/09520123456788/10/private?17=271301",
        "https://example.com/01/09520123456788/10//21/private",
        "https://example.com/01/09520123456788/10/private12345678901234",
        "https://example.com/01/09520123456788/21/private/21/ABC",
        "https://example.com/01/09520123456788/21/private/10/ABC",
        "https://example.com/01/09520123456788/10/private%2",
    ] {
        let result = cli().args(["--gs1-digital-link", uri, "-f", "png", "-o"]).arg(&image).output().unwrap();
        assert!(!result.status.success(), "{uri}");
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(!error.is_empty() && !error.contains("private") && !error.contains("0952012345678"));
        assert_eq!(fs::read(&image).unwrap(), b"previous label");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn digital_link_requires_normal_qr_generation() {
    for args in [
        &["--micro"][..],
        &["--qr-version", "M4"],
        &["--micro", "--batch", "missing", "-o", "out"],
        &["validate", "missing"],
        &["decode", "missing"],
    ] {
        let result = cli().arg("--gs1-digital-link").args(args).output().unwrap();
        assert!(!result.status.success(), "{args:?}");
        assert!(result.stdout.is_empty());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains("--gs1-digital-link") && !error.contains("missing"), "{args:?} {error}");
    }
}
