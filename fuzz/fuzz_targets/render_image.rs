#![no_main]

use libfuzzer_sys::fuzz_target;
use qrcode_image::{RenderOptions, Rgba, render_rgba};
use qrcode_rs::QrCode;

// Exercises the image backend with bounded dimensions.  A successful QR
// encoding is at most version 40 (177 modules), so the largest image this
// target can allocate remains bounded while still covering every renderer
// branch selected by the input.
fuzz_target!(|data: &[u8]| {
    let Some((&selector, payload)) = data.split_first() else {
        return;
    };
    let Ok(code) = QrCode::new(payload) else {
        return;
    };

    let mw = u32::from(selector & 7) + 1;
    let mh = u32::from((selector >> 3) & 7) + 1;
    let quiet = u32::from(selector % 5);
    let options = RenderOptions::default().module_size(mw, mh).quiet_zone(quiet);
    let image = render_rgba(&code, options).expect("bounded QR raster");
    let side = code.width() as u32 + 2 * quiet;
    assert_eq!(image.dimensions(), (side * mw, side * mh));
    for (index, color) in code.colors().iter().enumerate() {
        let x = quiet + (index % code.width()) as u32;
        let y = quiet + (index / code.width()) as u32;
        let channel = color.select(0, 255);
        assert_eq!(image[((x + 1) * mw - 1, (y + 1) * mh - 1)], Rgba([channel, channel, channel, 255]));
    }
});
