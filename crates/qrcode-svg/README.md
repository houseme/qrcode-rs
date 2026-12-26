# qrcode-svg

`qrcode-svg` is the pure Rust SVG rendering backend for
[`qrcode-rs`](https://crates.io/crates/qrcode-rs). It provides SVG color types,
renderer integration, and small post-processing helpers such as ARIA labeling.

```toml
[dependencies]
qrcode-render = "2.3"
qrcode-svg = "2.3"
```

Use `qrcode_render::Renderer` with `qrcode_render::Color` for the input
modules. For `QrCode::new` and just this backend, use the facade instead.

```toml
[dependencies]
qrcode-rs = { version = "2.3", default-features = false, features = ["svg"] }
```

## Features

| Feature | Purpose |
| --- | --- |
| `std` | Opts into the standard library. Disabled by default. |

Use this crate directly when building a renderer plugin or when a library wants
SVG output without depending on every facade default backend.
