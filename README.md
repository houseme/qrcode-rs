# qrcode-rs

[![Build](https://github.com/houseme/qrcode-rs/workflows/Build/badge.svg)](https://github.com/houseme/qrcode-rs/actions?query=workflow%3ABuild)
[![crates.io](https://img.shields.io/crates/v/qrcode-rs.svg)](https://crates.io/crates/qrcode-rs)
[![docs.rs](https://docs.rs/qrcode-rs/badge.svg)](https://docs.rs/qrcode-rs/)
[![License](https://img.shields.io/crates/l/qrcode-rs)](./LICENSE-APACHE)
[![Crates.io](https://img.shields.io/crates/d/qrcode-rs)](https://crates.io/crates/qrcode-rs)
[![Security audit](https://github.com/houseme/qrcode-rs/actions/workflows/audit.yml/badge.svg)](https://github.com/houseme/qrcode-rs/actions/workflows/audit.yml)

`qrcode-rs` generates and renders QR Code and Micro QR Code symbols in Rust. Optional features let you scan images with the built-in QR scanner or use [`rqrr`](https://crates.io/crates/rqrr) for standard QR codes.

It is designed to cover the common cases well out of the box while still exposing lower-level building blocks for advanced encoding workflows such as fixed versions, mode forcing, GS1/FNC1 payloads, structured payload helpers, and custom rendering.

- Documentation: [docs.rs/qrcode-rs](https://docs.rs/qrcode-rs/)
- [Feature scope and proposed next steps](docs/index.md)
- Crate page: [crates.io/crates/qrcode-rs](https://crates.io/crates/qrcode-rs)
- Repository: [github.com/houseme/qrcode-rs](https://github.com/houseme/qrcode-rs)

## Highlights

Version 2.4.0 combines offline [GS1 Digital Link checks](#retail-digital-links),
[PNG verification](#check-a-png-before-writing-it) and
[batch reports](#check-a-label-batch) in either CLI. Each check is optional.

- Encode standard QR Code and Micro QR Code symbols.
- Use constructors, a builder, batch generation or the lazy `QrCode::stream` iterator.
- Render to terminal text, Unicode, ANSI, SVG, PNG, EPS, PIC, HTML, and PDF.
- Generate structured payloads for URLs, plain text, WiFi credentials, vCards, and GS1 data.
- Parse WiFi, vCard, and GS1 QR payloads back into typed data structures.
- Add accessible alt text and ARIA labels for SVG and HTML output.
- Install [`qrink`](https://crates.io/crates/qrink) to generate, inspect, decode and validate QR codes locally.
- Opt into `serde`, CLI support, async rendering, lightweight logging and image decoding via feature flags.
- Use the 2.0 split crates directly when a library needs only core, render, parse, decode, or one backend layer.
- Run without default features for lean `no_std + alloc` usage.

## Installation

CI checks the complete workspace with stable Rust and locked dependencies.
The crate manifests do not declare a minimum Rust version.

Use the default feature set if you want the most common renderers enabled:

```toml
[dependencies]
qrcode-rs = "2.4"
```

For `QrCode::new`, borrowed module colors and text output with `no_std + alloc`, disable the defaults.

```toml
[dependencies]
qrcode-rs = { version = "2.4", default-features = false }
```

For SVG output, add just `svg`.

```toml
[dependencies]
qrcode-rs = { version = "2.4", default-features = false, features = ["svg"] }
```

### Feature Flags

| Feature | Purpose |
| --- | --- |
| `default` | Enables `std`, `image`, `svg`, `pic`, `eps`, `html`, and `pdf`. |
| `std` | Links the standard library. Disable defaults and avoid features that require `std` for `no_std + alloc`. |
| `minimal` | Empty marker. It cannot disable defaults or features enabled elsewhere. |
| `image` | Raster image rendering, including PNG workflows. |
| `svg`, `pic`, `eps`, `html`, `pdf` | Individual renderer backends. |
| `serde` | `Serialize` / `Deserialize` support for core QR data types. |
| `template-json` | JSON load/export helpers for `QrTemplate` and `QrTemplatePatch`. |
| `log` | Emits encoder diagnostics through the `log` crate. |
| `deterministic` | Exposes explicit deterministic construction helpers for audit-sensitive call sites. |
| `parallel` | Enables Rayon-backed `QrCode::par_batch` for ordered parallel batch encoding. |
| `batch-zip-deflate` | Enables DEFLATE compression for library-level ZIP batch packaging. |
| `async` | Enables Tokio-backed async rendering helpers. |
| `cli-bin` | Builds `qrencodes` with the built-in Normal and Micro QR scanner (new in 2.4). |
| `cli` | Enables `cli-bin` and retains `decode-rqrr` for compatibility with 2.3 callers. |
| `decode-rqrr` | Enables the optional `rqrr` adapter for Normal QR. |
| `decode-rxing` | Scans Normal/Micro QR images and retains Structured Append headers and candidate failures. |
| `compat-1x` | Keeps the 1.x facade API available during the 2.0 migration. |

## Workspace Crates

Choose the smallest entry point that accepts the data you already have.
The table describes the 2.4 dependency graph.

| Input and task | Direct dependency | What Cargo brings in |
| --- | --- | --- |
| Bytes to QR matrix or terminal text | `qrcode-rs`, defaults off | Core, render, parse and decode contracts. No external packages. |
| Bitstream, error correction or mask selection | `qrcode-core` | No dependencies by default. `QrCode::new` lives in the facade. |
| WiFi, vCard or GS1 payload text | `qrcode-parse` | No dependencies. Accepts decoded content. |
| Existing module grid to text, Unicode or ANSI | `qrcode-render` | Core only. |
| Existing grid to one document format | `qrcode-render` and one of `qrcode-svg`, `qrcode-eps`, `qrcode-pic`, `qrcode-html`, `qrcode-pdf` | Shared render and core. No sibling backends. |
| Existing grid to pixels or PNG/JPEG | `qrcode-image` with `image` | Core, render, `std` and image codecs. |
| Grayscale views or Structured Append bit parsing | `qrcode-decode` | Core only. No scanner enabled by default. |
| Packed grayscale frame to Normal or Micro QR | `qrcode-decode` with `rxing` | Core and Rust `std`. No image codecs or external scanner. |
| Normal QR via an alternate decoder | `qrcode-decode` with `rqrr` | Core and the external `rqrr` dependency tree. |

For a raw camera frame, enable the scanner directly. The facade's
`decode-rxing` feature also enables image support. If you need both
`QrCode::new` and raw-frame scanning without codecs, combine the following
two entries. For scanning alone, omit the first line under `[dependencies]`.

```toml
[dependencies]
qrcode-rs = { version = "2.4", default-features = false }
qrcode-decode = { version = "2.4", features = ["rxing"] }
```

Cargo combines features requested by dependencies. Check the resolved
application with `cargo tree --edges normal,build` and trace unexpected
codecs with `cargo tree -e features -i image`. Version 2.3.1 has
additional scanner dependencies.

For command-line use, install `qrink` or build `qrencodes` with the facade's
`cli-bin` feature. Both include the full CLI backends. The release workflow uses
`qrcode-cli` to build `qrencodes` and omits it and the `qrcode-compat`
migration harness from the crates.io publish list.

See [running on small machines](docs/index.md#running-on-small-machines)
for a single-core workflow, memory estimates and scan limits.

## Quick Start

### Render a PNG

```rust
use qrcode_rs::render::image::Luma;
use qrcode_rs::QrCode;

fn main() {
    let code = QrCode::new(b"https://example.com").unwrap();
    let image = code
        .render::<Luma<u8>>()
        .min_dimensions(256, 256)
        .build();

    image.save("/tmp/qrcode.png").unwrap();
}
```

Generates:

![PNG output](docs/images/test_annex_i_qr_as_image.png)

### Builder API with a fixed error-correction level

```rust
use qrcode_rs::{EcLevel, QrCode};
use qrcode_rs::render::unicode;

fn main() {
    let code = QrCode::builder("https://example.com")
        .ec_level(EcLevel::H)
        .build()
        .unwrap();

    let terminal = code
        .render::<unicode::Dense1x2>()
        .quiet_zone(false)
        .build();

    println!("{terminal}");
}
```

### Generate a Micro QR SVG

```rust
use qrcode_rs::{EcLevel, QrCode, Version};
use qrcode_rs::render::svg;

fn main() {
    let code = QrCode::with_version(b"01234567", Version::Micro(2), EcLevel::L).unwrap();
    let image = code
        .render::<svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(svg::Color("#800000"))
        .light_color(svg::Color("#ffff80"))
        .build();

    println!("{image}");
}
```

Preview:

[![SVG output](docs/images/test_annex_i_micro_qr_as_svg.svg)](docs/images/test_annex_i_micro_qr_as_svg.svg)

## Common Encoding Helpers

Combine `micro(true)` with `force_mode` to pick the smallest compatible
Micro QR. An explicit `version` takes precedence. When no Micro QR fits,
the builder returns an error.

`qrcode-rs` includes convenience constructors for common payload types:

- `QrCode::for_url(...)`
- `QrCode::for_text(...)`
- `QrCode::for_wifi(ssid, password, auth)`
- `QrCode::for_vcard(name, phone, email)`
- `QrCode::for_gs1(...)`
- `QrCode::new_micro(...)`
- `QrCode::batch(inputs, ec_level)`
- `QrCode::batch_builder(inputs)` with `std`

Example:

```rust
use qrcode_rs::QrCode;

fn main() {
    let wifi = QrCode::for_wifi("GuestNetwork", "p\\;ss", "WPA").unwrap();
    let contact = QrCode::for_vcard("Ada Lovelace", "+15551234", "ada@example.org").unwrap();

    println!("wifi width = {}", wifi.width());
    println!("contact width = {}", contact.width());
}
```

## Batch Rendering And Packaging

Applications can build named in-memory outputs directly from the library:

```rust
use qrcode_rs::QrCode;

let files = QrCode::batch_builder(["alpha", "beta"])
    .file_extension("txt")
    .render_bytes(|code, _| Ok::<_, qrcode_rs::QrError>(
        code.render::<char>().quiet_zone(false).build().into_bytes()
    ))
    .unwrap();

let zip_bytes = files.to_zip().unwrap();
assert!(zip_bytes.starts_with(b"PK\x03\x04"));
```

With `image`, `BatchOutput<RgbaImage>::to_png_grid(...)` builds a PNG contact
sheet; with `batch-zip-deflate`, `to_zip_with(ZipCompression::Deflated)` writes
compressed ZIP entries.

`files.write_zip(&mut output)` and `write_zip_with` write directly to a
`std::io::Write` output without allocating the complete archive. Use a buffered
output starting at offset zero. The caller owns flushing and publication;
an error may leave a partial archive in the output.

For lazy inputs, `QrCode::batch_builder(inputs).render_zip(&mut output, render)`
encodes and renders each input immediately into a Stored ZIP. The
`render_zip_with` variant selects compression. These methods keep only the
current symbol and payload plus central-directory metadata, and return
`BatchZipError` for encoding, rendering or packaging failures. They share the
same caller-controlled flushing and partial-output contract as `write_zip`.

## Structured Payload Parsing

The `parse` module can turn QR payload text back into typed domain objects:

```rust
use qrcode_rs::parse::wifi::WifiConfig;

fn main() {
    let payload = r#"WIFI:T:WPA;S:GuestNetwork;P:p\;ss;H:false;;"#;
    let cfg = WifiConfig::parse(payload).unwrap();

    assert_eq!(cfg.ssid(), "GuestNetwork");
    assert_eq!(cfg.security().as_str(), "WPA");
    assert!(!cfg.hidden());
}
```

There are also parsers and examples for:

- `parse::vcard::VCard`
- `parse::gs1::Gs1Result`

`QrCode::for_gs1` encodes an element string with first-position FNC1.
`Gs1Result::parse` tolerates unknown application identifiers and short
fields. Validate business data separately. For a prepared GS1 Digital Link
URI, encode the URL directly with `QrCode::new`.

### Retail Digital Links

Use `DigitalLink` to build or check a limited set of uncompressed
[GS1 Digital Link URIs](https://ref.gs1.org/standards/digital-link/uri-syntax/1.7.0/).
It accepts an HTTPS link with an ASCII DNS host, a 14-digit GTIN (01)
including the check digit, optional lot (10), serial (21) and expiry (17).
Pass unescaped values to the constructor. Only the lot and serial support
percent escapes in a URI. Custom path prefixes, other keys and extra
parameters are outside this profile.

```rust
use qrcode_rs::{QrCode, parse::gs1::DigitalLink};

let link = DigitalLink::new("example.com", "09520123456788", Some("A/B"), None, Some("271231"))?;
let uri = link.to_string();
assert_eq!(uri, "https://example.com/01/09520123456788/10/A%2FB?17=271231");
assert_eq!(DigitalLink::parse(&uri)?, link);
let code = QrCode::new(&uri)?;
# Ok::<(), Box<dyn std::error::Error>>(())
```

The checks run offline. They cannot confirm that a product is registered,
that the destination is trustworthy or that a retail terminal will accept the label.

## Accessible Output

For a public URL, provide a link alongside the QR code. The following
example also labels the SVG with the URL. For credentials or private links,
use a purpose-specific label with `alt_text_custom` or `aria_label` to avoid
copying the payload into the page text.

```rust
use qrcode_rs::QrCode;
use qrcode_rs::render::svg;

fn main() {
    let payload = "https://example.com";
    let code = QrCode::new(payload).unwrap();
    let raw_svg = code.render::<svg::Color>().build();
    let labeled_svg = svg::aria_label(&raw_svg, &QrCode::alt_text(payload));

    println!("{labeled_svg}");
}
```

## Decoding with `rqrr`

Enable `decode-rqrr` to bridge generated or external grayscale QR images back into data:

```toml
[dependencies]
qrcode-rs = { version = "2.4", default-features = false, features = ["decode-rqrr"] }
```

```rust
use qrcode_rs::render::image::Luma;
use qrcode_rs::decode::rqrr::RqrrDecoder;
use qrcode_rs::decode::{GrayPixels, QrDecoder};
use qrcode_rs::QrCode;

fn main() {
    let payload = b"https://example.com/decode-bridge";
    let code = QrCode::new(payload).unwrap();
    let image = code.render::<Luma<u8>>().min_dimensions(200, 200).build();

    let decoded = RqrrDecoder::new().decode(GrayPixels::from(&image)).unwrap();
    assert_eq!(decoded[0].data(), payload);
}
```

## Normal, Micro, and Structured Append image scanning

Enable `decode-rxing` for the optional pure Rust image scanner. It borrows a
checked luma buffer and returns one `Result` per sampled candidate, retaining
independent failures alongside successful symbols. Payload bytes are not
transcoded; interpret UTF-8 explicitly when text is required.

The historical feature name selects a maintained private QR engine derived
from rxing 0.9.3. The new 2.2 scanner uses the project-owned
`qrcode_decode::rxing::BackendError` identity. Source provenance and bundled
Apache licensing are documented in the
[decoder dependency review](docs/qrcode-decode-dependency-onboarding.md).

```rust
use qrcode_rs::decode::GrayPixels;
use qrcode_rs::decode::rxing::RxingDecoder;

fn scan_luma(width: u32, height: u32, pixels: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let image = GrayPixels::try_new(width, height, pixels)?;
    for candidate in RxingDecoder::new().scan(image)? {
        let symbol = candidate?;
        println!("{:?}: {:?}", symbol.decoded().version(), symbol.decoded().data());
        if let Some(header) = symbol.structured_append() {
            println!("fragment {}/{}", header.position(), header.total());
        }
    }
    Ok(())
}
```

Use `ScanOptions` to configure pixel/candidate limits or explicit inverted
polarity. The default limits are 16,777,216 pixels, 32,768 pixels per side,
512 finder patterns, and 256 retained results. Limits return errors rather
than silently dropping candidates. `QrDecoder::decode` remains a strict
convenience interface, while `scan` exposes partial failures.

For Structured Append, select the intended fragments and pass their references
to `structured_append::reassemble_decoded`. It checks completeness, positions,
metadata and the recovered payload XOR. Eight-bit parity cannot uniquely
identify a message; colliding or duplicate groups must be resolved explicitly.
The existing `decode-rqrr` adapter remains available for normal QR codes.

## Command-Line Tool

Install [qrink](https://crates.io/crates/qrink) from crates.io.

```bash
cargo install qrink
qrink "https://example.com" -f png -o link.png
qrink validate link.png --expect "https://example.com"
qrink --micro -e L -f json 12345
qrink --input payload.bin -f png -o binary.png
qrink decode binary.png --format raw --output restored.bin
```

Use `--input -` for binary stdin. Byte mode preserves trailing newlines and
non-UTF-8 data. The maximum is 2,953 bytes at level L. For text, `--micro`
selects the smallest fitting Micro QR code per input, including batch records.
Use `-f json` to inspect the chosen version, encoding modes, module width,
remaining capacity and mask score without printing the input or matrix.

### Check a PNG before writing it

For single labels and directory or ZIP entries, both commands write 8-bit
grayscale PNGs when both colors are shades of gray. This preserves every
visible pixel but changes the file bytes and channel count. Color labels
and contact sheets use RGBA. Library callers still choose the pixel type.

From a checkout, run the following command with a public URL.

```sh
cargo run --locked -p qrink -- -f png --verify -o label.png 'https://example.com'
```

For a single PNG, `--verify` scans the encoded bytes in memory before
writing the file or stdout. It requires exactly one standalone QR or Micro
QR symbol with matching bytes, version and error correction level. A failed
candidate, mismatch or scan limit stops the command with a nonzero exit
status and leaves any existing file intact. Use `--input` for binary data
and `--invert` when generating inverted colors. The check uses the same
polarity as generation and the default scan limits below.

Both commands skip this check by default. Use `--verify` only with PNG
output. Test printed labels on the intended devices separately.

Use `--gs1-digital-link` to check the retail fields **before encoding**
each Normal QR. The CLI preserves the original URI bytes, including the
case of percent escapes. Combine both checks when producing a label.

```sh
cargo run --locked -p qrink -- --gs1-digital-link --verify -f png -o product.png \
  'https://example.com/01/09520123456788/10/A%2FB?17=271231'
```

### Check a label batch

Use `--batch-check` to render labels in memory and print one JSON object
per selected input. No labels are written. For a file of retail URLs,
run the check first, then generate the archive only on success.

```sh
cargo run --locked -p qrink -- --batch labels.txt --parallel --gs1-digital-link \
  --verify -f png --batch-check > report.jsonl &&
cargo run --locked -p qrink -- --batch labels.txt --parallel --gs1-digital-link \
  --verify -f png --batch-pack zip -o labels.zip
```

```json
{"file":"qr-0002.png","line":4,"ok":true,"record":2}
```

`record` counts selected labels from one. `line` is the physical start
line for text, CSV (including multiline records) and JSONL. JSON uses
`item` for the original one-based array position. Blank values and objects
missing the selected key are skipped. Failed labels include an `error`
without echoing the input. Check mode continues past independent label
errors, including invalid UTF-8 in an individual text or JSONL line.
It exits nonzero if any label fails. Broken JSON documents, invalid CSV
encoding or quoting, and I/O errors can stop the stream. Always check the
exit status. Omit `-o` and packaging options in check mode.

Both `qrink` and `qrencodes` also accept both checks during batch output.
`--verify` reads each PNG for directory or ZIP output and each occupied
cell of the final PNG for grid output. The grid scan budget covers the
whole sheet including unused cells, with at most 16,777,216 pixels and
32,768 pixels on either side. A successful check of individual
labels alone cannot guarantee that a grid fits or a destination is writable.

Checked directory batches stage rendered bytes in a private temporary
file before writing any labels. Allow temporary disk space for the batch.
Each file is replaced atomically. An I/O failure during publication can
leave an already written prefix. ZIP and grid each publish a single file.

### Using qrencodes

From 2.4, use `cli-bin` for `qrencodes` alone. Existing `cli` builds also
keep the `RqrrDecoder` API.

```bash
cargo install qrcode-rs --version 2.4.0 --locked --no-default-features --features cli-bin
```

Basic usage:

```bash
qrencodes "https://example.com"
qrencodes -f svg -o out.svg "https://example.com"
qrencodes -f png -o out.png --size 12 --dark '#1a1a2e' --light '#f5f5dc' "Hello"
printf 'piped input' | qrencodes -f unicode
qrencodes -f unicode --invert "https://example.com"
qrencodes --batch ./payloads.txt -f svg -o ./out
qrencodes --batch ./payloads.csv --batch-format csv --batch-column 2 --parallel -f png -o ./out
qrencodes --batch ./payloads.json --batch-format json --batch-key payload -f svg -o ./out
qrencodes --batch ./payloads.txt --batch-pack zip -f svg -o payloads.zip
qrencodes --batch ./payloads.txt --batch-pack grid --grid-columns 3 -f png -o payloads.png
qrencodes validate out.png --expect "Hello"
qrencodes validate out.png --print-payload
qrencodes decode out.png --format json
qrencodes decode out.png --format raw --output payload.bin
qrencodes decode first.png second.png --assemble
qrencodes decode inverted.png --invert
```

Place the file destination **after** the subcommand, as in
`qrink decode code.png --output payload.bin --format raw`. The generation
option `-o FILE` before an image command is rejected. `validate` uses stdout.

`validate` and `decode` scan normal, Micro, and Structured Append QR symbols.
`validate --expect` requires at least one matching payload. Omitting
`--expect` or passing `--print-payload` displays decoded content as lossy UTF-8.
`decode` supports text, JSON and raw bytes. Text requires valid UTF-8, JSON
preserves byte arrays and metadata, and raw output requires exactly one
logical payload. `--assemble`
explicitly reconstructs complete Structured Append groups. Missing, duplicate
or conflicting fragments fail before output is published. `--allow-partial`
permits failed image candidates while reporting them; unreadable images and
invalid assemblies still fail.

Inputs are regular files limited to 64 MiB encoded size and 32,768 pixels per
side, with a default 16,777,216-pixel budget adjustable by `--max-pixels` on
`decode`. Decoded and grayscale buffers have a combined 256 MiB budget; these
checks are not a total process-memory or execution-time guarantee. All inputs
and output representations are checked before stdout or atomic file writes.

Library callers can also render an encoded batch into stable, named in-memory
outputs and decide how to package them:

```rust
use qrcode_rs::{EcLevel, QrCode};

let codes = QrCode::batch(["alpha", "beta"], EcLevel::M)?;
let rendered = QrCode::batch_render(&codes).extension("txt").build::<char>();
assert_eq!(rendered[0].name(), "qr-0001.txt");
# Ok::<(), qrcode_rs::QrError>(())
```

Supported output formats:

- `json` (symbol metadata when generating)
- `string`
- `unicode`
- `ansi`
- `svg`
- `png`
- `eps`
- `pic`
- `html`
- `pdf`

See the full help with:

```bash
cargo run --no-default-features --features cli-bin -- --help
```

## More Examples

The [`examples/`](examples) directory covers the main workflows in this crate:

- Rendering: `encode_image`, `encode_svg`, `encode_html`, `encode_eps`, `encode_pic`, `encode_string`
- Advanced encoding: `encode_eci`, `encode_kanji`, `encode_fnc1`, `const_version`, `typed_encoding_mode`, `structured_append`
- Structured payloads: `parse_wifi`, `parse_vcard`, `parse_gs1`, `stream_codes`
- Plugins and async: `plugin_plain_text`, `plugin_invert_modules`, `async_render`
- Accessibility and styling: `accessible_svg`, `custom_colors`, `color_spaces`, `cmyk_print`, `batch_template`, `alt_text`
- Decoding and errors: `decode_roundtrip`, `error_handling`
- CLI patterns: `cli_tool`

## Migration

For the 1.x to 2.0 upgrade path, see [MIGRATION-1.x-to-2.0.md](MIGRATION-1.x-to-2.0.md). The `compat-1x` feature keeps the legacy facade available while call sites move to the builder, module-view, streaming, and split-crate APIs. Plugin authors can follow [PLUGIN_GUIDE.md](PLUGIN_GUIDE.md).

## Supply-chain verification

The repository checks its locked dependency graph with `cargo deny` and
`cargo vet` in CI. With defaults disabled, `minimal` and `minimal,svg`
use only workspace crates. Check either configuration locally.

```sh
cargo check --locked --no-default-features --features minimal
cargo check --locked --no-default-features --features minimal,svg
cargo tree --locked --no-default-features --features minimal --edges normal
```

Tagged releases include CycloneDX SBOM archives and Sigstore keyless
signatures. Install [cosign](https://docs.sigstore.dev/cosign/system_config/installation/)
and verify an asset with the certificate emitted alongside it:

```sh
cosign verify-blob release-artifact \
  --signature release-artifact.sig \
  --certificate release-artifact.pem \
  --certificate-identity-regexp '^https://github.com/houseme/qrcode-rs/.github/workflows/' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

GitHub provenance attestations for crate assets can be verified with:

```sh
gh attestation verify qrcode-rs-2.4.0.crate --repo houseme/qrcode-rs
```

## Security

See [SECURITY.md](SECURITY.md) for supported versions and the private
vulnerability-reporting process. The repository runs a scheduled RustSec
dependency advisory check; the badge above reflects that workflow, not a
security certification. The encoder does not provide encryption or
authentication, so applications must validate untrusted payloads and protect
generated files and logs. The current verification boundary and deferred
security gates are summarized in [docs/security-audit.md](docs/security-audit.md).

## License

Licensed under either of:

- Apache License, Version 2.0, ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

The derived QR engine in `crates/qrcode-decode/src/engine` is Apache-2.0 only;
its copyright notices, license and NOTICE remain bundled. Project-owned
source outside that directory retains the dual-license terms above.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for development and contribution guidelines, including the local property-test, differential-test, and fuzzing commands used by CI.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

## Acknowledgements

Thanks to [Kennytm](https://github.com/kennytm). This crate is based on [`qrcode-rust`](https://github.com/kennytm/qrcode-rust).
