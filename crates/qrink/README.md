# qrink

Generate and inspect QR codes, scan PNG or JPEG files, and validate decoded
content. The executable is called `qrink`. It shares its implementation with
`qrencodes` from [qrcode-rs](https://github.com/houseme/qrcode-rs).

From the repository root, install the local version with
`cargo install --locked --path crates/qrink`. Once published on crates.io,
install it with `cargo install qrink`.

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

Run `qrink --help` and `qrink decode --help` for all options.
