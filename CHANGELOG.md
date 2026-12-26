# Changelog

## [2.4.0] - 2026-12-26

`qrink` and `qrencodes` can check retail links offline, scan the final PNG
before writing it and report errors across a batch. Use each check on its
own or combine them in a single run.

### Added

- Add `parse::gs1::DigitalLink` and the opt-in `--gs1-digital-link` CLI
  check for a subset of retail HTTPS links with GTIN, lot, serial and
  expiry fields. Keep existing FNC1 element-string parsing unchanged.
- Add `--verify` to scan generated PNGs before publication in `qrink`
  and `qrencodes`. Require a single matching symbol per label, including
  each occupied cell of a decoded grid. Check bytes, version and correction
  level and retain existing outputs on validation failure.
- Add `--batch-check` to run label checks without publishing files.
  Stream ordered JSON Lines results with selected record numbers, intended
  filenames and source lines or JSON item positions. Both generation and
  check mode support `--gs1-digital-link` and `--verify` together.
- Show how to label public and private QR codes in the accessibility
  examples without putting private credentials in alternative text.

### Changed

- Reduce standalone `qrcode-decode` with `rxing` to `qrcode-core` and
  Rust's standard library. Preserve backend error types and messages.
- Implement `core::error::Error` for `RenderError` and `PluginError` even
  when the corresponding crate's `std` feature is disabled.
- Use 8-bit grayscale PNGs for CLI labels with two neutral colors. Single
  files, directory entries and ZIP entries retain the same visible pixels.
  The channel count and file bytes change. Consumers that require RGBA
  should convert explicitly. Color labels and grids keep RGBA output.
- Keep `decode-rqrr` available through `cli` for 2.3 callers. The new
  `cli-bin` feature powers both commands without the external adapter.
- Reuse one binary matrix per scan and store local thresholds in bytes.
  Recover blurred labels with a narrow brightness range on frames at
  least 40 pixels wide and tall.
- Continue batch checks after invalid UTF-8 in text and JSONL records.
  Retain only the selected CSV field and stream reports directly to JSONL.
- Check the full sheet dimensions before rendering a verified grid and
  borrow contiguous grayscale cells when the sheet has one column.
- Bound parallel label chunks and stage rendered directory entries in one
  private temporary file before publication. Large directory batches now
  need temporary disk space in exchange for lower memory use.
- Speed up scanning of black-and-white images by packing binary pixels
  directly and reusing identical rows. Gray images retain adaptive
  thresholding and small images retain the global histogram path.
- Read packed matrix rows directly when locating finder patterns. Count
  runs from bit transitions without allocating a copy of each row.
- Parse GS1 Digital Link lot and serial values into bounded inline storage,
  including escaped values. Format the entire URI in a single write.

### Dependencies and release tooling

- Update the optional Tokio runtime to 1.55.0. Refresh the locked image
  dependencies `pxfm` 0.2.4, `zune-core` 0.5.6 and `zune-jpeg` 0.5.19
  in the workspace and fuzz targets.
- Update `cc`, `libc`, `rustix` and the Windows bindings selected by
  `rustix`. Include the corresponding dependency audit records.
- Refresh the GitHub Actions used for tool installation, CodeQL, trusted
  publishing and release uploads. Pin the CI tools and Cosign 3.1.7.
  Include this changelog entry in the GitHub release.

### Notes

- The GS1 check covers the documented retail URI subset offline. It does
  not verify product registration or certify printed labels.
- Batch checks validate individual labels. Grid dimensions and destination
  access are checked during generation. A directory write failure may
  leave earlier files in place after they have been updated.

## [2.3.1] - 2026-12-26

### Fixed

- Honor `micro(true)` when a builder forces an encoding mode. Select the
  smallest compatible Micro QR or report an error. An explicit version
  still takes precedence.
- Reject a file destination placed before `decode` or `validate` instead
  of silently writing decoded data to stdout. To save a payload, use
  `decode IMAGE --output FILE`.

## [2.3.0] - 2026-12-20

### Added

- Add the standalone `qrink` command alongside `qrencodes`. Both support
  exact byte input from a file or pipe, automatic Micro QR selection for
  text and batches, and JSON output for symbol metadata.
- Include both binaries in the Linux release archive and support publishing
  `qrink` after its initial crates.io setup.

### Changed

- Publish tagged releases through `release.yml` with crates.io Trusted
  Publishing. Resume from indexed versions after rate limits and wait
  60 seconds between successful uploads.
- Bound single-symbol stdin reads while retaining text line-ending handling.

## [2.2.4] - 2026-12-20

### Changed

- Score normal QR runs and finder patterns in groups of up to 64 lines
  and retain winning mask colors. Interleave error correction blocks
  directly into the output buffers.
- Skip impossible version tiers and select the version before writing
  forced-mode and GS1 payloads. Bound Structured Append work per symbol.
- Replicate scanlines for scaled images and PNG contact sheets. The new
  `Canvas::draw_module_row` method defaults to drawing one rectangle per
  dark module, preserving the drawing order for existing custom canvases.
- Share ZIP header writing between the CLI and batch API. Preserve their
  respective file-name flags and reject excess entries before writing them.

### Fixed

- Reject invalid versions, missing table rows and out-of-range batch
  index widths in fallible APIs. Handle incomplete canvases and empty
  Micro QR data without arithmetic underflow.
- Preserve the bitstream after an invalid ECI or failed segment sequence.
  Invalid segment offsets return `QrError::InvalidSegmentRange`.
- Track the final four data bits in Micro QR M1 and M3 and reject excess
  bits. Repeated termination preserves the original payload length.
- Render the same module slice that passed source validation.

### Tests

- Add scalar score comparisons across all normal versions, boundary and
  output regressions, configurable concurrent load tests and Criterion
  coverage for encoding, image scaling, ZIP batches and grayscale decoding.

### Maintenance

- Limit the test image codecs to PNG and JPEG, removing the unused AVIF
  dependency chain that pulled in the unmaintained `paste` crate
  ([RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)).
  The supported runtime formats are unchanged.
- Update `serde` to 1.0.230 and `tokio` to 1.54.2. Refresh the workspace
  and fuzz lockfiles and record the corresponding dependency audits.
- Update the optional `zlib-rs` backend from 0.6.8 to 0.6.10 in the
  workspace lockfile.

