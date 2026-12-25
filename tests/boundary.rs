use qrcode_rs::bits::{self, Bits};
use qrcode_rs::optimize::Segment;
use qrcode_rs::{EcLevel, Mode, QrCode, QrError, Version};

#[test]
fn test_max_version_qr_v40() {
    let data: Vec<u8> = (0..2953).map(|i| (i % 256) as u8).collect();
    let code = QrCode::with_error_correction_level(&data, EcLevel::L).unwrap();
    assert_eq!(code.version(), Version::Normal(40));
    assert_eq!(code.width(), 177);
}

#[test]
fn test_max_version_qr_v40_high_ec() {
    let data: Vec<u8> = (0..1273).map(|i| (i % 256) as u8).collect();
    let code = QrCode::with_error_correction_level(&data, EcLevel::H).unwrap();
    assert_eq!(code.version(), Version::Normal(40));
}

#[test]
fn test_max_micro_qr_m4() {
    let code = QrCode::with_version(b"Hello, world!!!", Version::Micro(4), EcLevel::L).unwrap();
    assert_eq!(code.width(), 17);
}

#[test]
fn test_empty_input() {
    let result = QrCode::new(b"");
    assert!(result.is_ok());
}

#[test]
fn test_long_input_auto_version() {
    let data = b"This is a test string for automatic version selection in QR code encoding.";
    let code = QrCode::new(data).unwrap();
    assert!(code.version().width() >= 21);
}

#[test]
fn test_data_too_long_standard_qr() {
    let data: Vec<u8> = (0..5000).map(|i| (i % 256) as u8).collect();
    let result = QrCode::with_error_correction_level(&data, EcLevel::L);
    assert!(result.is_err());
}

#[test]
fn test_encode_auto_micro_numeric() {
    let code = QrCode::new_micro(b"0123456789").unwrap();
    assert!(code.version().is_micro());
}

#[test]
fn test_encode_auto_micro_too_long() {
    let data: Vec<u8> = (0..100).map(|i| b'0' + (i % 10)).collect();
    let result = QrCode::new_micro(&data);
    assert!(result.is_err());
}

#[test]
fn test_eci_designator() {
    let mut bits = Bits::new(Version::Normal(1));
    bits.push_eci_designator(9).unwrap();
    bits.push_byte_data(b"test").unwrap();
    bits.push_terminator(EcLevel::L).unwrap();
    assert!(QrCode::with_bits(bits, EcLevel::L).is_ok());
}

#[test]
fn test_eci_designator_range() {
    let mut bits = Bits::new(Version::Normal(1));
    assert!(bits.push_eci_designator(0).is_ok());

    let mut bits = Bits::new(Version::Normal(1));
    assert!(bits.push_eci_designator(999999).is_ok());

    let mut bits = Bits::new(Version::Normal(1));
    assert!(bits.push_eci_designator(1000000).is_err());
}

#[test]
fn test_all_versions_encode() {
    for v in 1..=40 {
        let version = Version::Normal(v);
        let result = QrCode::with_version(b"A", version, EcLevel::L);
        assert!(result.is_ok(), "Version {v} should encode 1 byte");
    }
}

#[test]
fn test_all_micro_versions_encode() {
    for v in 1..=4 {
        let version = Version::Micro(v);
        let result = QrCode::with_version(b"0", version, EcLevel::L);
        assert!(result.is_ok(), "Micro version M{v} should encode 1 digit");
    }
}

#[test]
fn micro_padding_tracks_the_last_half_byte_and_rejects_extra_bits() {
    for v in [1, 3] {
        let version = Version::Micro(v);
        let mut bits = Bits::new(version);
        bits.push_numeric_data(b"1").unwrap();
        let payload = bits.len();
        bits.push_terminator(EcLevel::L).unwrap();
        assert_eq!(bits.len(), bits.max_len(EcLevel::L).unwrap());
        bits.push_terminator(EcLevel::L).unwrap();
        assert_eq!(bits.payload_bits_len(), payload);
        bits.push_number_checked(1, 1).unwrap();
        assert_eq!(QrCode::with_bits(bits, EcLevel::L).err(), Some(QrError::DataTooLong));
    }
}

