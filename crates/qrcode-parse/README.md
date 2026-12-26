# qrcode-parse

`qrcode-parse` provides zero-dependency parsers for common QR payload formats:
WiFi credentials, vCard contact data, and GS1 application identifiers. It is
the decode-side companion to the structured payload helpers in
[`qrcode-rs`](https://crates.io/crates/qrcode-rs).

```toml
[dependencies]
qrcode-parse = "2.0"
```

For encoding and parsing without image codecs, disable the facade defaults.

```toml
[dependencies]
qrcode-rs = { version = "2.3", default-features = false }
```

## Features

| Feature | Purpose |
| --- | --- |
| `std` | Opts into the standard library. Disabled by default. |

## Modules

- `wifi`: parses `WIFI:T:...;S:...;P:...;;` payloads.
- `vcard`: parses vCard 2.1, 3.0, and 4.0 style payloads.
- `gs1` provides tolerant element-string parsing through `Gs1Result` and
  separate offline retail URI checks through `DigitalLink`.

## GS1 retail links (unreleased)

```rust
use qrcode_parse::gs1::DigitalLink;

let link = DigitalLink::new("example.com", "09520123456788", Some("A/B"), None, Some("271231"))?;
let uri = link.to_string();
assert_eq!(uri, "https://example.com/01/09520123456788/10/A%2FB?17=271231");
assert_eq!(DigitalLink::parse(&uri)?, link);
# Ok::<(), qrcode_parse::ParseError>(())
```

This subset of [GS1 Digital Link](https://ref.gs1.org/standards/digital-link/uri-syntax/1.7.0/)
supports HTTPS and an ASCII DNS host followed directly by a 14-digit
GTIN (01) with a valid check digit. Optional lot (10) and serial (21)
path values use 1–20 GS1 X characters each, in that order when both
occur. Supply unescaped values to `new`. Parsing splits the path before
unescaping each qualifier once. The two qualifiers use inline storage.
Building and parsing the link require no heap allocation, even for escaped
values. Formatting emits the whole URI in one write, using at most 417
bytes of temporary storage for the URI. Use `write!` with an existing
buffer to reuse output storage when formatting many links. Standalone dot
segments are unsupported.
The only query parameter is expiry (17) as YYMMDD, with day 00 allowed.

Links longer than 417 bytes cannot fit this subset. The parser rejects
them before scanning the input. Putting 01, 10 or 21 in the query reports
the misplaced identifier without echoing the field value.

Other keys, prefixes and extensions return `ParseError::UnsupportedDigitalLink`.
Validation checks syntax locally and makes no assertion about company
prefix ownership, product registration or the destination website.
