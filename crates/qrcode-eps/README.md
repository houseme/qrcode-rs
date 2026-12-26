# qrcode-eps

`qrcode-eps` is the pure Rust Encapsulated PostScript renderer for
[`qrcode-rs`](https://crates.io/crates/qrcode-rs).

```toml
[dependencies]
qrcode-render = "2.3"
qrcode-eps = "2.3"
```

Use `qrcode_render::Renderer` with `qrcode_render::Color` for the input
modules. For `QrCode::new` and just this backend, use the facade instead.

```toml
[dependencies]
qrcode-rs = { version = "2.3", default-features = false, features = ["eps"] }
```

## Features

| Feature | Purpose |
| --- | --- |
| `std` | Opts into the standard library. Disabled by default. |

Use this crate directly for print or prepress workflows that only need the EPS
backend plus the shared core/render contracts.
