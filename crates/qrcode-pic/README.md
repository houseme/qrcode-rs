# qrcode-pic

`qrcode-pic` is the pure Rust PIC/troff rendering backend for
[`qrcode-rs`](https://crates.io/crates/qrcode-rs).

```toml
[dependencies]
qrcode-render = "2.3"
qrcode-pic = "2.3"
```

Use `qrcode_render::Renderer` with `qrcode_render::Color` for the input
modules. For `QrCode::new` and just this backend, use the facade instead.

```toml
[dependencies]
qrcode-rs = { version = "2.3", default-features = false, features = ["pic"] }
```

## Features

| Feature | Purpose |
| --- | --- |
| `std` | Opts into the standard library. Disabled by default. |

Use this crate directly when integrating QR output into troff/PIC document
toolchains or other narrow rendering pipelines.