## [2.2.3] - 2026-12-08

### Security

- Require `serde_json` 1.0.157 for JSON template and CLI builds. This release
  includes the upstream fixes for [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html)
  and [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html).

### Maintenance

- Refresh workspace and fuzz dependencies, record source audits for the
  workspace upgrades, and update `taiki-e/install-action` to v2.90.16.
- Keep the optional `zlib-rs` backend locked to 0.6.8 pending a release
  with the upstream decompression fix.

## [2.2.2] - 2026-12-03

### Fixed

- Honor `--invert` in all four Unicode CLI modes so light-on-dark terminals
  can display dark modules with a light quiet zone. [#42](https://github.com/houseme/qrcode-rs/issues/42)
- Correct `dense3x2` sextant glyphs and emit standard half and full blocks
  for the corresponding masks.

### Maintenance

- Replace the yanked `pin-project-lite` release with `0.2.19` and refresh
  `anstyle` to `1.0.15` and `image-webp` to `0.2.5` with versioned source audits.
- Defer the optional `zlib-rs` lockfile update until the upstream fixes ship.

## [2.2.1] - 2026-12-02

### Maintenance

- Refresh compatible dependency requirements and the lockfile, including
  `proptest` 1.12, `serde_json` 1.0.154, and `tokio` 1.54.1. Run the locked
  workspace compatibility checks on stable Rust instead of pinning CI to 1.88.
- Add versioned source audits for the refreshed dependency graph without
  introducing cargo-vet exemptions; `cargo vet` passes on the updated lockfile.
- Keep the facade's batch-render test compiling with `--no-default-features`.
- Extend scanner fuzz coverage and verify packaged binary contents in CI.
- Update the release workflow dependencies and keep detached Sigstore
  signatures and certificates available for release verification.

## [2.2.0] - 2026-10-05

### Changed

- Maintain a private QR-only engine derived from rxing 0.9.3, with reviewed
  source provenance and bundled Apache licensing. Preserve the historical
  scanner feature names while using a project-owned `BackendError` for the
  new 2.2 API; existing rqrr APIs remain unchanged.
- Remove the scanner's unused clock, platform-binding and text-processing
  dependency closure. Keep deployment policy unchanged; regex-automata is
  again development-only under its existing baseline criterion.
- Move decoded payload storage after all metadata checks, and remove unused
  luma mutations, row/column caches and result-point allocations.
- Record published-source `safe-to-deploy` audits for 14 decoder dependency
  versions and remove four superseded development exemptions. Resolve the
  remaining deployment gaps through the reviewed runtime graph reduction,
  without certifying unresolved upstream APIs, adding temporary exemptions
  or weakening existing criteria.
- Read release versions from the verified tag/workspace pair, require the
  existing dependency-policy checks before publishing, and build signed
  release assets only after the same commit has passed and published.
- Verify the minimal dependency graph against workspace package identities
  instead of searching for registry annotations absent from cargo tree.

- Omit `rust-version` from the facade and split-crate manifests while continuing
  to check the locked workspace with Rust 1.88 in CI.
- Reuse parsed segments during automatic encoding and skip dynamic-programming
  allocations for empty or single-segment payloads while preserving the
  optimal merge plan.
- Fill image rectangles through contiguous channel rows and update converted
  gradient images in place, removing per-pixel coordinate work and an extra
  RGBA image copy.
- Borrow unfolded vCard lines until continuation text requires ownership,
  avoiding copies of ignored properties and temporary uppercase keys.
- Parse WiFi fields as borrowed slices and compare authentication modes
  without allocating uppercase strings, preserving escaping and
  duplicate-field behavior.
- Borrow Stored ZIP payloads instead of allocating an intermediate copy.
- Buffer ZIP file writes and render sequential JSON ZIP entries one at a time
  rather than retaining every rendered output.
- Update Tokio to 1.53.2 and cc to 1.6.0, and set the serde_json
  and proptest minimum versions to the already locked 1.0.151 and 1.11.0
  releases.
- Reuse a single Reed-Solomon scratch buffer and write error-correction bytes
  directly into the final interleaved output instead of allocating vectors for
  every block.
- Use exact linear-time mode/residue candidate buckets for larger parser
  segment sets, preserving bit count, segment count, and rightmost-start ties;
  retain the original optimizer for small or unusual coordinate inputs.
- Render parallel ZIP batches in ordered chunks of at most 64 records,
  releasing rendered payloads after each chunk while preserving global names,
  ordered errors, and atomic output replacement.
- Use a constant IEEE CRC-32 lookup table for library and CLI ZIP packaging,
  retaining the existing ZIP checksum format.
- Score mask candidates directly in one byte buffer with statically dispatched
  mask functions, then materialize only the winning canvas while preserving
  module state and mask ties.
- Reuse the first row when drawing wider multi-row RGB rectangles, without
  allocations, while retaining the existing grayscale, RGBA, tiny-rectangle
  and single-row paths.
- Reuse parsed segments during Structured Append encoding and reassemble
  symbols through fixed position slots with one exact output-capacity
  reservation.
- Preserve centering, quiet zones, non-square modules and RGBA replacement
  semantics; keep the existing pre-rendered image-grid API and its separate
  pixel-buffer limit.
- Consume ZIP lines, CSV, JSONL and JSON inputs incrementally; use concrete
  buffered JSON readers and retain at most 64 input records and rendered
  outputs in the parallel path.
- Stream PNG-grid inputs into compact QR symbols and render one final canvas
  rather than collecting input strings and individual raster tiles.
- Use a periodic 512-byte finite-field exponent table for Reed-Solomon
  correction, removing modulo from coefficient lookups while preserving
  error-correction bytes; add same-binary modulo benchmark controls.
- Render JPEG sources directly as RGB8, avoiding a full RGBA-to-RGB image
  conversion; count three bytes per pixel against the existing image-buffer
  budget.
- Release sequential JSON directory inputs and successfully published parallel
  outputs as they are consumed, retaining global parallel scheduling and
  existing validation, error and publication ordering.
- Pack byte-mode payloads directly at a fixed bit offset, using a contiguous
  copy for aligned data and adjacent-byte shifts for unaligned data; preserve
  headers, errors and metadata, and add isolated scalar benchmark controls.
- Pre-encode the four ANSI foreground/background color sequences into fixed
  stack buffers and reuse them while preserving color deduplication, odd-row
  padding, resets and exact output bytes.
- Serialize plain-text canvases by contiguous rows, removing per-pixel modulo
  while preserving custom Element callback order, UTF-8 output and newline
  positions.
- Fill multi-pixel Unicode rectangles by contiguous rows while preserving the
  original single-pixel path, inverted colors, packed glyphs and empty-canvas
  behavior.
- Borrow the existing module grid for plugin rendering without postprocessors,
  retaining geometry checks and the existing error order; keep a mutable copy
  whenever postprocessors are registered.
- Reserve SVG and HTML attribute output using only valid attribute names and
  their escaped UTF-8 values, avoiding oversized reservations for ignored
  attributes and growth during escaping.
- Use a shared portable slicing-by-eight IEEE CRC-32 implementation for larger
  ZIP payloads, retaining the scalar path below 256 bytes, all tail bytes and
  the existing archive format.
- Cache vertical gradient colors lazily within each image row, preserving
  pixel selection and interpolation arithmetic without new allocations; keep
  single-column and other gradient directions on their existing paths.
- Compute functional-module counts from exact pattern geometry during
  analysis, retaining the original scan for noncanonical legacy geometry and
  leaving dark-module ratios unchanged.
- Reject inputs beyond the conservative QR upper bound before parsing, skip
  clocks without a timeout, and check selected module dimensions before
  Reed-Solomon and masking when no timeout is enabled; preserve timed error
  priorities.
- Reuse formatted PDF foreground commands from the second rectangle flush
  onward, retaining the original first-flush path and avoiding a prefix
  allocation for empty or single-rectangle output.
- Use ordered table searches for GS1 application identifiers and avoid
  redundant prefix checks while preserving longest matches, measure families,
  descriptions and tolerant field parsing.
- Cache horizontal gradient colors for eligible images using at most 64 KiB of
  requested storage, with allocation failure and ineligible dimensions falling
  back to the existing pixel path.
- Reuse diagonal gradient row coordinates without additional allocations,
  preserving interpolation order, pixel selection and single-axis fallback
  behavior.
- Document and regression-test the opaque white logo backplate, including
  transparent logos and preservation of QR alpha outside the overlay region.
- Run all-feature tests for every workspace member and check the facade
  separately with no default features, including serde/template-json and Rust
  1.88 compatibility, avoiding CLI feature unification in the no_std checks.
- Share one feature-gated CLI and atomic-output implementation between the
  facade and standalone binaries, removing duplicated source and dependency
  declarations while preserving arguments, output, exit codes and
  independently packaged entry points.
- Classify HTML colors once per canvas and copy unescaped values directly into
  table and Grid cells, preserving exact escaping and output budgets without
  cached color buffers; format Grid width directly into the reserved output.
- Consume the owned resized logo during RGBA8 conversion, eliminating its
  extra buffer clone for RGBA8 logos while retaining the existing conversion
  and compositing behavior.
- Exercise the core crate separately with no default features and with std,
  replacing the duplicate empty-default test profile.
- Advance all workspace packages to 2.2.0 for the new decoder API and feature,
  since the published 2.1.1 packages cannot supply the new feature.
- Bound encoded image reads, pixel and buffer sizes, aggregate decoded results
  and serialized output, and complete scan/assembly/format validation before
  stdout or atomic file publication.
- Run the full QR scanner as an isolated split-crate feature and run real
  Normal/Micro/Structured Append image fixtures without facade default
  features.

### Fixed

- Decode FNC1 percent escapes with linear in-place compaction for both header
  positions, retaining raw ECI, binary and Structured Append payloads.
- Advance finder pixel prefixes monotonically for rejected ratio matches,
  bound grouping rings to existing bins, and check sampling coordinates and
  finite geometry before offset arithmetic or pixel reads.
- Enforce the finder-pattern budget during discovery and stop at the first
  excess accepted pattern, preserving the existing scan and sampling behavior.
  Limit errors report the observed count as a lower bound instead of implying
  that the remaining image has been scanned.
- Select Micro QR versions that support payload modes, reject unsupported
  error correction consistently, report exact encoding-mode iterator lengths,
  and validate direct mode input before changing the bit stream.
- Use full u32 mask penalties for scalar and accelerated scoring and candidate
  selection, preventing large-version overflow; preserve public u16 score
  types with saturation only at the return boundary.
- Parse hexadecimal colors without UTF-8 boundary panics; make fallible
  renderer builders report empty sources and overflowing dimensions, and apply
  template module dimensions consistently.
- Correct RGB and CMYK EPS rectangle coordinates and bound vector-stream
  preallocation independently of oversized pixel dimensions.
- Fill PDF light modules and quiet zones with the configured RGB or CMYK
  background before drawing dark rectangles.
- Reject invalid Structured Append numeric values, unsupported modes, and
  non-normal versions instead of returning partial payloads; enforce
  two-dimensional GrayPixels coordinate bounds.
- Escape and decode vCard TEXT values, preserve escaped structured separators,
  and read only the first card while retaining incomplete-card tolerance and
  raw URL/address accessors.
- Preserve inherited, explicitly cleared, and set module sizes through
  template JSON round trips while retaining the existing binary serde field
  and nested-option layout.
- Bound PNG contact-sheet dimensions and allocation size, mark ZIP entry names
  as UTF-8, and keep generated batch suffixes unique beyond usize::MAX.
- Write CLI ZIP batches to a temporary file and replace the destination only
  after successful finalization, preserving existing output and same-path
  input on errors; apply PNG budgets to the complete contact sheet.
- Reject incomplete or oversized padded codeword data before slicing or
  allocation, with InvalidDataLength carrying expected and actual byte counts
  and existing error-variant serialization order preserved.
- Parse CSV records consistently across sequential and parallel batch paths,
  supporting quoted LF/CRLF line endings and escaped quotes while rejecting
  malformed quoting with the record start line.
- Reject oversized text, Unicode, ANSI, HTML, and image allocations before
  construction, including UTF-8 and escaped-attribute output sizes, and
  propagate PNG budget failures through CLI errors.
- Track text capacities accurately when repainting pixels and handle empty
  Unicode/ANSI canvases without division by zero; image validation follows
  row-stride arithmetic on 32-bit targets.
- Retain libc 0.2.189 after reviewing MIPS64 and x32 ABI regressions in
  0.2.190; record reviewed cc/Tokio delta audits and check the committed
  cargo-vet store with --locked.
- Reject empty or malformed grayscale views before rqrr image preparation
  instead of panicking inside the decoder.
- Report Structured Append capacity overflow after preserving the existing
  metadata and duplicate-position error priorities.
- Prioritize pending earlier encoding errors over later input errors, and
  validate complete JSON input before publishing an archive.
- Replace regular CLI single, directory-entry, ZIP and grid outputs only after
  successful writes and flushes; preserve existing permissions and clean
  failed temporary files.
- Reject read-only, symlink and special final destinations, and avoid
  temporary-name case aliases on case-insensitive filesystems while preserving
  stdout behavior.
- Propagate image backend resource-limit errors through high-level rendering
  and PNG/JPEG helpers instead of panicking.
- Return empty QR images in RGBA8 form before resizing and compositing a logo,
  preserving zero-axis dimensions without out-of-bounds pixel access.
- Handle quoted tag delimiters and self-closing roots when injecting SVG/HTML
  attributes, and insert SVG animation styles inside expanded self-closing
  roots.
- Read quoted vCard URI parameters and grouped contact properties without
  mistaking parameter colons for value separators; skip unused structured-name
  fallback allocation after FN.
- Make checked zero-bit writes with a zero value leave the bit stream and
  metadata unchanged instead of inserting a zero byte into an aligned stream;
  continue rejecting nonzero values.
- Reject nonzero truncated mode prefixes at natural Structured Append EOF and
  Kanji values mapping outside the encoder's supported ranges, while accepting
  zero shortened terminators and preserving full-terminator padding tolerance.
- Reject out-of-range two-dimensional module coordinates before indexing or
  mutation, and enforce reported row heights with checked row arithmetic while
  retaining rectangular grids and metadata contracts.
- Count UTF-8 module and quiet-zone bytes in plain-text plugin output, check
  platform and shared buffer limits before allocation, and return RenderFailed
  for output-budget or reservation failures.
- Skip comments, declarations and raw-text regions when locating SVG/HTML
  injection targets, respect tag-name boundaries, and preserve root QName
  namespaces for SVG animation styles.
- Classify both version-information regions as functional modules for normal
  versions 7 through 40, correcting analysis counts by 36 modules without
  changing encoded matrices.
- Prefix accepted bare hexadecimal CLI colors with # for SVG and HTML output,
  preserving existing prefixed spelling, inversion and other render formats.
- Serialize rgba_to_css and Srgba::to_css alpha as a normalized number from 0
  to 1, restoring byte-alpha transparency while preserving RGB channels and
  hexadecimal output.
- Normalize RGB and CMYK components at PDF/EPS canvas boundaries: render NaN
  as zero and clip out-of-range values, preserving in-range finite values and
  signed zero.
- Calculate Bits::reserve byte increments from the unused space in the current
  byte, rounding up without integer overflow so reserved writes do not grow
  the buffer again.
- Treat BrokenPipe from CLI stdout writes and flushes as successful reader
  termination, including validation output, while preserving render,
  validation and regular-file errors.
- Reject TEXT or --batch combined with validate before image I/O, retaining
  the existing TEXT/--batch conflict priority in both CLI entry points.
- Include the affected path and operation in CLI file-open, image-read/decode,
  atomic output and ZIP creation/finalization errors while preserving the
  original error source.
- Protocol-quote non-empty ASCII hex-looking Wi-Fi SSIDs and remove one
  syntactic quote pair before unescaping parsed SSIDs/passwords, preserving
  escaped literal quotes and existing raw hex password encoding.
- Borrow only the logical pixel prefix of valid GrayImage buffers with excess
  backing storage, and expose into_data to transfer decoded payloads without a
  buffer copy.

### Added

- Add a bounded grayscale scanner fuzz target to smoke and scheduled checks,
  and reuse CLI image contracts against independently rebuilt crate binaries.
- Add focused benchmarks for automatic Micro QR encoding across numeric,
  alphanumeric, byte, Kanji, and mixed payloads.
- Add single-segment and alternating-mode segmentation and automatic-encoding
  benchmarks.
- Add isolated Reed-Solomon remainder and codeword-construction benchmarks
  across normal and Micro QR variants.
- Add near-limit alternating-mode optimization and rejected-payload
  benchmarks, with the original dynamic program retained as a correctness
  oracle.
- Add Stored ZIP packaging benchmarks for small, 32 KiB, and 1 MiB payloads.
- Add a backward-compatible Canvas dimension-validation hook and a shared 256
  MiB estimate budget for built-in buffered renderers.
- Add isolated grayscale/RGB/RGBA rectangle benchmarks and bitwise
  floating-point drawing regressions.
- Add GrayPixels::try_new, try_get and GrayPixelsError for checked dimensions,
  exact grayscale buffer lengths and optional pixel access.
- Add direct and template-styled PNG grid methods on BatchOutput<QrCode>,
  drawing symbols into one final canvas with the shared 256 MiB budget and no
  retained tile images.
- Add QrCode::try_from_serializable and QrCodeDataError to check supported
  version/correction combinations and exact matrix shape without cloning;
  preserve the trusted constructor and existing serde layout.
- Add BatchOutput byte-entry write_zip/write_zip_with helpers for caller-owned
  outputs, avoiding a complete archive buffer and redundant central-directory
  name copies while preserving ZIP bytes and compression options.
- Add BatchRender::try_build for ordered named outputs with geometry and
  backend-budget errors, preserving the existing build method and supporting
  no_std with alloc.
- Add QrBatchBuilder::render_zip/render_zip_with and BatchZipError to encode,
  render and package lazy inputs one at a time, retaining only the current
  payload and ZIP metadata with caller-controlled flushing and publication.
- Expose HTML GridColor through the standard renderer builder with the
  existing geometry, color escaping and output-budget checks.
- Add an optional pure Rust Normal/Micro image scanner with checked
  per-candidate results, raw bytes and Structured Append metadata; normalize
  Micro half-codewords before error correction to retain the full correction
  budget.
- Reassemble explicitly selected scanned Structured Append fragments through
  one borrowed validation pipeline, retaining metadata error ordering and
  checking payload XOR without cloning fragment buffers.
- Add decode for multiple Normal/Micro/Structured Append images with strict
  UTF-8 text, compact JSON, byte-exact raw output, explicit assembly and
  partial-candidate reporting; validate shares the same bounded image-loading
  and scanning path.

## [2.1.1] - 2026-09-16

### Added

- Added the focused `qrcode-image` backend crate and the split `qrcode-cli`
  (`qrencodes`) workspace package used by release assets and workspace builds.
- Added the shared `Builder` implementation for borrowed renderers and plugin
  registry metadata queries (`plugin_names` / `plugin_version`).
- Added the `deterministic` feature with `QrCode::new_deterministic` as an
  explicit construction entry point for audit-sensitive callers.
- Added `Info::mask_pattern()`, `Info::mask_penalty_score()`, and core
  `Canvas::apply_best_mask_with_pattern()` / `apply_best_mask_with_score()` so
  callers can inspect the selected QR mask when the encoder records it.
- Added `EncodingModes`, `Info::encoding_modes()`,
  `Info::remaining_capacity()` / `remaining_capacity_bits()`, and
  encoding-time metadata retention for generated `QrCode` values.
- Added `ResourceLimits::encoding_timeout` with a
  `with_encoding_timeout_millis()` helper and coarse synchronous timeout checks
  when the facade is built with `std`.
- Added the optional `parallel` feature with ordered `QrCode::par_batch`
  encoding, `QrCode::batch_render` and `QrCode::batch_builder` for stable named
  in-memory batch outputs, template inheritance patches, CSV/JSON/JSONL CLI
  batch input, parallel CLI batch rendering, library/CLI ZIP batch packaging,
  library/CLI PNG contact sheet batch packaging, optional DEFLATE ZIP
  compression through `batch-zip-deflate`, and the `qrencodes validate` decode
  check.
- Added `template-json` helpers for loading/exporting `QrTemplate` and
  `QrTemplatePatch` values without making JSON part of the default dependency
  profile.

### Changed

- Centralized external workspace dependency versions and feature policy in the
  root `Cargo.toml`, with member crates inheriting shared declarations via
  `workspace = true`.

### Fixed

- Corrected Structured Append symbol-sequence encoding and parsing to use the
  ISO/IEC 18004 zero-based position and `total - 1` nibbles, with updated
  round-trip tests for the 16-symbol boundary.
- Escaped SVG and HTML renderer color/attribute values, skipped invalid
  injected attribute names, and fixed SVG animation style insertion so it lands
  inside the root `<svg>` element rather than after the XML declaration.
- Added fallible renderer output-size checks and bounded `qrencodes` PNG
  dimensions, while making CLI color validation consistent for SVG/HTML output.
- Added CI coverage for `cargo test --all-features` and the split
  `qrcode-cli` test suite so feature-gated tests are exercised.
- Hardened plugin module-grid dimension checks and plain-text renderer
  configuration/output arithmetic against malformed or overflowing input.
- Replaced parser-segment mode optimization with a dynamic-programming merge
  plan, avoiding local greedy merges that produce a larger final bit stream.
- Reduced intermediate allocations in common renderer hot paths, including
  quiet-zone drawing, Unicode/ANSI text output, and PDF content streams.
- Expanded rendering benchmarks to cover Unicode, ANSI, HTML, PIC, and PDF
  backends in addition to the existing string/SVG/image/EPS cases.
- Expanded property and differential coverage across arbitrary byte payloads,
  automatic version selection, fixed versions, error-correction levels, and
  forced encoding modes.

### Notes

- Long-running OSS-Fuzz/ClusterFuzz infrastructure and sanitizer campaigns
  remain follow-up work tracked for the v2.1 security plan; the repository CI
  continues to provide compile and short smoke coverage for the seven fuzz
  targets.

## [2.1.0] - 2026-09-07

### Added

- Resource limits for bounded input, version selection, and rendered module size.
- Additional image and Structured Append parser fuzz targets with fixed-seed
  security property coverage.
- Cargo deny/vet policy, minimal dependency checks, SBOM generation, and
  keyless release attestation workflows.
- Public security policy, audit summary, and contributor security guidance.

### Fixed

- Structured Append alphanumeric decoding now rejects invalid base-45 values
  instead of indexing beyond the reverse alphabet table.

### Notes

- Long-running fuzz campaigns, Miri/ASAN/UBSAN, OSS-Fuzz acceptance, and actual
  release signing remain separately evidenced release operations; bounded CI
  smoke and reproducible local checks are not substituted for those claims.

## [2.0.0] - 2026-07-15

### Added

- **Workspace split for the 2.0 API** — the facade now builds on publishable
  crates for core encoding (`qrcode-core`), shared rendering (`qrcode-render`),
  payload parsing (`qrcode-parse`), decoding contracts (`qrcode-decode`), and
  individual renderer backends (`qrcode-svg`, `qrcode-eps`, `qrcode-pic`,
  `qrcode-html`, `qrcode-pdf`).
- **Core abstraction layer** — `Encoder`, `Renderer`, `ModuleSource`,
  `ModuleStorage`, `ModuleView`, `QrCodeRef`, and `QrSymbol` provide stable
  extension points for renderers, plugins, and allocation-conscious code.
- **Plugin system** — `QrPlugin`, `PluginRegistry`, dynamic encoder/renderer
  factories, render post-processors, and facade helpers for applying registered
  plugins.
- **Typed 2.0 primitives** — const version helpers, typed encoding-mode
  wrappers, color-space conversion helpers, CMYK-oriented print output, and
  stricter cast/error plumbing.
- **Zero-copy and accelerated internals** — borrowed module views and
  benchmark-gated mask-scoring hooks reduce renderer coupling and keep
  performance-sensitive paths reusable across crates.
- **Builder, async, and streaming APIs** — the facade exposes the explicit
  builder path, Tokio-backed async rendering helpers, and bounded streaming
  generation for large input sets.
- **Release hardening** — CI now checks workspace feature combinations,
  release examples, package file lists, fuzz-target compilation, and
  publish-order packaging for the split crates.
- **1.x → 2.0 migration guide** (`MIGRATION-1.x-to-2.0.md`) with API mapping,
  recommended migration order, and compatibility-test commands.
- **`compat-1x` feature** — a transitional compatibility contract that keeps
  the 1.x facade constructors, render chain, indexing, and payload helpers
  covered while 2.0 internals move into split workspace crates.
- **`qrcode-compat` workspace crate** — local-only migration harness for the
  dedicated dependency-name path. The published migration path is
  `qrcode-rs = { version = "2.0", features = ["compat-1x"] }`.

### Changed

- The facade crate version is now `2.0.0`, and every publishable split crate is
  versioned `2.0.0` for the first workspace release so dependency constraints
  are simple and consistent.
- Renderer, parser, decoder, and backend internals are now explicit crate
  boundaries while the application-facing `qrcode-rs` facade remains the
  recommended default dependency.

### Notes / deferred

- `compat-1x` is intended as a migration bridge, not the long-term 2.0 style.
  New code should prefer `QrCode::builder`, `module_view`, streaming APIs, and
  direct split-crate dependencies where narrower layering is useful.
- `qrcode-compat` remains `publish = false`; publish the facade plus split
  crates, and use `compat-1x` on `qrcode-rs` for crates.io migrations.

## [1.6.0] - 2026-07-14

### Added

- **Structured Append bit-stream parser** (`qrcode_rs::decode::sa_parse`) — the
  pure-core, decoder-agnostic decode counterpart to
  `StructuredAppend::encode`. `parse_sa_datastream(bits, version)` reads the
  20-bit Structured Append header (mode `0011`, the symbol-sequence indicator,
  the parity byte) and decodes the Numeric / Alphanumeric / Byte / Kanji
  segments, returning `SaSymbolData { position, total, parity, data }`. Feed it
  the bytes any decoder recovers, then
  [`reassemble`](crate::structured_append::reassemble) the symbols.
- `SaError::NotStructuredAppend` and `SaError::MalformedStream` (both
  `#[non_exhaustive]`, non-breaking).

### Fixed

- **`RqrrDecoder` EC-level mapping** — `rqrr` stores the raw QR
  format-information EC bits (`M=00, L=01, H=10, Q=11`), not a sequential
  index, so `RqrrDecoder::decode` was returning the wrong `EcLevel` on
  `DecodedQrCode` (e.g. an M-level symbol read back as L). Now correct, with a
  round-trip assertion in `tests/decode_roundtrip.rs`.

### Notes / deferred

- **`rqrr` cannot decode Structured Append data** — it reaches the `0011` mode
  and returns `UnknownDataType`. The pure-core parser recovers the data from a
  byte stream, but `rqrr`'s public API can't supply the corrected,
  correctly-oriented stream (it reads the crate's rendered symbols mirrored,
  and its `MirroredGrid` / `codestream_ecc` are private), so a full
  encode→render→decode round-trip isn't wired through the bundled decoder.
  `tests/sa_roundtrip.rs` instead asserts `rqrr` *recognizes* the symbols
  (`UnknownDataType`), proving they are well-formed. A native SA-aware decoder
  (image → grid → Reed-Solomon → modes) is deferred to v2.0.0.

## [1.5.0] - 2026-07-13

### Added

- **Structured Append** (`qrcode_rs::structured_append`) — full ISO/IEC 18004
  §7.4 support: split one payload across 2..=16 QR symbols. The
  `StructuredAppend` builder computes the 20-bit header — mode `0011`, an 8-bit
  symbol-sequence indicator (high nibble = position, low = total), and the XOR
  parity of the original message — and encodes each symbol at the smallest
  fitting version. `QrCode::structured_append(payload, symbols, ec)` is a thin
  convenience, and the symmetric, decoder-agnostic `reassemble(&[SaSymbol])`
  recombines decoded symbols (validating uniform total/parity and a complete
  position set).
- `Bits::push_structured_append_header(position, total, parity)` low-level
  primitive. A position/total of 16 wraps to nibble `0` (the only 4-bit
  encoding).
- `QrError::InvalidStructuredAppend { value }` (`#[non_exhaustive]`, with a
  `suggestion()`).
- `SaError` (`#[non_exhaustive]`, no_std + alloc compatible).
- `examples/structured_append.rs` rewritten as a real multi-symbol demo.

### Notes / deferred

- **rqrr cannot decode Structured Append symbols** — it matches data modes
  `0/1/2/4/7/8` and returns `UnknownDataType` for mode `3`. The v1.4.0-style
  encode→rqrr→decode round-trip is therefore not possible for Structured
  Append; verification is bit-level + structural + the split-rule↔`reassemble`
  symmetry, all pure-core. A future `quircs` adapter or native SA decoder
  would close the gap.
- Uniform-version mode (all symbols sharing one QR version) is deferred;
  v1.5.0 uses per-symbol auto-version (spec-compliant and more compact).

## [1.4.0] - 2026-07-12

### Added

- **Content parsers** (`qrcode_rs::parse`) — the symmetric decode-side of the
  `for_*` encoders, operating on caller-provided `&str`/`&[u8]` (encoding is
  one-way): `WifiConfig::parse` (+ `WifiSecurity`), `VCard::parse` (tolerant of
  vCard 2.1/3.0/4.0, line folding, and property params), and `Gs1Result::parse`
  with a curated GS1 application-identifier table including the `310n`–`369n`
  measure families. `for_wifi`/`for_vcard` now share their wire-format logic with
  the parsers, so encode↔parse round-trips by construction.
- **Decode bridge** (`qrcode_rs::decode`): a `QrDecoder` trait, `DecodedQrCode`,
  and `GrayPixels` (a borrowed grayscale view that keeps the trait decoupled from
  the `image` crate, preserving the zero-dependency core), plus an opt-in
  `rqrr`-backed adapter (`RqrrDecoder`, behind the `decode-rqrr` feature). The
  encode → render → decode round-trip is verified end-to-end in tests.
- `parse::ParseError` (`#[non_exhaustive]`, no_std + alloc compatible).

### Notes / deferred

- Data Matrix / Aztec encoders, the unified `Barcode` interface, and
  cross-format benchmarks are deferred (each DM/Aztec encoder is major
  algorithmic work; better as companion crates or later versions).
- The image preprocessor / `QrLocator` and a `quircs` adapter are deferred
  (image-intensive, and a second adapter — `rqrr` already validates the trait).

## [1.3.0] - 2026-07-02

### Added

- **`QrError::suggestion()`** — per-variant actionable fix hints (every current variant has one).
- **`QrCode::analyze() -> Analysis`** — diagnostic stats: dark ratio, functional-module count, and data-module count (computed from `colors()` / `is_functional()`; combine with `info()` for version/capacity).
- **`log` facade** (opt-in `log` feature, no_std-safe): `debug!`/`info!` records at the `QrCode::with_bits` encode chokepoint.

### Notes / deferred

- `tracing` spans, `metrics` counters, encode-trace replay, visual debug render, retention-dependent error fields, and test-utils (Mock renderer / `random_seed` — encoding is already deterministic) are deferred (observability sinks needing a consumer / image-heavy / need data retention).

## [1.2.0] - 2026-07-01

### Added

- **Batch encoding**: `QrCode::batch(inputs, ec_level) -> QrResult<Vec<QrCode>>` — encodes many inputs at once, short-circuiting on the first error (no new deps; ~32ms/1000 short codes).
- **Style templates**: `QrTemplate` (serde-derivable: dark/light hex colors, module size, quiet zone) with presets (`minimal`, `dark_mode`, `high_contrast`, `corporate`), applied via `Renderer::template` for `StyledPixel` backends.
- `render::StyledPixel` trait (`from_hex`) implemented for the image RGB/RGBA, EPS, PDF, and ANSI backends.
- `examples/batch_template.rs`.

### Notes / deferred

- Brand customization (logo / captions / color-scheme) and TOML/YAML template
  loading remain deferred. `par_batch`, library-level named batch rendering,
  JSON template helpers, CSV/JSON/JSONL batch data sources, ZIP/grid batch
  packaging, and in-code template inheritance are available in the Unreleased
  line.
- Templates don't cover the borrowing `svg`/`html` backends (their color borrows the input) — apply those colors manually.

## [1.1.0] - 2026-07-01

### Added

- **Serde serialization** (opt-in `serde` feature): `Serialize`/`Deserialize` on `Color`, `EcLevel`, `Version`, `Mode`, `QrError`, and `Info`, plus a `QrCodeData` wrapper with `QrCode::to_serializable()` / `from_serializable()`. JSON round-trip tested (`tests/serde.rs`).
- **`no_std` + `alloc` support**: a default-on `std` feature; with it disabled the library builds as `#![no_std]` + `alloc` (`cargo build --no-default-features --features svg`). The `image` and `cli` features imply `std`.

### Changed

- Library internals use `core::` / `alloc::` instead of `std::` throughout (no behavior change for std users).

### Notes / deferred

- WASM bindings, framework integrations (Axum/Actix/Rocket/Leptos/Yew), interop with other QR crates, and GBK/Big5 charsets are deferred (separate companion crates / external infra / algorithmic work).

## [1.0.0] - 2026-07-01

🎉 **First stable release.** The public API is now frozen; future breaking
changes will require a new major version.

### Stable-release work

- **API freeze & full documentation**: every public item is now documented, and
  `#![deny(missing_docs)]` is enforced at the crate root so the standard holds
  going forward. `cargo doc --all-features` is warning/error-free.
- **`Info` is `#[non_exhaustive]`** — metadata fields may grow in 1.x without a
  breaking change (`QrError` was already `#[non_exhaustive]`).
- **MSRV declared**: `rust-version = "1.85"` (edition 2024).
- **`CONTRIBUTING.md`** added: dev setup, feature flags, the quality bar,
  commit conventions, and the release flow.
- **Packaging verified**: `cargo package` is clean.

### Notes / deferred (maintainer / external infrastructure)

- Stabilization items needing external tooling or credentials remain the
  maintainer's responsibility: `cargo-tarpaulin` coverage reporting,
  `cargo-fuzz` / `cargo miri`, cross-platform/WASM CI, the actual
  `cargo publish` to crates.io, and the GitHub Release.
- No behavioral change versus 0.6.0; this release codifies API stability.

## [0.6.0] - 2026-07-01

### Added

- Criterion benchmark suite (`benches/encoding.rs`, `benches/rendering.rs`; dev-dependency only — the library stays zero-dependency). Encoding: short/medium/long payloads + v1/v10/v20/v30/v40; rendering: string/svg/image/eps
- `QrCode::colors() -> &[Color]` — zero-copy borrow of the module slice (complements `to_colors()` / `into_colors()`)
- `Color` is now `#[repr(u8)]` with explicit discriminants (`Light = 0`, `Dark = 1`) — deterministic 1-byte layout, FFI-friendly, makes `Color as u8` sound
- Compile-time guarantee (and docs) that `QrCode: Send + Sync`

### Changed (Performance)

- `ec::create_error_correction_code` allocates its buffer once (`Vec::with_capacity`) instead of `to_vec()` + `resize()` realloc — bench: `encode/long` ~6.06ms → ~5.68ms (~6%), no regression elsewhere
- EPS renderer preallocates its output buffer (was the only renderer that didn't) — bench: `render/eps` ~15.5µs → ~14.7µs

### Notes

- Deferred (external deps conflict with the lean default profile): `SmallVec`
  and `bumpalo` arena. `rayon` parallel support is available behind the
  Unreleased `parallel` feature.
- Deferred (breaking/complex): 1-bit-per-module storage, `unsafe new_unchecked`.
  Parser-boundary DP segmentation is available in the Unreleased line.
- Deferred (infra): CI bench regression detection, memory profiling, compile-time/monomorphization opts.

## [0.5.0] - 2026-07-01

### Added

- `QrCode::for_gs1(data)` — GS1 / FNC1-first-position convenience constructor (smallest fitting version, medium error correction)
- `QrCode::info() -> Info` metadata struct (version, ec_level, width, module_count, max_allowed_errors, data_capacity_bytes); backed by a new public `bits::data_capacity_bits(version, ec_level)`
- `QrCode::alt_text(data)` and `alt_text_custom(data, f)` — accessible alt-text generation (URL-aware: "linking to …" vs "containing: …")
- Builder `.force_mode(M)` (alias of `.encoding_mode(M)`) now works without a pinned version — auto-selects the smallest fitting version for the forced mode
- `render::svg::aria_label(svg, label)` and `render::html::aria_label(html, label)` — inject `role="img"` + `aria-label` for screen readers
- `render::html::inject_attributes(html, attrs)` — arbitrary attributes on the QR container (`<table>`/`<div>`)
- Examples: `encode_gs1`, `alt_text`, `accessible_svg`

### Fixed

- `render::svg::inject_attributes` now targets the `<svg>` root element instead of the `<?xml ?>` declaration (attributes were previously misplaced between the XML prolog and `<svg>`)

### Notes

- Deferred to later versions (need external decoder/scanner verification or a larger refactor): Structured Append (§1), custom Finder/Alignment patterns (§2), and full segment-boundary traces for encoding stats (§4.2). `Info` mask, encoding-mode, and remaining-capacity metadata are available in the Unreleased line.

## [0.4.0] - 2026-07-01

### Added

- `qrencodes` CLI: a full command-line generator behind the new opt-in `cli`
  feature (`clap`-based, zero-dependency library by default). Supports all
  output formats (`string`, `unicode`, `ansi`, `svg`, `png`, `eps`, `pic`,
  `html`, `pdf`), error-correction level, QR/Micro version, module size,
  quiet zone, `--dark`/`--light` colors, `--invert`, `--unicode-mode`, stdin
  input, and `--batch` (one QR per line)
- `QrCode::builder(data)` builder with `.ec_level()`, `.version()`, `.micro()`,
  `.encoding_mode()` and `.build()`, delegating to the existing encoders
- Convenience constructors: `QrCode::for_url`, `for_wifi`, `for_vcard`,
  `for_text`
- Module iterators: `QrCode::rows()` (yielding `Row`) and
  `QrCode::dark_modules()` (yielding `(x, y)` coordinates), zero-allocation
- `FromStr` implementations for `EcLevel`, `Version` (`1..=40`, `M1..M4`) and
  `Mode`, plus a public `EnumParseError` type
- New examples: `encode_kanji`, `encode_eci`, `encode_fnc1`, `custom_colors`,
  `error_handling`, `cli_tool`, `structured_append`
- `QrError` re-exported at the crate root

### Changed

- `QrError` is now `#[non_exhaustive]` and its variants carry structured,
  `Copy` context: `InvalidVersion { version, ec_level }`,
  `InvalidEciDesignator { value }`, `InvalidCharacter { position, byte }`.
  `Display` messages now include this context. (Variant shapes changed — a
  source-breaking change permitted at 0.x.)
- The `image` feature now enables the PNG codec (`image/png`) so that
  `encode_to_format(ImageFormat::Png)` and the CLI `-f png` actually work

### Fixed

- `render::colors` module doc example no longer requires the `svg` feature,
  so `cargo test --no-default-features` is clean

### Notes

- WASM playground is deferred to its scheduled version (v1.1.0); i18n error
  messages are deferred in favor of the enriched English `Display`. The
  `qrencodes validate` image decode check is available in the Unreleased line.

## [0.3.0] - 2026-06-11

### Added

- HTML table and CSS Grid renderer (`html` feature) with `Mode::Table` and `Mode::Grid` modes
- SVG `inject_attributes()` for adding custom attributes to the root `<svg>` element
- SVG `round_corners()` post-processing function for rounded module rendering
- SVG `animate()` post-processing function with `ScanLine`, `FadeIn`, `Pulse` presets
- `Dense2x2` Unicode renderer using quadrant block elements (U+2596–U+259F) for 2×2 pixel packing
- `Dense3x2` Unicode renderer using sextant characters (U+1FB00–U+1FB3F) for 3×2 pixel packing
- `Braille` Unicode renderer using Braille characters (U+2800–U+28FF) for 2×4 pixel packing
- ANSI TrueColor terminal renderer (`ansi` module) with 24-bit color and color-change optimization
- PDF vector renderer (`pdf` feature) with direct PDF generation, no external dependencies
- `render::colors` module with hex/RGB/RGBA/CSS color conversion utilities
- `Srgba` unified color type with hex/CSS/ANSI/EPS-PDF conversions and `lerp()` interpolation
- `overlay_logo()` function for embedding logos into QR code images (alpha-blended, auto-resized)
- `encode_to_format()` function for encoding QR images to JPEG, WebP, BMP, TIFF, GIF formats
- `apply_gradient_background()` function with vertical/horizontal/diagonal gradient support
- Smart sizing presets: `for_web()`, `for_print(dpi)`, `for_social(platform)` on Renderer builder

### Changed

- SVG path optimization: merged horizontally adjacent rectangles into single path segments

## [0.2.1] - 2026-06-11

### Changed

- Excluded roadmap files from version control (kept locally only)
- Version bump to 0.2.1

## [0.2.0] - 2026-06-11

### Added

- EPS (Encapsulated PostScript) renderer (`eps` feature)
- PIC (troff) renderer (`pic` feature)
- `QrCode::new_micro()` and `QrCode::micro_with_error_correction_level()` for automatic Micro QR encoding
- `bits::encode_auto_micro()` for automatic Micro QR version selection
- `const fn` annotations on `QrCode::version()`, `QrCode::error_correction_level()`, `QrCode::width()`, `Version::width()`, `Bits::new()`
- Module-level documentation for bits, canvas, ec, optimize, render modules
- `docs/index.md` project documentation page
- Boundary tests: v40 encoding, M4 encoding, empty input, data-too-long, ECI designators, all versions
- Integration test suite in `tests/` directory

### Fixed

- Micro QR Version 3/L half codeword encoding bug (absorbed from upstream PR #90)
- Panic in `Bits::push_terminator` when padding calculation underflows (absorbed from upstream PR #91)

### Changed

- SVG output optimized with path commands for smaller file size (absorbed from upstream PR #74)
- Replaced `Box<dyn Fn>` heap allocation with stack closure in `compute_finder_penalty_score`
- Updated `rustfmt.toml` edition to 2024
- CI matrix: nightly + stable only, removed MSRV constraint

### Removed

- Deprecated methods: `QrCode::to_vec()`, `QrCode::into_vec()`, `Canvas::to_bools()`, `Renderer::module_size()`, `Renderer::min_width()`, `Renderer::to_image()`
- `bench` feature and all benchmark code (incompatible with stable Rust)
- `rust-version` field from Cargo.toml
- `Cargo.lock` entry from `.gitignore`