#[test]
fn gs1_matches_explicit_fnc1_at_each_version_tier() {
    for data in [vec![], b"0104912345123459".to_vec(), b"A1".repeat(250), vec![b'x'; 1600]] {
        let code = QrCode::for_gs1(&data).unwrap();
        let encode = |version| {
            let mut bits = Bits::new(Version::Normal(version));
            bits.push_fnc1_first_position()?;
            bits.push_optimal_data(&data)?;
            bits.push_terminator(EcLevel::M)?;
            QrCode::with_bits(bits, EcLevel::M)
        };
        let Version::Normal(v) = code.version() else { panic!("expected normal QR") };
        assert_eq!(code.colors(), encode(v).unwrap().colors());
        if v > 1 {
            assert_eq!(encode(v - 1).err(), Some(QrError::DataTooLong));
        }
    }
}

#[test]
fn invalid_versions_are_rejected_before_mode_or_padding_arithmetic() {
    for version in [
        Version::Micro(i16::MIN),
        Version::Micro(0),
        Version::Micro(5),
        Version::Micro(i16::MAX),
        Version::Normal(i16::MIN),
        Version::Normal(41),
    ] {
        let error = QrError::InvalidVersion { version, ec_level: EcLevel::L };
        assert_eq!(QrCode::with_version(b"12A", version, EcLevel::L).err(), Some(error));
        let forced = QrCode::builder(b"12").version(version).ec_level(EcLevel::L).force_mode(Mode::Numeric);
        assert_eq!(forced.build().err(), Some(error));
        assert_eq!(Bits::new(version).push_terminator(EcLevel::L), Err(error));
    }
}

#[test]
fn invalid_eci_does_not_leave_a_mode_indicator_in_the_stream() {
    let mut bits = Bits::new(Version::Normal(1));
    bits.push_numeric_data(b"42").unwrap();
    let before = bits.len();
    assert_eq!(bits.push_eci_designator(u32::MAX), Err(QrError::InvalidEciDesignator { value: u32::MAX }));
    assert_eq!(bits.len(), before);
    bits.push_byte_data(b"ok").unwrap();
    let mut control = Bits::new(Version::Normal(1));
    control.push_numeric_data(b"42").unwrap();
    control.push_byte_data(b"ok").unwrap();
    assert_eq!(bits.into_bytes(), control.into_bytes());
    assert_eq!(Bits::new(Version::Micro(4)).push_eci_designator(u32::MAX), Err(QrError::UnsupportedCharacterSet));
}

#[test]
fn failed_segment_sequence_restores_partial_bytes_and_metadata() {
    for (mode, begin, end) in [(Mode::Byte, 3, 2), (Mode::Byte, 0, usize::MAX), (Mode::Numeric, 1, 2)] {
        let mut bits = Bits::new(Version::Normal(1));
        bits.push_alphanumeric_data(b"A").unwrap();
        let before = (bits.len(), bits.encoding_modes(), bits.payload_bits_len());
        let segments = [Segment { mode: Mode::Byte, begin: 0, end: 1 }, Segment { mode, begin, end }];
        let error = if mode == Mode::Numeric {
            QrError::InvalidCharacter { position: 0, byte: b'a' }
        } else {
            QrError::InvalidSegmentRange { begin, end, len: 3 }
        };
        assert_eq!(bits.push_segments(b"1a2", segments.into_iter()), Err(error));
        assert_eq!((bits.len(), bits.encoding_modes(), bits.payload_bits_len()), before);
        bits.push_numeric_data(b"23").unwrap();
        let mut control = Bits::new(Version::Normal(1));
        control.push_alphanumeric_data(b"A").unwrap();
        control.push_numeric_data(b"23").unwrap();
        assert_eq!(bits.into_bytes(), control.into_bytes());
    }
}

#[test]
fn forced_micro_modes_select_the_first_compatible_version() {
    for (mode, data, level, number) in [
        (Mode::Numeric, b"12345".as_slice(), EcLevel::L, 1),
        (Mode::Numeric, b"123456", EcLevel::L, 2),
        (Mode::Alphanumeric, b"123", EcLevel::L, 2),
        (Mode::Byte, b"123", EcLevel::M, 3),
        (Mode::Kanji, b"\x93\x5f", EcLevel::L, 3),
        (Mode::Byte, b"123456789", EcLevel::M, 4),
        (Mode::Numeric, b"1", EcLevel::Q, 4),
    ] {
        let builder = QrCode::builder(data).micro(true).ec_level(level).force_mode(mode);
        let pinned = builder.clone().version(Version::Micro(number)).build().unwrap();
        let actual = builder.build().unwrap();
        assert_eq!(actual.version(), pinned.version(), "{mode:?} at {level:?}");
        assert_eq!(actual.colors(), pinned.colors());
    }
    let builder = QrCode::builder(b"123").force_mode_typed::<qrcode_rs::ByteMode>().unwrap().micro(true);
    assert_eq!(builder.clone().build().unwrap().version(), Version::Micro(3));
    assert_eq!(builder.version(Version::Normal(2)).build().unwrap().version(), Version::Normal(2));
}

