use qrcode_parse::ParseError;
use qrcode_parse::gs1::{DigitalLink, Gs1Result};

const DOMAIN: &str = "example.com";
const GTIN: &str = "09520123456788";

#[test]
fn retail_examples_preserve_identifiers_and_reject_unimplemented_variants() {
    // GS1 2D Barcodes in Retail test suite 1.1, cases 18–21.
    // https://ref.gs1.org/test-suites/2d-barcodes-in-retail/
    let gtin = "09521101530018";
    for (suffix, lot, serial) in [
        ("", None, None),
        ("/10/ABC123", Some("ABC123"), None),
        ("/10/ABC123/21/123456", Some("ABC123"), Some("123456")),
    ] {
        let uri = format!("https://example.com/01/{gtin}{suffix}?17=271231");
        let expected = DigitalLink::new(DOMAIN, gtin, lot, serial, Some("271231")).unwrap();
        assert_eq!(expected.to_string(), uri);
        assert_eq!(DigitalLink::parse(&uri).unwrap(), expected);
    }
    let variant = format!("https://example.com/01/{gtin}/22/ABC?17=271231");
    assert_eq!(DigitalLink::parse(&variant), Err(ParseError::UnsupportedDigitalLink));
}

#[test]
fn invalid_hosts_and_path_normalization_cannot_change_the_link() {
    for host in ["", ".example.com", "example..com", "-example.org", "x-.org", "a@b.org", "a/b", "a?b", "例子"] {
        assert!(DigitalLink::new(host, GTIN, None, None, None).is_err(), "{host}");
        assert!(DigitalLink::parse(&format!("https://{host}/01/{GTIN}")).is_err(), "{host}");
    }
    for lot in [".", "..", "%2e", ".%2E"] {
        assert!(DigitalLink::parse(&format!("https://{DOMAIN}/01/{GTIN}/10/{lot}")).is_err());
    }
}

#[test]
fn qualifiers_are_split_before_decoding_and_unescaped_exactly_once() {
    let link = DigitalLink::new(DOMAIN, GTIN, Some("Lot/A"), Some("%2F"), Some("271231")).unwrap();
    let uri = "https://example.com/01/09520123456788/10/Lot%2FA/21/%252F?17=271231";
    assert_eq!(link.to_string(), uri);
    let parsed = DigitalLink::parse(uri).unwrap();
    assert_eq!(parsed.domain(), DOMAIN);
    assert_eq!(parsed.gtin(), GTIN);
    assert_eq!(parsed.lot(), Some("Lot/A"));
    assert_eq!(parsed.serial(), Some("%2F"));
    assert_eq!(parsed.expiry(), Some("271231"));
    assert_eq!(parsed, link);
}

#[test]
fn qualifiers_use_the_decoded_gs1_x_length_and_character_set() {
    let symbols = r#"!"%&'()*+,-./:;<=>?_"#;
    let escaped = DigitalLink::new(DOMAIN, GTIN, None, Some(symbols), None).unwrap().to_string();
    assert_eq!(DigitalLink::parse(&escaped).unwrap().serial(), Some(symbols));
    let max = "0123456789012345678/";
    let link = DigitalLink::new(DOMAIN, GTIN, Some(max), Some(max), None).unwrap();
    assert_eq!(DigitalLink::parse(&link.to_string()).unwrap(), link);
    for value in ["", "012345678901234567890", "a b", "a#b", "批次", "abc\u{1d}"] {
        assert!(DigitalLink::new(DOMAIN, GTIN, Some(value), None, None).is_err());
        assert!(DigitalLink::new(DOMAIN, GTIN, None, Some(value), None).is_err());
    }
}

#[test]
fn inline_qualifiers_handle_full_length_escapes_and_short_lived_inputs() {
    let link = {
        let lot = "/".repeat(20);
        let serial = "%".repeat(20);
        DigitalLink::new(DOMAIN, GTIN, Some(&lot), Some(&serial), None).unwrap()
    };
    let uri = format!("https://{DOMAIN}/01/{GTIN}/10/{}/21/{}", "%2F".repeat(20), "%25".repeat(20));
    assert_eq!(link.to_string(), uri);
    assert_eq!(DigitalLink::parse(&uri).unwrap(), link);
    for tail in ["A", "%41"] {
        assert!(DigitalLink::parse(&format!("{uri}{tail}")).is_err());
    }
}

