//! Render a high-contrast SVG with a localized accessible name.
//! Place a link next to it so users can open the guide without scanning.
//!
//! ```html
//! <a href="https://example.com/guide" lang="zh">打开活动指南</a>
//! ```
//!
//! Requires the `svg` feature (on by default).
//!
//! Run: `cargo run --example accessible_svg`

use qrcode_rs::render::svg;
use qrcode_rs::{QrCode, QrTemplate};

fn main() {
    let code = QrCode::new("https://example.com/guide").unwrap();
    let style = QrTemplate::high_contrast();
    let image = code
        .render::<svg::Color>()
        .dark_color(svg::Color(&style.dark_color))
        .light_color(svg::Color(&style.light_color))
        .quiet_zone(style.quiet_zone)
        .build();

    // Pass plain text once. The SVG renderer escapes attribute values.
    let image = svg::aria_label(&image, r#"活动指南 "A & B" <中文版>"#);
    let image = svg::inject_attributes(&image, &[("xml:lang", "zh")]);
    assert!(image.contains(r#"aria-label="活动指南 &quot;A &amp; B&quot; &lt;中文版&gt;""#));
    println!("{image}");
}
