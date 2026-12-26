# qrcode-rs

Generate, render and optionally scan QR and Micro QR codes locally.
Use `qrcode-rs` in a Rust application or [`qrink`](https://crates.io/crates/qrink)
in a shell or build pipeline. Both use the same encoding and rendering code.

## Features

This guide covers 2.4.0. Both commands support [label checks](#label-checks-in-240)
for individual PNGs, retail links and batches. Existing 2.3 callers can keep
the `cli` feature. Use `cli-bin` to build the command without the optional
`rqrr` adapter.

| Task | Entry point | Limits to keep in mind |
| --- | --- | --- |
| Encode data | `QrCode::new`, `with_version`, `new_micro` | Normal QR supports versions 1–40 and L/M/Q/H. Micro M1–M4 have different mode and correction limits. |
| Render a symbol | `QrCode::render`, templates and renderer crates | Keep a quiet zone of four modules per side for Normal QR and two for Micro. Test the final size, colors and overlays on target devices. |
| Inspect a symbol | `QrCode::info`, `analyze`, `qrink -f json` | Generation JSON omits the payload and matrix. The mask score describes the symbol pattern and cannot predict scan success. |
| Process structured data | WiFi, vCard and GS1 helpers | `for_gs1` writes first-position FNC1. The element-string parser tolerates unknown or short fields. Use `DigitalLink` for the supported retail URI subset. |
| Scan images | `decode-rxing`, `qrink decode` | Scan Normal and Micro QR, inspect individual failures and explicitly reassemble Structured Append fragments. Preserve raw bytes for binary data. |
| Generate batches | `QrCode::batch`, `par_batch`, `qrink --batch`, `--batch-check` | The CLI reads lines, CSV, JSON or JSONL and produces a directory, ZIP or PNG grid. A directory can retain earlier files if a later write fails. |

## Quick Start

```rust
use qrcode_rs::QrCode;

let code = QrCode::new(b"https://example.com").unwrap();
let text = code.render::<char>().dark_color('#').light_color(' ').build();
println!("{text}");
```

To generate a label and check the saved image, run these commands in a scratch directory.

```sh
cargo install qrink --locked
qrink 'https://example.com' -f png -o label.png
qrink validate label.png --expect 'https://example.com'
qrink --micro -e L -f json 12345
```

On a successful scan, `validate --expect` requires at least one matching
payload. Without `--expect`, `validate` prints decoded content.
`decode --format json` also includes the payload. For exact bytes, use
`--input` when generating and `qrink decode label.png --format raw --output recovered.bin`
when reading a single logical payload.

For web pages, provide an equivalent link or action. `QrCode::alt_text`
includes the payload. Use a custom label for sensitive data such as WiFi
credentials or access tokens.

## Running on small machines

For a single CPU and 512 MiB of RAM, start with one label at a time.
On an x86_64 Linux Spot instance of that size, a development
build passed 19 scan tests and 16 CLI tests per binary. We built the release
binaries on a separate machine. This was a short runtime check. It sets
neither a minimum RAM requirement nor a sustained throughput guarantee.

### Choose the input first

| Workload | Smallest practical starting point |
| --- | --- |
| Read WiFi, vCard or GS1 fields after scanning | `qrcode-parse` alone |
| Control bit segments, codewords and the canvas | `qrcode-core` alone |
| Generate a QR with `QrCode::new` | `qrcode-rs` with `default-features = false`. Borrow `code.colors()` to avoid cloning. |
| Generate just SVG or PNG | Add only `svg` or `image` to that facade configuration. SVG works with `no_std + alloc`. |
| Render a grid you already have | `qrcode-render` for text, plus the one format crate you use for vector output |
| Scan a packed camera frame | `qrcode-decode` with `rxing` and a borrowed `GrayPixels` view. This requires Rust `std`. |

For example, this application dependency enables direct grayscale scanning
without a PNG/JPEG codec. In 2.4 the only other package in the build
and runtime graph is `qrcode-core`.

```toml
[dependencies]
qrcode-decode = { version = "2.4", features = ["rxing"] }
```

Supply one tightly packed byte per pixel, without row padding. A 640×480
frame takes 300 KiB in grayscale or 1,200 KiB in RGBA8, before decoder
scratch space and results. Set `ScanOptions::max_pixels` to match the
largest expected frame. Limit candidates with `max_results` and finder
patterns with `max_finder_patterns`. Exceeding a limit returns an error.
Check the [crate selection table](https://github.com/houseme/qrcode-rs#workspace-crates) for other inputs.

### Run a small job

Use a release binary built for the target OS and CPU. If compiling locally,
`cargo build --locked --release -j 1 -p qrink` limits concurrent compiler jobs.
It does not bound the memory used by one compiler process.

```sh
qrink 'https://example.com' --size 6 -f png -o label.png
qrink decode label.png --max-pixels 307200 --format raw
printf 'first\nsecond\n' | qrink --batch - -f svg --batch-pack zip -o labels.zip
```

- `--size` sets pixels per module. Doubling it quadruples raster area.
  Keep the quiet zone and test the smallest acceptable size on the target reader.
- The example pixel cap admits 640×480. It applies to `decode` only and
  does not limit total process memory. Check image dimensions before allocating
  buffers in your own application.
- On one core, leave `--parallel` off. Prefer separate labels or a ZIP to a
  large grid. Reserve temporary disk space for parallel or verified
  directory batches. In Rust, consume `QrCode::stream` incrementally.
- For existing modules, use `qrcode_image::render_luma` for grayscale.
  The CLI automatically uses one channel for neutral colors
  on individual PNGs. Color and grid PNGs use four channels.

## Label checks in 2.4.0

Use `--verify` for single and batch PNGs in either command. It scans the
final PNG before writing and requires one standalone symbol per label
matching the input bytes, version and correction level. Grid checks read each occupied cell independently.
During generation, verification failure prevents publication and leaves
existing labels intact. In check mode, stdout carries the JSONL report.
Test printed labels and target devices separately.

Use `parse::gs1::DigitalLink` to build or parse a retail HTTPS link offline.
The optional `--gs1-digital-link` check validates the GTIN (01), lot (10),
serial number (21) and expiry (17) when present, before encoding the
original URI as a Normal QR. GTIN is required. See the
[supported subset](https://github.com/houseme/qrcode-rs/blob/main/crates/qrcode-parse/README.md#gs1-retail-links)
and [GS1 URI syntax](https://ref.gs1.org/standards/digital-link/uri-syntax/1.7.0/).

```sh
cargo run --locked -p qrink -- --gs1-digital-link --verify -f png -o label.png \
  'https://example.com/01/09520123456788/10/A%2FB?17=271231'
```

Use `--batch-check` without an output path to get one JSON result per
selected label on stdout. The report preserves input order even with
`--parallel`. Use the one-based line number or JSON item to correct
failed records before generating the batch. A malformed text or JSONL
line, including invalid UTF-8, gets its own error and leaves later records
available for checking. CSV fields can span lines. The parser checks all
columns but accumulates only the selected field across lines. Invalid CSV
encoding or quotes can end the report early. Check the exit status.

```sh
cargo run --locked -p qrink -- --batch labels.txt --batch-check --parallel --gs1-digital-link --verify -f png
```

## Proposed next steps

These are candidates for compatible 2.x releases. See the
[changelog](https://github.com/houseme/qrcode-rs/blob/main/CHANGELOG.md)
for released functionality.

1. **Test retail interoperability.** Compare the supported link forms with
   independent implementations and retail scanners. Product registration,
   link resolution and certification remain outside the library.
2. **Check field workflows.** Use anonymized batches to evaluate operator
   retries and temporary disk requirements for large directory outputs.

## Feature Flags

For `no_std + alloc` builds, disable default features. The `minimal` and
`minimal,svg` configurations then use only workspace crates at runtime.
The [README](https://github.com/houseme/qrcode-rs#feature-flags) lists more options.

| Feature | Default | Description |
|---------|---------|-------------|
| `std` | Yes | Standard library support |
| `image` | Yes | PNG/JPEG rendering via the `image` crate |
| `svg`   | Yes | SVG vector rendering |
| `eps`   | Yes | Encapsulated PostScript rendering |
| `pic`   | Yes | PIC (troff) rendering |
| `html`  | Yes | HTML table / CSS Grid rendering |
| `pdf`   | Yes | vector PDF rendering |
| `async` | No  | Tokio-backed async rendering helpers |
| `decode-rqrr` | No | Independent `rqrr` adapter for Normal QR |
| `decode-rxing` | No | Built-in QR scanner for Normal, Micro and Structured Append images |
| `parallel` | No | Ordered parallel batch encoding with Rayon |
| `cli-bin` | No | Build `qrencodes` with the built-in scanner (2.4) |
| `cli` | No | Build `qrencodes` and retain the 2.3 `decode-rqrr` API |
| `compat-1x` | No | 1.x facade API during the 2.0 migration |

## Modules

- [`qrcode_rs::QrCode`](https://docs.rs/qrcode-rs/latest/qrcode_rs/struct.QrCode.html) — Main entry point for encoding
- [`qrcode_rs::bits`](https://docs.rs/qrcode-rs/latest/qrcode_rs/bits/index.html) — Bit-level data encoding
- [`qrcode_rs::canvas`](https://docs.rs/qrcode-rs/latest/qrcode_rs/canvas/index.html) — QR code canvas and masking
- [`qrcode_rs::ec`](https://docs.rs/qrcode-rs/latest/qrcode_rs/ec/index.html) — Reed-Solomon error correction
- [`qrcode_rs::optimize`](https://docs.rs/qrcode-rs/latest/qrcode_rs/optimize/index.html) — Data mode segmentation optimizer
- [`qrcode_rs::render`](https://docs.rs/qrcode-rs/latest/qrcode_rs/render/index.html) — Rendering pipeline and Pixel trait
- Split crates include `qrcode-core`, `qrcode-render`, `qrcode-parse`, `qrcode-decode`, `qrcode-image`, `qrcode-svg`, `qrcode-eps`, `qrcode-pic`, `qrcode-html` and `qrcode-pdf`.

## Migration

- [Migrating from qrcode-rs 1.x to 2.0](https://github.com/houseme/qrcode-rs/blob/main/MIGRATION-1.x-to-2.0.md)

## License

Project-owned code is available under [Apache License, Version 2.0](https://www.apache.org/licenses/LICENSE-2.0) or [MIT License](https://opensource.org/licenses/MIT) at your option.
The [derived QR engine](https://github.com/houseme/qrcode-rs/tree/main/crates/qrcode-decode/src/engine) is Apache-2.0 only.