#[test]
fn maximum_length_uri_escapes_both_qualifiers_without_truncation() {
    let label = "x".repeat(63);
    let host = format!("{label}.{label}.{label}.{}", "x".repeat(61));
    assert_eq!(host.len(), 253);
    let link = DigitalLink::new(&host, GTIN, Some(&"/".repeat(20)), Some(&"%".repeat(20)), Some("280229")).unwrap();
    let uri = link.to_string();
    assert_eq!(uri.len(), 417);
    assert_eq!(DigitalLink::parse(&format!("{uri}0")), Err(ParseError::UnsupportedDigitalLink));
    assert_eq!(DigitalLink::parse(&uri).unwrap(), link);
    assert!(DigitalLink::new(&format!("{host}x"), GTIN, None, None, None).is_err());
}

#[test]
fn percent_decoding_accepts_exactly_the_gs1_x_bytes() {
    let mut accepted = 0;
    for byte in 0..=u8::MAX {
        // Prefix the value so a single dot is not a standalone path segment.
        let uri = format!("https://{DOMAIN}/01/{GTIN}/10/A%{byte:02x}");
        let parsed = DigitalLink::parse(&uri);
        if byte.is_ascii_alphanumeric() || br#"!"%&'()*+,-./:;<=>?_"#.contains(&byte) {
            let link = parsed.unwrap();
            assert_eq!(link.lot().unwrap().as_bytes(), &[b'A', byte]);
            assert_eq!(DigitalLink::parse(&link.to_string()).unwrap(), link);
            accepted += 1;
        } else {
            assert!(parsed.is_err(), "{byte:02x}");
        }
    }
    assert_eq!(accepted, 82);
}

#[test]
fn invalid_gtins_are_rejected_without_tightening_element_string_parsing() {
    for gtin in ["", "short", "9520123456788", "095201234567880", "0952012345678A", "09520123456789"] {
        assert!(DigitalLink::new(DOMAIN, gtin, None, None, None).is_err());
        assert!(DigitalLink::parse(&format!("https://{DOMAIN}/01/{gtin}")).is_err());
    }
    assert_eq!(Gs1Result::parse(b"01short").unwrap().elements()[0].value(), b"short");
}

#[test]
fn expiry_accepts_unspecified_day_and_checks_calendar_boundaries() {
    for date in ["270200", "280229", "270430", "271231"] {
        let link = DigitalLink::new(DOMAIN, GTIN, None, None, Some(date)).unwrap();
        assert_eq!(DigitalLink::parse(&link.to_string()).unwrap(), link);
    }
    for date in ["", "27123", "2712310", "27AA00", "270000", "271300", "270229", "280230", "270431"] {
        assert!(DigitalLink::new(DOMAIN, GTIN, None, None, Some(date)).is_err());
        assert!(DigitalLink::parse(&format!("https://{DOMAIN}/01/{GTIN}?17={date}")).is_err());
    }
}

#[test]
fn malformed_or_repeated_fields_never_echo_the_payload() {
    for tail in [
        "/10/",
        "/10/%",
        "/10/%2",
        "/10/%ZZ",
        "/10/%00",
        "/10/%FF",
        "/10/%E4%B8%AD",
        "/10/01234567890123456789%2F",
        "/10/A/10/B",
        "/21/A/21/B",
        "/21/A/10/B",
        "?17=271231&17=271231",
    ] {
        assert!(DigitalLink::parse(&format!("https://{DOMAIN}/01/{GTIN}{tail}")).is_err(), "{tail}");
    }
    for uri in [
        "https://example.com/10/private-lot",
        "https://example.com/01/09520123456788/21/private-lot%",
        "https://example.com/01/09520123456788/10/private-lot?17=271332",
    ] {
        let error = DigitalLink::parse(uri).unwrap_err();
        for message in [error.to_string(), format!("{error:?}")] {
            assert!(!message.contains("private-lot") && !message.contains(GTIN) && !message.contains("271332"));
        }
    }
}

#[test]
fn misplaced_fields_and_duplicate_qualifiers_identify_the_ai() {
    for (suffix, field, reason) in [
        ("?01=private", "01", "expected a path segment"),
        ("?10=private", "10", "expected a path segment"),
        ("?17=271231&21=private", "21", "expected a path segment"),
        ("?17", "17", "expected a value"),
        ("/10/private/21/B/10/C", "10", "duplicate qualifier"),
    ] {
        let uri = format!("https://{DOMAIN}/01/{GTIN}{suffix}");
        assert_eq!(DigitalLink::parse(&uri), Err(ParseError::InvalidField { field, reason }));
    }
}

#[test]
fn unsupported_keys_and_extensions_are_never_silently_discarded() {
    for uri in [
        "https://example.com/414/9506000134352",
        "https://example.com/products/01/09520123456788",
        "https://example.com/01/09520123456788/22/A",
        "https://example.com/01/09520123456788?17=271231&source=label",
        "https://example.com/01/09520123456788?3103=000195",
    ] {
        assert_eq!(DigitalLink::parse(uri), Err(ParseError::UnsupportedDigitalLink), "{uri}");
    }
}
