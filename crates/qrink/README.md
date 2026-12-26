# qrink

Generate and inspect QR codes, scan PNG or JPEG files, and validate decoded
content. The executable is called `qrink`. It shares its implementation with
`qrencodes` from [qrcode-rs](https://github.com/houseme/qrcode-rs).

Install with `cargo install qrink --version 2.4.0 --locked` or run
`cargo install --locked --path crates/qrink` from the repository root.

```sh
qrink 'https://example.org'
qrink 'https://example.org' -f png -o code.png
qrink validate code.png --expect 'https://example.org'
qrink --micro -e L -f json 12345
qrink --input payload.bin -f png -o binary.png
qrink decode binary.png --format raw --output recovered.bin
printf 'first\nsecond\n' | qrink --batch - --batch-pack zip -f svg -o labels.zip
```

Use `--input -` for exact bytes from stdin. Plain piped text drops one
trailing line ending. Binary input always uses byte mode and fits up to
2,953 bytes at level L. The default level M and fixed versions have smaller
limits. Use `--qr-version M3` or `M4` for fixed Micro QR byte mode.

`--micro` chooses the smallest supported Micro QR version for each text
record. It fails if the input or correction level cannot fit. Generation
with `-f json` reports symbol metadata and omits the original data and
matrix. The separate `decode --format json` command includes decoded data.

On a single core, leave `--parallel` off and use a ZIP or directory for
batches to avoid allocating a whole contact sheet. For 640×480 inputs,
`qrink decode label.png --max-pixels 307200` bounds the pixel count.
Allow additional memory for the codec, scanner and output.

Single PNGs and individual batch labels use 8-bit grayscale when both
colors are shades of gray. Color labels and grids use RGBA.

For a single PNG, `qrink --input payload.bin -f png --verify -o binary.png`
scans the final PNG in memory before writing. Exactly one standalone
symbol must match the input bytes, version and correction level. A failed
check writes nothing to stdout and leaves an existing file intact. The
check uses the default 16,777,216-pixel scan limit and honors `--invert`.
It is opt-in and unavailable for `validate` and `decode`.

To check retail fields before generation, use `--gs1-digital-link` for
Normal QR. It checks an uncompressed HTTPS link containing GTIN
(01) and optional lot (10), serial (21) and expiry (17) offline. Combine
it with `--verify` to also check the generated PNG.

```sh
qrink --gs1-digital-link --verify -f png -o product.png 'https://example.com/01/09520123456788/10/A%2FB?17=271231'
```

Both checks work with `--batch`. Use `--batch-check` without an output
path to print ordered JSON Lines results without writing any labels.
The report includes the one-based record number and starting line or
JSON item. The command exits nonzero on failure. Keep the same options
for generation to verify each PNG or occupied grid cell before publication.

```sh
qrink --batch labels.txt --parallel --gs1-digital-link --verify -f png --batch-check
```

Run `qrink --help` and `qrink decode --help` for all options.
