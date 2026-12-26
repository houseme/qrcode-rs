# qrcode-core

`qrcode-core` is the zero-dependency QR encoding core used by
[`qrcode-rs`](https://crates.io/crates/qrcode-rs). It provides the bitstream,
mode optimization, Reed-Solomon, canvas, core type, module-view, and plugin
contracts without pulling in renderer or image dependencies.

Choose this crate for low-level encoding. For `QrCode::new` and
`code.colors()`, use `qrcode-rs` with `default-features = false`.
Both configurations support `no_std + alloc`.

```toml
[dependencies]
qrcode-core = "2.0"
```

To generate a Normal QR matrix directly, keep the same error correction
level through bit selection, codeword construction and drawing.

```rust
use qrcode_core::{bits, canvas::Canvas, ec, EcLevel};

fn main() -> Result<(), qrcode_core::QrError> {
    let level = EcLevel::M;
    let bits = bits::encode_auto(b"HELLO", level)?;
    let version = bits.version();
    let (data, ecc) = ec::construct_codewords(&bits.into_bytes(), version, level)?;
    let mut canvas = Canvas::new(version, level);
    canvas.draw_all_functional_patterns();
    canvas.draw_data(&data, &ecc);
    let modules = canvas.apply_best_mask().into_colors();
    assert_eq!(modules.len(), 21 * 21);
    Ok(())
}
```

The returned grid excludes the quiet zone. Leave four clear modules per
side when displaying this Normal QR.

## Features

| Feature | Purpose |
| --- | --- |
| `std` | Opts into the standard library. Disabled by default. |
| `serde` | Enables serialization for core QR types. |
| `bench-internals` | Exposes benchmark-only internals. Not a stable public surface. |

## Relationship to qrcode-rs

The facade crate re-exports the common `qrcode-core` types, including
`EcLevel`, `Version`, `Mode`, `QrError`, `ModuleSource`, `ModuleView`,
`QrCodeRef`, `Renderer`, `Encoder`, and the plugin registry contracts.

Use this crate directly only when you want a narrower dependency graph than the
facade provides.
