use qrcode_rs::{EcLevel, QrCode, parse, render::svg};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn wifi(ssid: &str, password: &str, auth: &str) -> String {
    parse::wifi::encode_wifi(ssid, password, auth)
}

#[wasm_bindgen]
pub fn vcard(name: &str, phone: &str, email: &str) -> String {
    parse::vcard::encode_vcard(name, phone, email)
}

#[wasm_bindgen]
pub fn render(payload: &str, micro: bool, level: &str, color: &str) -> Option<String> {
    let level = match level {
        "L" => EcLevel::L,
        "M" => EcLevel::M,
        "Q" => EcLevel::Q,
        "H" => EcLevel::H,
        _ => return None,
    };
    let code = QrCode::builder(payload).micro(micro).ec_level(level).build().ok()?;
    Some(code.render::<svg::Color>().min_dimensions(768, 768).dark_color(svg::Color(color)).build())
}
