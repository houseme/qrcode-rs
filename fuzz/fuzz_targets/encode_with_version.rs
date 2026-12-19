#![no_main]

use libfuzzer_sys::fuzz_target;
use qrcode_rs::{EcLevel, QrCode, Version};

fuzz_target!(|data: &[u8]| {
    let Some((&selector, payload)) = data.split_first() else {
        return;
    };
    // Use the quotient for the correction level so the first 176 selectors
    // exercise all 44 versions at all four levels.
    let version = match i16::from(selector % 44) {
        n @ 0..=39 => Version::Normal(n + 1),
        n => Version::Micro(n - 39),
    };
    let ec = match (selector / 44) % 4 {
        0 => EcLevel::L,
        1 => EcLevel::M,
        2 => EcLevel::Q,
        _ => EcLevel::H,
    };
    if let Ok(code) = QrCode::with_version(payload, version, ec) {
        assert_eq!(code.version(), version);
        assert_eq!(code.error_correction_level(), ec);
        assert_eq!(code.colors().len(), (version.width() as usize).pow(2));
    }
});