#[test]
fn forced_micro_modes_never_fall_back_to_normal_qr() {
    let builder = QrCode::builder([0xff; 16]).micro(true).force_mode(Mode::Byte);
    assert_eq!(builder.clone().ec_level(EcLevel::L).build().err(), Some(QrError::DataTooLong));
    assert_eq!(
        builder.ec_level(EcLevel::H).build().err(),
        Some(QrError::InvalidVersion { version: Version::Micro(4), ec_level: EcLevel::H })
    );
    assert_eq!(
        QrCode::builder(b"1a").micro(true).force_mode(Mode::Numeric).build().err(),
        Some(QrError::InvalidCharacter { position: 1, byte: b'a' })
    );
}

#[test]
fn forced_modes_pick_the_first_fitting_version_at_tier_boundaries() {
    for (mode, unit) in
        [(Mode::Byte, &b"x"[..]), (Mode::Numeric, b"1"), (Mode::Alphanumeric, b"A"), (Mode::Kanji, b"\x93\x5f")]
    {
        for v in [9, 26, 40] {
            let version = Version::Normal(v);
            let payload_bits = bits::data_capacity_bits(version, EcLevel::L).unwrap()
                - version.mode_bits_count()
                - mode.length_bits_count(version);
            let max = (0..=7089).take_while(|&n| mode.data_bits_count(n) <= payload_bits).last().unwrap();
            for len in [max, max + 1] {
                let data = unit.repeat(len);
                let builder = || QrCode::builder(&data).ec_level(EcLevel::L).force_mode(mode);
                let result = builder().build();
                if v == 40 && len > max {
                    assert_eq!(result.err(), Some(QrError::DataTooLong), "{mode:?}");
                    continue;
                }
                let expected = Version::Normal(if len == max { v } else { v + 1 });
                let code = result.unwrap();
                assert_eq!(code.version(), expected, "{mode:?}, {len}");
                assert_eq!(code.colors(), builder().version(expected).build().unwrap().colors());
            }
        }
    }
    let mut invalid = vec![b'A'; 4297];
    invalid[4296] = b'a';
    assert_eq!(
        QrCode::builder(invalid).force_mode(Mode::Alphanumeric).build().err(),
        Some(QrError::InvalidCharacter { position: 4296, byte: b'a' })
    );
}

#[test]
fn test_encode_auto_function() {
    let bits = bits::encode_auto(b"Hello, World!", EcLevel::M).unwrap();
    let code = QrCode::with_bits(bits, EcLevel::M).unwrap();
    assert!(code.width() >= 21);
}

#[test]
fn test_encode_auto_micro_function() {
    let bits = bits::encode_auto_micro(b"12345", EcLevel::L).unwrap();
    let code = QrCode::with_bits(bits, EcLevel::L).unwrap();
    assert!(code.version().is_micro());
}

#[test]
fn test_enriched_invalid_eci_designator() {
    let mut bits = Bits::new(Version::Normal(1));
    assert_eq!(bits.push_eci_designator(1_000_000), Err(QrError::InvalidEciDesignator { value: 1_000_000 }));
}

#[test]
fn test_enriched_invalid_character_kanji() {
    // An odd-length (single trailing byte) Shift-JIS payload reports position + byte.
    let mut bits = Bits::new(Version::Normal(5));
    assert_eq!(bits.push_kanji_data(b"\x93"), Err(QrError::InvalidCharacter { position: 0, byte: 0x93 }));
}

#[test]
fn test_enriched_invalid_version_carries_context() {
    // Micro QR does not support error correction level H.
    let err = match QrCode::with_version(b"0", Version::Micro(2), EcLevel::H) {
        Ok(_) => panic!("expected an error for Micro(2) + EcLevel::H"),
        Err(e) => e,
    };
    assert!(
        matches!(err, QrError::InvalidVersion { version: Version::Micro(2), ec_level: EcLevel::H }),
        "expected enriched InvalidVersion, got: {err:?}"
    );
    // Display must surface the context.
    let msg = format!("{err}");
    assert!(msg.contains("Micro(2)") || msg.contains("Micro"));
    assert!(msg.contains("H"));
}
