//! Choose a QR label based on who may read the payload. Escape the label
//! with your HTML template engine when using it as an image's alt text.
//!
//! Run: `cargo run --example alt_text`

use qrcode_rs::QrCode;

fn main() {
    // The default label includes the full URL. Use it only for public content.
    let guide = "https://example.com/guide";
    println!("{}", QrCode::alt_text(guide));
    println!(r#"<a href="{guide}">Open the event guide</a>"#);

    // Only serve the private QR image to authorized users. The alternative
    // route must check the same permissions without putting a token in the link.
    let private_url = "https://example.com/tickets?token=demo-only";
    let label = QrCode::alt_text_custom(private_url, |_| "查看我的入场券".to_owned());
    assert!(!label.contains("demo-only"));
    println!("{label}");
    println!(r#"<a href="/account/tickets" lang="zh">登录后查看入场券</a>"#);
}
