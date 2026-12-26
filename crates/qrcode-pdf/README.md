# qrcode-pdf

`qrcode-pdf` is the pure Rust vector PDF rendering backend for
[`qrcode-rs`](https://crates.io/crates/qrcode-rs). It does not depend on an
external PDF library.

```toml
[dependencies]
qrcode-render = "2.3"
qrcode-pdf = "2.3"
```

Use `qrcode_render::Renderer` with `qrcode_render::Color` for the input
modules. For `QrCode::new` and just this backend, use the facade instead.

```toml
[dependencies]
qrcode-rs = { version = "2.3", default-features = false, features = ["pdf"] }
```

## Features

| Feature | Purpose |
| --- | --- |
| `std` | Opts into the standard library. Disabled by default. |

Use this crate directly for document-generation workflows that only need the PDF
backend plus the shared core/render contracts.
