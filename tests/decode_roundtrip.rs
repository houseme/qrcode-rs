//! Encode → render → rqrr decode roundtrip tests (only run with `decode-rqrr`).

#![cfg(feature = "decode-rqrr")]

use image::{ImageFormat, Luma, Rgba};
use qrcode_rs::QrCode;
use qrcode_rs::decode::rqrr::RqrrDecoder;
use qrcode_rs::decode::{GrayPixels, QrDecoder};
use qrcode_rs::render::image::encode_to_format;

fn decode_roundtrip(original: &[u8]) {
    let code = QrCode::new(original).unwrap();
    let luma = code.render::<Luma<u8>>().min_dimensions(200, 200).build();
    let rgba = code.render::<Rgba<u8>>().min_dimensions(200, 200).build();
    let png = encode_to_format(&rgba.into(), ImageFormat::Png).unwrap();
    let from_png = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap().into_luma8();
    for image in [luma, from_png] {
        let decoded = RqrrDecoder::new().decode(GrayPixels::from(&image)).expect("rqrr should decode the rendered QR");
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].data(), original, "payload should round-trip exactly");
        assert_eq!(decoded[0].version(), code.version());
        assert_eq!(decoded[0].ec_level(), code.info().ec_level(), "ec level should round-trip");
    }
}

#[test]
fn roundtrip_short_url() {
    decode_roundtrip(b"https://example.com");
}

#[test]
fn roundtrip_longer_payload() {
    decode_roundtrip(b"qrcode-rs decode bridge roundtrip test 0123456789 !@#$%");
}

#[test]
fn roundtrip_numeric() {
    decode_roundtrip(b"01234567890123456789");
}
