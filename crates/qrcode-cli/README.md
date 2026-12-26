# qrcode-cli

`qrcode-cli` packages the `qrencodes` command-line QR generator from
[`qrcode-rs`](https://crates.io/crates/qrcode-rs) as a split workspace
package used by release assets and CLI-focused builds. It supports string,
Unicode, ANSI, SVG, PNG, EPS, PIC, HTML, and PDF output, including stdin and
batch input.

From the repository root, run `cargo build --locked --release -p qrcode-cli`.
To install the published 2.4 command, use the facade package.

```bash
cargo install qrcode-rs --version 2.4.0 --locked --no-default-features --features cli-bin --bin qrencodes
```

Examples:

```bash
qrencodes "https://example.com"
qrencodes -f png --verify -o out.png --size 12 "Hello"
printf 'piped input' | qrencodes -f unicode
qrencodes --batch ./payloads.txt -f svg -o ./out
qrencodes --batch ./payloads.csv --batch-format csv --batch-column 2 --parallel -f png -o ./out
qrencodes --batch ./payloads.json --batch-format json --batch-key payload -f svg -o ./out
qrencodes --batch ./payloads.jsonl --batch-format jsonl --batch-key payload -f svg -o ./out
qrencodes --batch ./payloads.txt --batch-pack zip -f svg -o payloads.zip
qrencodes --batch ./payloads.txt --batch-pack grid --grid-columns 3 -f png -o payloads.png
qrencodes validate out.png --expect "Hello"
qrencodes validate out.png --print-payload
qrencodes decode out.png --format json
qrencodes decode out.png --format raw --output payload.bin
qrencodes decode first.png second.png --assemble
qrencodes decode inverted.png --invert
# Read newline-delimited payloads from stdin and write one file per payload.
printf 'first\nsecond\n' | qrencodes --batch - -f svg -o ./out
```

The standalone binary and the facade's feature-gated binary call the same
implementation through the facade's `cli-bin` feature. Both entry points retain
the same arguments, output and exit codes.

On a single core, leave `--parallel` off and use a ZIP or directory for
batches to avoid allocating a whole contact sheet. For 640×480 inputs,
`qrencodes decode label.png --max-pixels 307200` bounds the pixel count.
Allow additional memory for the codec, scanner and output.

Single PNGs and individual batch labels use 8-bit grayscale when both
colors are shades of gray. Color labels and grids use RGBA.

Use `--verify` for PNG output to scan the encoded bytes in memory
before writing. It requires one standalone symbol, zero candidate failures
and exact matches for the input bytes, version and correction level. It
honors `--invert` and applies the default scan limits. A failed check leaves
stdout empty and preserves the existing file. Omit this flag for
other output formats, `validate` and `decode`.

Use `--gs1-digital-link` to check the fields of each Normal QR
before generation. This offline check covers uncompressed HTTPS retail
links with GTIN (01) and optional lot (10), serial (21) and expiry (17).
It preserves the input URI and can be combined with `--verify`.

`validate` and `decode` support Normal, Micro and Structured Append QR images.
`validate` keeps its summary and lossy UTF-8 display. `decode` accepts multiple
image files and supports strict UTF-8 text, compact JSON and original raw bytes.
JSON contains `symbols`, `errors` and `assemblies`; each symbol retains its
bytes, version, EC level, source and optional Structured Append header. Raw
output requires exactly one logical payload.

Use `--assemble` to recover complete Structured Append groups. Missing or
duplicate fragments fail before publishing output; fragments are never
silently removed. Parity can collide between messages, so select the intended
files explicitly. `--allow-partial` reports failed candidates and outputs valid
symbols, but does not skip unreadable files or invalid assemblies. Use
`--invert` for opposite black/white polarity.

Encoded files are limited to 64 MiB, sides to 32,768 pixels, and default input
pixels to 16,777,216 (`decode --max-pixels` can adjust the pixel budget).
Decoded plus grayscale buffers have a nominal 256 MiB limit. Across multiple
images, at most 4,096 symbols/failures and 256 MiB of payload are retained;
serialized output also has a 256 MiB limit. These are resource checks, not a
total RSS or runtime guarantee. Inputs, assemblies and output formats are
validated before stdout or atomic file publication.

Batch input ignores blank or whitespace-only payloads while preserving the exact
contents of each non-empty payload. Use `--batch -` for a pipe. CSV input uses a 1-based
`--batch-column`, JSON/JSONL input reads strings or a string field named by
`--batch-key`. Objects missing the selected key are skipped.

Run `qrencodes --batch labels.txt --batch-check --verify -f png --parallel`
to check individual labels without creating files. The JSON Lines report
on stdout includes the one-based selected record number, intended name,
source line (or JSON item), success and any label error. A failed check
produces a nonzero exit status. Recoverable record errors do not prevent
checking later labels. A malformed document can terminate the report.

Parallel rendering uses ordered chunks of up to 64 records, reduced for
large raster dimensions. Checked and parallel directory output, plus
sequential JSON directory output, use a private temporary file for rendered
bytes. Leave enough space on the temporary volume. A later write failure
can leave previously published files intact. ZIP metadata, the largest
input record and grid storage still contribute to memory use.

Use `--batch-pack zip` to write one uncompressed archive, or `--batch-pack grid`
with PNG output to draw compact QR symbols directly into one contact sheet.
The direct grid canvas uses the 256 MiB rendering budget. With `--verify`,
the whole sheet must fit the 16,777,216-pixel scan budget. Each occupied
cell is read back from the final PNG, even for repeated labels.

Regular file outputs are replaced only after a temporary output has been
successfully written and flushed. Existing permissions are preserved. Read-only
files, output symlinks, and special file destinations are rejected; stdout and
`--output -` retain their normal behavior.
