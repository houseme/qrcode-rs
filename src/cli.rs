//! Shared command line for `qrink` and `qrencodes`.

use std::borrow::Cow;
use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, IsTerminal, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;

mod atomic_output;
mod image_commands;

use atomic_output::AtomicOutputFile;
use image_commands::{DEFAULT_MAX_PIXELS, validate_image};

use crate::batch::{BatchEntry, BatchGridOptions, BatchOutput, BatchPackError, ZipBytesWriter, ZipCompression};
use crate::{Color, EcLevel, QrCode, QrSymbol, Version};
use clap::{Parser, Subcommand, ValueEnum};
use qrcode_render::{Pixel, ansi, colors, unicode};
use rayon::prelude::*;
use serde::Deserialize;

const MAX_PNG_SIDE: u64 = 65_535;
const MAX_PNG_PIXELS: u64 = 268_435_456;
const BATCH_CHUNK_SIZE: usize = 64;

fn cli_name() -> &'static str {
    if std::env::args_os().next().is_some_and(|arg| Path::new(&arg).file_stem() == Some("qrink".as_ref())) {
        "qrink"
    } else {
        "qrencodes"
    }
}

#[derive(Parser)]
#[command(name = cli_name(), version, about = "Generate, inspect, decode and validate QR codes")]
struct Cli {
    /// Text to encode. If omitted, reads from stdin (when piped or redirected).
    text: Option<String>,
    /// Encode exact bytes from FILE or stdin (-), including trailing newlines.
    #[arg(short, long, value_name = "FILE", conflicts_with_all = ["text", "batch"])]
    input: Option<PathBuf>,
    /// Choose the smallest Micro QR version for text or batch records.
    #[arg(long, conflicts_with_all = ["qr_version", "input"])]
    micro: bool,
    /// Write output to `<FILE>` instead of stdout ("-" means stdout).
    #[arg(short, long, value_name = "FILE")]
    output: Option<String>,
    /// Output format.
    #[arg(short, long, value_enum, default_value_t = Format::Unicode)]
    format: Format,
    /// Scan each final PNG or grid cell before writing (-f png only).
    #[arg(long)]
    verify: bool,
    /// Check each retail HTTPS link (GS1 fields 01, 10, 21 and 17) before Normal QR encoding.
    #[arg(long)]
    gs1_digital_link: bool,
    /// Error correction level: L, M, Q or H.
    #[arg(short = 'e', long, default_value = "M", value_parser = parse_ec_level)]
    ec_level: EcLevel,
    /// QR version (1-40) or Micro QR (M1-M4). Omit for automatic selection.
    #[arg(short = 'v', long = "qr-version", value_name = "VERSION", value_parser = parse_version)]
    qr_version: Option<Version>,
    /// Module size in pixels (raster formats only).
    #[arg(short, long, default_value_t = 10)]
    size: u32,
    /// Disable the quiet zone (it is included by default).
    #[arg(long)]
    no_quiet_zone: bool,
    /// Dark module color as a CSS hex string.
    #[arg(long, default_value = "#000000")]
    dark: String,
    /// Light module color as a CSS hex string.
    #[arg(long, default_value = "#ffffff")]
    light: String,
    /// Swap dark and light colors, or reverse glyph polarity for Unicode.
    #[arg(long)]
    invert: bool,
    /// Unicode renderer sub-mode.
    #[arg(long, value_enum, default_value_t = UnicodeMode::Dense1x2)]
    unicode_mode: UnicodeMode,
    /// Generate QR codes from non-empty records in `<FILE>` (`-` reads stdin).
    #[arg(long, value_name = "FILE")]
    batch: Option<PathBuf>,
    /// Check labels without publishing them. Write one JSON result per selected record to stdout.
    #[arg(long, requires = "batch", conflicts_with = "output")]
    batch_check: bool,
    /// Batch record format.
    #[arg(long, value_enum, default_value_t = BatchFormat::Lines)]
    batch_format: BatchFormat,
    /// 1-based CSV column to encode when `--batch-format csv` is used.
    #[arg(long, default_value_t = 1, value_parser = parse_positive_usize)]
    batch_column: usize,
    /// JSON object key to encode when `--batch-format json` or `jsonl` is used.
    #[arg(long, default_value = "text")]
    batch_key: String,
    /// Render batch records in parallel while preserving output file order.
    #[arg(long)]
    parallel: bool,
    /// Batch output packaging.
    #[arg(long, value_enum, default_value_t = BatchPack::Directory)]
    batch_pack: BatchPack,
    /// Number of columns for `--batch-pack grid` (`0` chooses automatically).
    #[arg(long, default_value_t = 0)]
    grid_columns: usize,
    /// Extra commands such as image validation/decoding.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum Format {
    /// Symbol metadata without the input payload or module matrix.
    Json,
    String,
    Unicode,
    Ansi,
    Svg,
    Png,
    Eps,
    Pic,
    Html,
    Pdf,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum UnicodeMode {
    #[value(name = "dense1x2")]
    Dense1x2,
    #[value(name = "dense2x2")]
    Dense2x2,
    #[value(name = "dense3x2")]
    Dense3x2,
    #[value(name = "braille")]
    Braille,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum BatchFormat {
    Lines,
    Csv,
    Json,
    Jsonl,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum BatchPack {
    Directory,
    Zip,
    Grid,
}

#[derive(Subcommand)]
enum Command {
    /// Decode and validate QR codes from an image file.
    Validate {
        /// Image file to decode.
        image: PathBuf,
        /// Require at least one decoded payload to equal this text.
        #[arg(long)]
        expect: Option<String>,
        /// Print decoded payload bytes as UTF-8 lossily.
        #[arg(long)]
        print_payload: bool,
    },
    /// Decode Normal, Micro, or Structured Append QR symbols from images.
    Decode {
        /// Input image files, scanned in argument order.
        #[arg(value_name = "IMAGE", required = true, num_args = 1..)]
        images: Vec<PathBuf>,
        /// Output representation; text requires valid UTF-8.
        #[arg(long, value_enum, default_value_t = image_commands::OutputFormat::Text)]
        format: image_commands::OutputFormat,
        /// Write output to a regular file ("-" means stdout).
        #[arg(long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// Return valid candidates while reporting failed candidates.
        #[arg(long)]
        allow_partial: bool,
        /// Reassemble complete Structured Append groups explicitly.
        #[arg(long)]
        assemble: bool,
        /// Scan inverted images.
        #[arg(long)]
        invert: bool,
        /// Maximum pixels per input image.
        #[arg(long, default_value_t = image_commands::DEFAULT_MAX_PIXELS, value_parser = image_commands::parse_max_pixels)]
        max_pixels: u64,
    },
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Validate { .. } => "validate",
            Self::Decode { .. } => "decode",
        }
    }
}

fn parse_ec_level(s: &str) -> Result<EcLevel, String> {
    EcLevel::from_str(s).map_err(|e| e.to_string())
}

fn parse_version(s: &str) -> Result<Version, String> {
    Version::from_str(s).map_err(|e| e.to_string())
}

fn parse_positive_usize(s: &str) -> Result<usize, String> {
    let value = s.parse::<usize>().map_err(|_| format!("invalid positive integer '{s}'"))?;
    if value == 0 {
        return Err("value must be greater than zero".to_owned());
    }
    Ok(value)
}

/// Runs the shared CLI from process arguments and returns its exit status.
pub fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug)]
struct FilePathError {
    operation: &'static str,
    path: PathBuf,
    source: Box<dyn Error>,
}

impl fmt::Display for FilePathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} '{}': {}", self.operation, self.path.display(), self.source)
    }
}

impl Error for FilePathError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}

fn path_error(operation: &'static str, path: &Path, source: impl Into<Box<dyn Error>>) -> Box<dyn Error> {
    Box::new(FilePathError { operation, path: path.to_owned(), source: source.into() })
}

fn run(mut cli: Cli) -> Result<(), Box<dyn Error>> {
    if cli.gs1_digital_link && (cli.micro || cli.qr_version.is_some_and(Version::is_micro) || cli.command.is_some()) {
        return Err("--gs1-digital-link requires Normal QR generation without validate or decode".into());
    }
    if cli.verify && (!matches!(cli.format, Format::Png) || cli.command.is_some()) {
        return Err("--verify requires PNG generation (-f png) without validate or decode".into());
    }
    if cli.batch_check && cli.batch_pack != BatchPack::Directory {
        return Err("--batch-check checks individual labels without ZIP or grid packaging".into());
    }
    if cli.batch.is_some() && cli.text.is_some() {
        return Err("--batch cannot be used together with TEXT".into());
    }
    if let Some(command) = &cli.command {
        let name = command.name();
        if cli.input.is_some() || cli.micro {
            return Err(format!("--input and --micro are encoding options and cannot be used with {name}").into());
        }
        if cli.text.is_some() {
            return Err(format!("TEXT cannot be used together with {name}").into());
        }
        if cli.batch.is_some() {
            return Err(format!("--batch cannot be used together with {name}").into());
        }
        // Never print decoded data when the caller requested a file.
        if cli.output.as_deref().is_some_and(|path| path != "-") {
            return Err(match command {
                Command::Decode { .. } => "place --output after decode to save the decoded payload",
                Command::Validate { .. } => "validate writes to stdout and does not support --output files",
            }
            .into());
        }
        return run_command(command);
    }
    if cli.batch.is_some() && cli.output.as_deref() == Some("-") {
        return Err("batch mode requires --output to name a directory or batch output file".into());
    }
    if cli.parallel && cli.batch.is_none() {
        return Err("--parallel requires --batch".into());
    }
    if matches!(cli.format, Format::Png) && cli.size == 0 {
        return Err("--size must be greater than zero for PNG output".into());
    }
    if cli.batch_pack == BatchPack::Grid && !matches!(cli.format, Format::Png) {
        return Err("--batch-pack grid requires --format png".into());
    }

    if cli.batch.is_some() {
        render_batch(&cli)?;
        return Ok(());
    }
    let data = match (cli.input.as_deref(), cli.text.take()) {
        (Some(path), _) => read_binary_input(path)?,
        (None, Some(text)) => text.into_bytes(),
        (None, None) => read_stdin()?.into_bytes(),
    };
    write_output(&cli, &render_one(data, &cli)?)
}

fn run_command(command: &Command) -> Result<(), Box<dyn Error>> {
    match command {
        Command::Validate { image, expect, print_payload } => validate_image(image, expect.as_deref(), *print_payload),
        Command::Decode { images, format, output, allow_partial, assemble, invert, max_pixels } => {
            image_commands::decode_images(
                images,
                image_commands::DecodeOptions {
                    format: *format,
                    output: output.as_deref(),
                    allow_partial: *allow_partial,
                    assemble: *assemble,
                    invert: *invert,
                    max_pixels: *max_pixels,
                },
            )
        }
    }
}

fn read_binary_input(path: &Path) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut data = Vec::new();
    // V40-L holds at most 2,953 bytes. Read one more to detect overflow.
    const MAX_BYTES: usize = 2953;
    let mut read = |reader: &mut dyn Read| reader.take(MAX_BYTES as u64 + 1).read_to_end(&mut data);
    if path == Path::new("-") {
        if std::io::stdin().is_terminal() {
            return Err("--input - requires piped data via stdin".into());
        }
        read(&mut std::io::stdin().lock())?;
    } else {
        let mut file = File::open(path).map_err(|e| path_error("open binary input", path, e))?;
        read(&mut file).map_err(|e| path_error("read binary input", path, e))?;
    }
    if data.len() > MAX_BYTES {
        return Err(crate::QrError::DataTooLong.into());
    }
    Ok(data)
}

#[derive(Debug)]
struct BatchRecord {
    // Physical starting line, or the original JSON item before filtering.
    source: usize,
    // Recoverable field errors can be reported in order by --batch-check.
    text: Result<String, String>,
}

impl BatchRecord {
    fn selected(source: usize, field: Result<Option<String>, Box<dyn Error>>) -> Option<Self> {
        field.transpose().map(|text| Self { source, text: text.map_err(|error| error.to_string()) })
    }
}

fn record_error(cli: &Cli, index: usize, source: usize, error: impl fmt::Display) -> Box<dyn Error> {
    let unit = if cli.batch_format == BatchFormat::Json { "JSON item" } else { "line" };
    format!("batch record {} ({unit} {source}): {error}", index + 1).into()
}

fn render_batch(cli: &Cli) -> Result<usize, Box<dyn Error>> {
    if cli.batch_check {
        return check_batch(cli);
    }
    let output = cli.output.as_deref().ok_or("batch mode requires --output <DIR|FILE>")?;
    match cli.batch_pack {
        BatchPack::Grid => render_batch_grid(cli, output),
        BatchPack::Zip => render_batch_zip(cli, output),
        BatchPack::Directory => render_directory(cli, Path::new(output)),
    }
}

// Retain only one ordered chunk of results. The consumer runs on the input
// thread so rayon scheduling cannot change diagnostics or publication order.
fn process_batch<T: Send>(
    cli: &Cli,
    process: impl Fn(String) -> Result<T, Box<dyn Error>> + Sync,
    mut emit: impl FnMut(usize, usize, Result<T, String>) -> Result<(), Box<dyn Error>>,
) -> Result<usize, Box<dyn Error>> {
    let mut index = 0;
    let work = |record: BatchRecord| {
        let result = record.text.and_then(|text| process(text).map_err(|err| err.to_string()));
        (record.source, result)
    };
    let mut publish = |(source, result)| {
        emit(index, source, result).map_err(|e| record_error(cli, index, source, e))?;
        index += 1;
        Ok(())
    };
    if !cli.parallel {
        return for_each_batch_payload(cli, |record| publish(work(record)));
    }
    // Use the largest possible version to limit concurrent raster buffers.
    let chunk_size = if cli.format == Format::Png && cli.batch_pack != BatchPack::Grid {
        let modules = cli.qr_version.map_or(if cli.micro { 17 } else { 177 }, |v| v.width() as u64);
        let side = (modules + 8) * u64::from(cli.size);
        let pixels = side.saturating_mul(side).max(1);
        (DEFAULT_MAX_PIXELS / pixels).clamp(1, BATCH_CHUNK_SIZE as u64) as usize
    } else {
        BATCH_CHUNK_SIZE
    };
    let mut pending = Vec::with_capacity(chunk_size);
    let mut flush = |chunk: &mut Vec<BatchRecord>| -> Result<(), Box<dyn Error>> {
        if chunk.is_empty() {
            return Ok(());
        }
        for result in chunk.par_drain(..).map(work).collect::<Vec<_>>() {
            publish(result)?;
        }
        Ok(())
    };
    // Legacy parallel directories give input errors priority over earlier
    // render errors. Other modes stop at the first error in record order.
    let parse_first =
        cli.batch_pack == BatchPack::Directory && !cli.batch_check && !cli.verify && !cli.gs1_digital_link;
    let mut deferred_error = None;
    let input = for_each_batch_payload(cli, |record| {
        if deferred_error.is_none() {
            pending.push(record);
            if pending.len() == chunk_size {
                match flush(&mut pending) {
                    Err(error) if parse_first => deferred_error = Some(error),
                    result => return result,
                }
            }
        }
        Ok(())
    });
    if parse_first && input.is_err() {
        return input;
    }
    if let Some(error) = deferred_error {
        return Err(error);
    }
    flush(&mut pending)?;
    input
}

fn check_batch(cli: &Cli) -> Result<usize, Box<dyn Error>> {
    use serde::ser::{SerializeMap, Serializer};
    let location = if cli.batch_format == BatchFormat::Json { "item" } else { "line" };
    let mut failures = 0;
    let mut stdout = BufWriter::new(std::io::stdout().lock());
    let checked = process_batch(
        cli,
        |text| render_one(text, cli).map(drop),
        |index, source, result| {
            let mut serializer = serde_json::Serializer::new(&mut stdout);
            let mut report = serializer.serialize_map(None)?;
            if let Err(message) = &result {
                failures += 1;
                report.serialize_entry("error", message)?;
            }
            report.serialize_entry("file", &batch_file_name(index, cli.format))?;
            report.serialize_entry(location, &source)?;
            report.serialize_entry("ok", &result.is_ok())?;
            report.serialize_entry("record", &(index + 1))?;
            report.end()?;
            writeln!(stdout)?;
            Ok(())
        },
    );
    stdout.flush()?;
    let count = checked?;
    if failures > 0 {
        return Err(format!("{failures} of {count} batch labels failed validation").into());
    }
    Ok(count)
}

fn render_directory(cli: &Cli, dir: &Path) -> Result<usize, Box<dyn Error>> {
    let sequential = !cli.parallel && !cli.verify && !cli.gs1_digital_link;
    if sequential && cli.batch_format != BatchFormat::Json {
        return process_batch(
            cli,
            |text| render_one(text, cli),
            |index, _, result| {
                let bytes = result?;
                write_label(dir, cli.format, index, |out| out.write_all(&bytes))
            },
        );
    }

    // The spool lives for one invocation. Store the location and length
    // next to each rendered label instead of retaining a per-label index.
    let file = atomic_output::staging_file().map_err(|e| format!("create batch staging file: {e}"))?;
    let mut spool = BufWriter::new(file);
    let mut stage = |source: usize, bytes: &[u8]| -> std::io::Result<()> {
        spool.write_all(&source.to_ne_bytes())?;
        spool.write_all(&bytes.len().to_ne_bytes())?;
        spool.write_all(bytes)
    };

    let mut render_error = None;
    let count = if sequential {
        // Unchecked sequential JSON publishes a successful prefix only
        // after the entire document has parsed, even on a later render error.
        let mut staged = 0;
        for_each_batch_payload(cli, |record| {
            if render_error.is_some() {
                return Ok(());
            }
            match render_one(record.text?, cli) {
                Ok(bytes) => {
                    stage(record.source, &bytes).map_err(|e| record_error(cli, staged, record.source, e))?;
                    staged += 1;
                }
                Err(error) => render_error = Some(record_error(cli, staged, record.source, error)),
            }
            Ok(())
        })?;
        staged
    } else {
        process_batch(
            cli,
            |text| render_one(text, cli),
            |_, source, result| stage(source, &result?).map_err(Into::into),
        )?
    };
    let mut file = spool.into_inner().map_err(|err| err.into_error())?;
    file.rewind()?;
    let mut reader = BufReader::new(file);
    for index in 0..count {
        let mut word = [0; size_of::<usize>()];
        reader.read_exact(&mut word)?;
        let source = usize::from_ne_bytes(word);
        reader.read_exact(&mut word)?;
        let len = usize::from_ne_bytes(word) as u64;
        write_label(dir, cli.format, index, |output| {
            let mut label = reader.by_ref().take(len);
            if std::io::copy(&mut label, output)? != len {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            Ok(())
        })
        .map_err(|e| record_error(cli, index, source, e))?;
    }
    match render_error {
        Some(error) => Err(error),
        None => Ok(count),
    }
}

fn render_batch_grid(cli: &Cli, output: &str) -> Result<usize, Box<dyn Error>> {
    let mut entries = Vec::new();
    let mut expected = Vec::new();
    let mut cell_pixels = 0;
    let limit = if cli.verify { DEFAULT_MAX_PIXELS } else { qrcode_render::MAX_BUFFER_BYTES as u64 / 4 };
    let count = process_batch(
        cli,
        |text| {
            let code = encode_symbol(text.as_bytes(), cli)?;
            let pixels = validate_png_size(&code, cli)?;
            Ok((code, pixels, text))
        },
        |index, source, result| {
            let (code, pixels, text) = result?;
            cell_pixels = cell_pixels.max(pixels);
            if (index + 1) as u64 > limit / cell_pixels {
                return Err("PNG grid dimensions exceed resource limits".into());
            }
            entries.push(BatchEntry::new("", code));
            if cli.verify {
                expected.push((source, text));
            }
            Ok(())
        },
    )?;
    if cli.verify {
        let columns = crate::batch::grid_columns(cli.grid_columns, count)?;
        let rows = count.div_ceil(columns);
        if columns.max(rows) as u64 > u64::from(image_commands::MAX_IMAGE_SIDE) / cell_pixels.isqrt() {
            return Err("PNG grid verification exceeds the side limit".into());
        }
        if columns.saturating_mul(rows) as u64 > limit / cell_pixels {
            return Err("PNG grid verification exceeds the pixel limit".into());
        }
    }
    let codes = BatchOutput::from_entries(entries);
    let bytes = encode_png_grid(&codes, cli)?;
    if cli.verify {
        image_commands::verify_grid(&bytes, &codes, &expected, cli)?;
    }
    atomic_output::write(Path::new(output), &bytes)
        .map_err(|error| path_error("write output file", Path::new(output), error))?;
    eprintln!("wrote {output}");
    Ok(count)
}

fn encode_symbol(data: &[u8], cli: &Cli) -> Result<QrCode, Box<dyn Error>> {
    if cli.gs1_digital_link {
        let uri = std::str::from_utf8(data).map_err(|_| "--gs1-digital-link requires a UTF-8 URI")?;
        crate::parse::gs1::DigitalLink::parse(uri).map_err(|error| format!("--gs1-digital-link: {error}"))?;
    }
    let mut builder = QrCode::builder(data).ec_level(cli.ec_level).micro(cli.micro);
    if cli.input.is_some() {
        builder = builder.force_mode(crate::Mode::Byte);
    }
    if let Some(version) = cli.qr_version {
        builder = builder.version(version);
    }
    Ok(builder.build()?)
}

fn render_batch_zip(cli: &Cli, output: &str) -> Result<usize, Box<dyn Error>> {
    let mut archive = create_zip(Path::new(output))?;
    let count = process_batch(
        cli,
        |text| render_one(text, cli),
        |index, _, result| {
            archive.write_file(Cow::Owned(batch_file_name(index, cli.format)), &result?, ZipCompression::Stored)?;
            Ok(())
        },
    )?;
    archive
        .finish()
        .and_then(|output| Ok(output.finish()?))
        .map_err(|error| path_error("finish ZIP output", Path::new(output), error))?;
    eprintln!("wrote {output}");
    Ok(count)
}

fn for_each_batch_payload(
    cli: &Cli,
    mut consume: impl FnMut(BatchRecord) -> Result<(), Box<dyn Error>>,
) -> Result<usize, Box<dyn Error>> {
    let mut emit = |record: BatchRecord| {
        if !cli.batch_check
            && let Err(error) = &record.text
        {
            let label = if cli.batch_format == BatchFormat::Json { "JSON item" } else { "batch line" };
            return Err(format!("{label} {}: {error}", record.source).into());
        }
        consume(record)
    };
    let path = cli.batch.as_deref().ok_or("missing --batch input")?;
    let input: Box<dyn Read> = if path == Path::new("-") {
        let stdin = std::io::stdin();
        if stdin.is_terminal() {
            return Err("batch input '-' requires piped data via stdin".into());
        }
        Box::new(stdin.lock())
    } else {
        Box::new(File::open(path).map_err(|e| path_error("open batch input", path, e))?)
    };
    // Keep buffering outside the trait object, including serde's single-byte reads.
    let mut source = BufReader::new(input);
    let count = if cli.batch_format == BatchFormat::Json {
        for_each_json_payload(source, &cli.batch_key, emit)?
    } else {
        let mut count = 0;
        let mut line_no = 0;
        let mut line = Vec::new();
        while let Some(record) = read_batch_payload(&mut source, &mut line, &mut line_no, cli)? {
            emit(record)?;
            count += 1;
        }
        count
    };
    if count == 0 {
        return Err("no non-empty input records found".into());
    }
    Ok(count)
}

fn read_stdin() -> Result<String, Box<dyn Error>> {
    if std::io::stdin().is_terminal() {
        return Err("no input: pass TEXT or pipe data via stdin".into());
    }
    // Allow one final CRLF and read one extra byte to detect overflow.
    let limit = qrcode_core::DEFAULT_MAX_DATA_LENGTH + 2;
    let mut bytes = Vec::new();
    std::io::stdin().lock().take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(crate::QrError::DataTooLong.into());
    }
    let mut buf = String::from_utf8(bytes)?;
    buf.truncate(without_line_end(&buf).len());
    Ok(buf)
}

fn read_batch_payload(
    source: &mut dyn BufRead,
    buffer: &mut Vec<u8>,
    line_no: &mut usize,
    cli: &Cli,
) -> Result<Option<BatchRecord>, Box<dyn Error>> {
    let mut parser = CsvRecordParser::default();
    let mut record_start = None;
    loop {
        buffer.clear();
        if source.read_until(b'\n', buffer).map_err(|err| format!("batch line {}: {err}", *line_no + 1))? == 0 {
            if let Some(start) = record_start {
                return Err(format!("batch line {start}: unterminated quoted CSV field").into());
            }
            return Ok(None);
        }
        *line_no += 1;
        let line = match std::str::from_utf8(buffer) {
            Ok(line) => line,
            Err(_) if cli.batch_format == BatchFormat::Csv => {
                let start = record_start.unwrap_or(*line_no);
                return Err(format!("batch line {start}: invalid UTF-8 in CSV record").into());
            }
            Err(_) => return Ok(Some(BatchRecord { source: *line_no, text: Err("invalid UTF-8".into()) })),
        };
        if record_start.is_none() && line.trim().is_empty() {
            continue;
        }
        let start = *record_start.get_or_insert(*line_no);
        let content = without_line_end(line);
        let field = match cli.batch_format {
            BatchFormat::Csv => {
                parser.push(content, cli.batch_column).map_err(|err| format!("batch line {start}: {err}"))?;
                if parser.state == CsvFieldState::Quoted {
                    // Preserve physical line endings inside a quoted field.
                    if parser.column + 1 == cli.batch_column {
                        parser.field.push_str(&line[content.len()..]);
                    }
                    continue;
                }
                std::mem::take(&mut parser).finish(cli.batch_column)
            }
            BatchFormat::Lines => Ok(Some(content.to_owned())),
            BatchFormat::Jsonl => serde_json::from_str(content)
                .map_err(Into::into)
                .and_then(|value| extract_json_payload(value, &cli.batch_key)),
            BatchFormat::Json => unreachable!("JSON uses the streaming document reader"),
        };
        if let Some(record) = BatchRecord::selected(start, field) {
            return Ok(Some(record));
        }
        record_start = None;
    }
}

fn without_line_end(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

#[cfg(test)]
fn extract_json_payloads(content: &str, json_key: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut inputs = Vec::new();
    for_each_json_payload(content.as_bytes(), json_key, |record| {
        inputs.push(record.text?);
        Ok(())
    })?;
    Ok(inputs)
}

fn for_each_json_payload<R: Read>(
    source: R,
    json_key: &str,
    mut consume: impl FnMut(BatchRecord) -> Result<(), Box<dyn Error>>,
) -> Result<usize, Box<dyn Error>> {
    let mut deserializer = serde_json::Deserializer::from_reader(source);
    let mut consume_error = None;
    let result = serde::Deserializer::deserialize_any(
        &mut deserializer,
        JsonPayloadVisitor { json_key, consume: &mut consume, consume_error: &mut consume_error, count: 0, item: 0 },
    );
    if let Some(error) = consume_error {
        return Err(error);
    }
    let count = result?;
    deserializer.end()?;
    Ok(count)
}

struct JsonPayloadVisitor<'a, F> {
    json_key: &'a str,
    consume: &'a mut F,
    consume_error: &'a mut Option<Box<dyn Error>>,
    count: usize,
    item: usize,
}

impl<F: FnMut(BatchRecord) -> Result<(), Box<dyn Error>>> JsonPayloadVisitor<'_, F> {
    fn emit<E: serde::de::Error>(&mut self, value: serde_json::Value) -> Result<(), E> {
        self.item += 1;
        let Some(record) = BatchRecord::selected(self.item, extract_json_payload(value, self.json_key)) else {
            return Ok(());
        };
        if let Err(error) = (self.consume)(record) {
            let message = error.to_string();
            *self.consume_error = Some(error);
            return Err(E::custom(message));
        }
        self.count += 1;
        Ok(())
    }
}

impl<'de, F: FnMut(BatchRecord) -> Result<(), Box<dyn Error>>> serde::de::Visitor<'de> for JsonPayloadVisitor<'_, F> {
    type Value = usize;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON array of strings or objects, or a single string or object")
    }

    fn visit_str<E: serde::de::Error>(mut self, value: &str) -> Result<Self::Value, E> {
        self.emit(serde_json::Value::String(value.to_owned()))?;
        Ok(self.count)
    }

    fn visit_string<E: serde::de::Error>(mut self, value: String) -> Result<Self::Value, E> {
        self.emit(serde_json::Value::String(value))?;
        Ok(self.count)
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(mut self, mut sequence: A) -> Result<Self::Value, A::Error> {
        while let Some(value) = sequence.next_element::<serde_json::Value>()? {
            self.emit(value)?;
        }
        Ok(self.count)
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(mut self, map: A) -> Result<Self::Value, A::Error> {
        let value = serde_json::Value::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
        self.emit(value)?;
        Ok(self.count)
    }
}

fn extract_json_payload(value: serde_json::Value, json_key: &str) -> Result<Option<String>, Box<dyn Error>> {
    let text = match value {
        serde_json::Value::String(text) => text,
        serde_json::Value::Object(mut object) => {
            let Some(field) = object.remove(json_key) else {
                return Ok(None);
            };
            let serde_json::Value::String(text) = field else {
                return Err(format!("JSON key '{json_key}' must be a string").into());
            };
            text
        }
        _ => return Err("JSON batch records must be strings or objects".into()),
    };
    if text.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(text))
}

#[derive(Default, PartialEq, Eq)]
enum CsvFieldState {
    #[default]
    Start,
    Unquoted,
    Quoted,
    AfterQuote,
}

#[derive(Default)]
struct CsvRecordParser {
    column: usize,
    field: String,
    state: CsvFieldState,
}

impl CsvRecordParser {
    // Validate every field, but retain only the requested column.
    fn push(&mut self, input: &str, selected: usize) -> Result<(), Box<dyn Error>> {
        use CsvFieldState::*;
        for ch in input.chars() {
            match (&self.state, ch) {
                (Start, '"') => {
                    self.state = Quoted;
                    continue;
                }
                (Start | Unquoted | AfterQuote, ',') => {
                    self.column += 1;
                    self.state = Start;
                    continue;
                }
                (Quoted, '"') => {
                    self.state = AfterQuote;
                    continue;
                }
                (AfterQuote, '"') => self.state = Quoted,
                (Quoted, _) => {}
                (Unquoted, '"') => return Err("quote inside an unquoted CSV field".into()),
                (AfterQuote, _) => return Err("unexpected character after a quoted CSV field".into()),
                (_, '\r' | '\n') => return Err("line ending inside an unquoted CSV field".into()),
                (Start | Unquoted, _) => self.state = Unquoted,
            }
            if self.column + 1 == selected {
                self.field.push(ch);
            }
        }
        Ok(())
    }

    fn finish(self, selected: usize) -> Result<Option<String>, Box<dyn Error>> {
        if self.state == CsvFieldState::Quoted {
            return Err("unterminated quoted CSV field".into());
        }
        if self.column + 1 < selected {
            return Err(format!("CSV record has no column {selected}").into());
        }
        Ok((!self.field.trim().is_empty()).then_some(self.field))
    }
}

#[cfg(test)]
fn parse_csv_record(record: &str, column: usize) -> Result<Option<String>, Box<dyn Error>> {
    let mut parser = CsvRecordParser::default();
    parser.push(record, column)?;
    parser.finish(column)
}

fn render_one(data: impl AsRef<[u8]>, cli: &Cli) -> Result<Vec<u8>, Box<dyn Error>> {
    let data = data.as_ref();
    let quiet_zone = !cli.no_quiet_zone;
    let code = encode_symbol(data, cli)?;
    let (dark_str, light_str) = if cli.invert { (&cli.light, &cli.dark) } else { (&cli.dark, &cli.light) };
    let needs_rgb =
        matches!(cli.format, Format::Ansi | Format::Svg | Format::Png | Format::Eps | Format::Html | Format::Pdf);
    let (dark_rgb, light_rgb) =
        if needs_rgb { (parse_rgb(dark_str, "dark")?, parse_rgb(light_str, "light")?) } else { ((0, 0, 0), (0, 0, 0)) };
    let bytes = match cli.format {
        Format::Json => {
            let info = code.info();
            let modes: Vec<_> = info
                .encoding_modes()
                .iter()
                .map(|mode| match mode {
                    crate::Mode::Numeric => "Numeric",
                    crate::Mode::Alphanumeric => "Alphanumeric",
                    crate::Mode::Byte => "Byte",
                    crate::Mode::Kanji => "Kanji",
                })
                .collect();
            let mut json = serde_json::to_vec(&serde_json::json!({
                "version": image_commands::JsonVersion::from(code.version()),
                "ec_level": image_commands::ec_name(code.error_correction_level()),
                "width": code.width(),
                "modes": modes,
                "remaining_capacity_bits": info.remaining_capacity_bits(),
                "mask_penalty_score": info.mask_penalty_score(),
            }))?;
            json.push(b'\n');
            json
        }
        Format::String => {
            code.render::<char>().quiet_zone(quiet_zone).dark_color('#').light_color(' ').build().into_bytes()
        }
        Format::Unicode => match cli.unicode_mode {
            UnicodeMode::Dense1x2 => unicode_render::<unicode::Dense1x2>(&code, quiet_zone, cli.invert),
            UnicodeMode::Dense2x2 => unicode_render::<unicode::Dense2x2>(&code, quiet_zone, cli.invert),
            UnicodeMode::Dense3x2 => unicode_render::<unicode::Dense3x2>(&code, quiet_zone, cli.invert),
            UnicodeMode::Braille => unicode_render::<unicode::Braille>(&code, quiet_zone, cli.invert),
        }
        .into_bytes(),
        Format::Ansi => code
            .render::<ansi::Color>()
            .quiet_zone(quiet_zone)
            .dark_color(ansi::Color::new(dark_rgb.0, dark_rgb.1, dark_rgb.2))
            .light_color(ansi::Color::new(light_rgb.0, light_rgb.1, light_rgb.2))
            .build()
            .into_bytes(),
        Format::Svg => {
            let dark = css_hex_color(dark_str);
            let light = css_hex_color(light_str);
            code.render::<qrcode_svg::Color>()
                .quiet_zone(quiet_zone)
                .dark_color(qrcode_svg::Color(dark.as_ref()))
                .light_color(qrcode_svg::Color(light.as_ref()))
                .build()
                .into_bytes()
        }
        Format::Png => {
            use qrcode_image::{DynamicImage, ImageFormat, Luma, Rgba};
            validate_png_size(&code, cli)?;
            let gray = |(r, g, b)| r == g && g == b;
            let image = if gray(dark_rgb) && gray(light_rgb) {
                DynamicImage::ImageLuma8(
                    code.render::<Luma<u8>>()
                        .quiet_zone(quiet_zone)
                        .module_dimensions(cli.size, cli.size)
                        .dark_color(Luma([dark_rgb.0]))
                        .light_color(Luma([light_rgb.0]))
                        .try_build()?,
                )
            } else {
                DynamicImage::ImageRgba8(
                    code.render::<Rgba<u8>>()
                        .quiet_zone(quiet_zone)
                        .module_dimensions(cli.size, cli.size)
                        .dark_color(Rgba([dark_rgb.0, dark_rgb.1, dark_rgb.2, 255]))
                        .light_color(Rgba([light_rgb.0, light_rgb.1, light_rgb.2, 255]))
                        .try_build()?,
                )
            };
            let png = qrcode_image::encode_to_format(&image, ImageFormat::Png)?;
            drop(image);
            if cli.verify {
                image_commands::verify_png(&png, data, &code, cli.invert)
                    .map_err(|error| format!("PNG verification failed: {error}"))?;
            }
            png
        }
        Format::Eps => code
            .render::<qrcode_eps::Color>()
            .quiet_zone(quiet_zone)
            .dark_color(qrcode_eps::Color(to_unit(&dark_rgb)))
            .light_color(qrcode_eps::Color(to_unit(&light_rgb)))
            .build()
            .into_bytes(),
        Format::Pic => code.render::<qrcode_pic::Color>().quiet_zone(quiet_zone).build().into_bytes(),
        Format::Html => {
            let dark = css_hex_color(dark_str);
            let light = css_hex_color(light_str);
            code.render::<qrcode_html::Color>()
                .quiet_zone(quiet_zone)
                .dark_color(qrcode_html::Color(dark.as_ref()))
                .light_color(qrcode_html::Color(light.as_ref()))
                .build()
                .into_bytes()
        }
        Format::Pdf => code
            .render::<qrcode_pdf::Color>()
            .quiet_zone(quiet_zone)
            .dark_color(qrcode_pdf::Color(to_unit(&dark_rgb)))
            .light_color(qrcode_pdf::Color(to_unit(&light_rgb)))
            .build(),
    };
    Ok(bytes)
}

fn validate_png_size(code: &QrCode, cli: &Cli) -> Result<u64, Box<dyn Error>> {
    let module_size = cli.size;
    if module_size == 0 {
        return Err("--size must be greater than zero for PNG output".into());
    }
    let quiet_modules = if !cli.no_quiet_zone {
        u64::from(code.quiet_zone().checked_mul(2).ok_or("quiet zone width overflows u32")?)
    } else {
        0
    };
    let modules = u64::try_from(code.width())
        .map_err(|_| "rendered PNG module width exceeds u64::MAX")?
        .checked_add(quiet_modules)
        .ok_or("rendered PNG module width overflows u64")?;
    let side = modules.checked_mul(u64::from(module_size)).ok_or("rendered PNG dimensions overflow u64")?;
    if side > MAX_PNG_SIDE {
        return Err(format!("rendered PNG side {side}px exceeds the {MAX_PNG_SIDE}px limit").into());
    }
    let pixels = side * side;
    if pixels > MAX_PNG_PIXELS {
        return Err(format!("rendered PNG area {pixels} pixels exceeds the {MAX_PNG_PIXELS} pixel limit").into());
    }
    if cli.verify && pixels > DEFAULT_MAX_PIXELS {
        return Err(
            format!("PNG verification failed: {pixels} pixels exceed the {DEFAULT_MAX_PIXELS} pixel limit").into()
        );
    }
    // Keep the same per-label budget regardless of the PNG color type.
    if pixels > qrcode_render::MAX_BUFFER_BYTES as u64 / 4 {
        return Err(qrcode_render::RenderError::OutputTooLarge.into());
    }
    Ok(pixels)
}

fn encode_png_grid(codes: &BatchOutput<QrCode>, cli: &Cli) -> Result<Vec<u8>, Box<dyn Error>> {
    let (dark_str, light_str) = if cli.invert { (&cli.light, &cli.dark) } else { (&cli.dark, &cli.light) };
    parse_rgb(dark_str, "dark")?;
    let light_rgb = parse_rgb(light_str, "light")?;
    let template = crate::QrTemplate::minimal()
        .with_dark_color(dark_str.clone())
        .with_light_color(light_str.clone())
        .with_module_size(cli.size, cli.size)
        .with_quiet_zone(!cli.no_quiet_zone);
    let options =
        BatchGridOptions::default().columns(cli.grid_columns).background([light_rgb.0, light_rgb.1, light_rgb.2, 255]);
    codes.to_png_grid_with(options, &template).map_err(|error| match error {
        BatchPackError::GridTooLarge => "PNG grid dimensions exceed side or backend resource limits".into(),
        error => Box::new(error) as Box<dyn Error>,
    })
}

fn unicode_render<P: Pixel<Image = String>>(code: &QrCode, quiet_zone: bool, invert: bool) -> String {
    let mut renderer = code.render::<P>();
    renderer.quiet_zone(quiet_zone);
    if invert {
        renderer.dark_color(P::default_color(Color::Light)).light_color(P::default_color(Color::Dark));
    }
    renderer.build()
}

fn parse_rgb(s: &str, which: &str) -> Result<(u8, u8, u8), Box<dyn Error>> {
    colors::hex_to_rgb(s).ok_or_else(|| format!("invalid {which} color '{s}' (expected #rgb or #rrggbb)").into())
}

fn css_hex_color(color: &str) -> Cow<'_, str> {
    // render_one has already validated RGB hex input. The markup backends
    // require a CSS hash even though the shared RGB parser accepts bare hex.
    if color.starts_with('#') { Cow::Borrowed(color) } else { Cow::Owned(format!("#{color}")) }
}

fn to_unit(&(r, g, b): &(u8, u8, u8)) -> [f64; 3] {
    [r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0]
}

fn stdout_write_result(result: std::io::Result<()>) -> Result<(), Box<dyn Error>> {
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn write_stdout(write: impl FnOnce(&mut std::io::StdoutLock<'_>) -> std::io::Result<()>) -> Result<(), Box<dyn Error>> {
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    // Classify only errors from this stdout write/flush; file and render errors
    // propagate through their existing paths.
    stdout_write_result(write(&mut output).and_then(|()| output.flush()))
}

fn write_label(
    dir: &Path,
    format: Format,
    index: usize,
    write: impl FnOnce(&mut AtomicOutputFile) -> std::io::Result<()>,
) -> Result<(), Box<dyn Error>> {
    if index == 0 {
        std::fs::create_dir_all(dir).map_err(|error| path_error("create output directory", dir, error))?;
    }
    let path = dir.join(batch_file_name(index, format));
    AtomicOutputFile::create(&path)
        .and_then(|mut file| {
            write(&mut file)?;
            file.finish()
        })
        .map_err(|error| path_error("write output file", &path, error))?;
    eprintln!("wrote {}", path.display());
    Ok(())
}

fn write_output(cli: &Cli, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    match &cli.output {
        Some(path) if path == "-" => write_stdout(|output| output.write_all(bytes))?,
        Some(path) => atomic_output::write(Path::new(path), bytes)
            .map_err(|error| path_error("write output file", Path::new(path), error))?,
        None => write_stdout(|output| output.write_all(bytes))?,
    }
    Ok(())
}

fn batch_file_name(index: usize, format: Format) -> String {
    format!("qr-{:04}.{}", index + 1, ext_for(format))
}

fn ext_for(format: Format) -> &'static str {
    match format {
        Format::Json => "json",
        Format::Png => "png",
        Format::Svg => "svg",
        Format::Eps => "eps",
        Format::Pdf => "pdf",
        Format::Html => "html",
        Format::Pic => "pic",
        Format::String | Format::Unicode | Format::Ansi => "txt",
    }
}

fn create_zip(path: &Path) -> Result<ZipBytesWriter<'static, AtomicOutputFile>, Box<dyn Error>> {
    let output = AtomicOutputFile::create(path).map_err(|error| path_error("create ZIP output", path, error))?;
    // The CLI generates ASCII file names and historically uses zero flags.
    Ok(ZipBytesWriter::new(output, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::batch::zip_crc32 as crc32;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn cli_with_text(text: Option<&str>) -> Cli {
        Cli {
            text: text.map(str::to_owned),
            input: None,
            micro: false,
            output: None,
            format: Format::Unicode,
            verify: false,
            gs1_digital_link: false,
            ec_level: EcLevel::M,
            qr_version: None,
            size: 10,
            no_quiet_zone: false,
            dark: "#000000".to_owned(),
            light: "#ffffff".to_owned(),
            invert: false,
            unicode_mode: UnicodeMode::Dense1x2,
            batch: None,
            batch_check: false,
            batch_format: BatchFormat::Lines,
            batch_column: 1,
            batch_key: "text".to_owned(),
            parallel: false,
            batch_pack: BatchPack::Directory,
            grid_columns: 0,
            command: None,
        }
    }

    fn temporary_path(name: &str) -> PathBuf {
        let nanos =
            SystemTime::now().duration_since(UNIX_EPOCH).expect("system clock must be after UNIX_EPOCH").as_nanos();
        std::env::temp_dir().join(format!("qrcode-cli-{name}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn parse_rgb_accepts_short_and_long_hex() {
        assert_eq!(parse_rgb("#abc", "dark").unwrap(), (170, 187, 204));
        assert_eq!(parse_rgb("#123456", "light").unwrap(), (18, 52, 86));
    }

    #[test]
    fn parse_rgb_reports_the_color_name_for_invalid_input() {
        let error = parse_rgb("not-a-color", "light").unwrap_err().to_string();
        assert!(error.contains("invalid light color"));
    }

    #[test]
    fn css_hex_color_borrows_existing_css_and_prefixes_only_bare_hex() {
        let original = "#AbC";
        let css = css_hex_color(original);
        assert!(matches!(css, Cow::Borrowed(_)));
        assert_eq!(css.as_ptr(), original.as_ptr());
        assert_eq!(css.as_ref(), original);
        assert_eq!(css_hex_color("AbC"), "#AbC");
        assert_eq!(css_hex_color("123456"), "#123456");
    }

    #[test]
    fn output_extensions_match_formats() {
        assert_eq!(ext_for(Format::Png), "png");
        assert_eq!(ext_for(Format::Svg), "svg");
        assert_eq!(ext_for(Format::Unicode), "txt");
    }

    #[test]
    fn stdout_result_silences_only_the_broken_pipe_error_kind() {
        assert!(stdout_write_result(Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))).is_ok());
        for kind in [std::io::ErrorKind::PermissionDenied, std::io::ErrorKind::WriteZero, std::io::ErrorKind::Other] {
            let error = stdout_write_result(Err(std::io::Error::from(kind))).unwrap_err();
            assert_eq!(error.downcast_ref::<std::io::Error>().unwrap().kind(), kind);
        }
    }

    #[test]
    fn file_path_context_preserves_the_original_io_error_source() {
        let error =
            path_error("write output file", Path::new("out.svg"), std::io::Error::from(std::io::ErrorKind::BrokenPipe));
        assert!(error.to_string().contains("write output file 'out.svg'"));
        assert_eq!(
            error.source().unwrap().downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn crc32_matches_zip_reference_values() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b"abc"), 0x3524_41c2);
    }

    fn crc32_bitwise(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = 0u32.wrapping_sub(crc & 1);
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    #[test]
    fn crc32_matches_bitwise_oracle_for_prefixes_and_unaligned_slices() {
        let bytes = (0..65_539).map(|index| ((index * 37 + 11) % 256) as u8).collect::<Vec<_>>();
        for offset in 0..3 {
            for length in (0..=256).chain([32_768, 65_536]) {
                let input = &bytes[offset..offset + length];
                assert_eq!(crc32(input), crc32_bitwise(input), "offset {offset}, length {length}");
            }
        }
    }

    #[test]
    fn read_inputs_skips_blank_batch_records() {
        let path = temporary_path("batch-input");
        fs::write(&path, " first\n\n  \nsecond\r\n").unwrap();
        let mut cli = cli_with_text(None);
        cli.batch = Some(path.clone());

        let mut inputs = Vec::new();
        for_each_batch_payload(&cli, |record| {
            inputs.push((record.source, record.text?));
            Ok(())
        })
        .unwrap();
        assert_eq!(inputs, [(1, " first".to_owned()), (4, "second".to_owned())]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn csv_batch_payload_extracts_quoted_columns() {
        let payload = parse_csv_record(r#"1,"hello, qr",x"#, 2).unwrap();
        assert_eq!(payload, Some("hello, qr".to_owned()));
    }

    #[test]
    fn csv_parser_preserves_escaped_quotes_and_empty_columns() {
        let record = r#",,"say ""hello""",last,"#;
        for (index, expected) in [None, None, Some("say \"hello\""), Some("last"), None].into_iter().enumerate() {
            assert_eq!(parse_csv_record(record, index + 1).unwrap().as_deref(), expected);
        }
        assert_eq!(parse_csv_record(r#""","#, 2).unwrap(), None);
        assert_eq!(parse_csv_record(r#""""""#, 1).unwrap().as_deref(), Some("\""));
        assert!(parse_csv_record(r#"good,"broken"x"#, 1).is_err());
    }

    #[test]
    fn csv_parser_rejects_quotes_outside_field_boundaries() {
        for input in [r#"a"b",x"#, r#""a"x,b"#, r#""a" ,b"#, r#""unterminated"#, "a\nb,x"] {
            assert!(parse_csv_record(input, 1).is_err(), "accepted malformed record: {input}");
        }
    }

    #[test]
    fn csv_reader_preserves_multiline_line_endings_and_skips_empty_payloads() {
        let mut cli = cli_with_text(None);
        cli.batch_format = BatchFormat::Csv;
        cli.batch_column = 2;
        let mut source = std::io::Cursor::new(b"\n1,\"alpha\r\nbeta\"\r\n2,\"say \"\"hi\"\"\"\n3,\n");
        let mut line = Vec::new();
        let mut line_no = 0;
        assert_eq!(
            read_batch_payload(&mut source, &mut line, &mut line_no, &cli)
                .unwrap()
                .as_ref()
                .map(|r| r.text.as_deref().unwrap()),
            Some("alpha\r\nbeta")
        );
        assert_eq!(line_no, 3);
        assert_eq!(
            read_batch_payload(&mut source, &mut line, &mut line_no, &cli).unwrap().unwrap().text.unwrap(),
            "say \"hi\""
        );
        assert!(read_batch_payload(&mut source, &mut line, &mut line_no, &cli).unwrap().is_none());
    }

    #[test]
    fn csv_reader_reports_record_start_for_unclosed_multiline_field() {
        let mut source = std::io::Cursor::new(b"\n1,\"alpha\nbeta\n");
        let mut cli = cli_with_text(None);
        cli.batch_format = BatchFormat::Csv;
        cli.batch_column = 2;
        let error = read_batch_payload(&mut source, &mut Vec::new(), &mut 0, &cli).unwrap_err().to_string();
        assert_eq!(error, "batch line 2: unterminated quoted CSV field");
    }

    #[test]
    fn jsonl_errors_exclude_the_physical_line_ending() {
        let mut cli = cli_with_text(None);
        cli.batch_format = BatchFormat::Jsonl;
        let invalid = r#"{"text":"#;
        let expected = serde_json::from_str::<serde_json::Value>(invalid).unwrap_err().to_string();
        for ending in ["", "\n", "\r\n"] {
            let input = format!("\n{invalid}{ending}");
            let record = read_batch_payload(&mut input.as_bytes(), &mut Vec::new(), &mut 0, &cli).unwrap().unwrap();
            assert_eq!(record.source, 2);
            assert_eq!(record.text, Err(expected.clone()));
        }
    }

    #[test]
    fn jsonl_batch_payload_extracts_named_string_key() {
        let payload = extract_json_payload(serde_json::json!({"id":1,"payload":"hello"}), "payload").unwrap();
        assert_eq!(payload, Some("hello".to_owned()));
    }

    #[test]
    fn json_batch_payload_extracts_array_items() {
        let payloads = extract_json_payloads(r#"[{"payload":"alpha"},"beta",{"payload":""}]"#, "payload").unwrap();
        assert_eq!(payloads, vec!["alpha".to_owned(), "beta".to_owned()]);
    }

    #[test]
    fn json_payload_reader_accepts_single_records_and_rejects_trailing_data() {
        assert_eq!(extract_json_payloads(r#""alpha""#, "text").unwrap(), ["alpha"]);
        assert_eq!(extract_json_payloads(r#"{"payload":"beta"}"#, "payload").unwrap(), ["beta"]);
        assert!(extract_json_payloads(r#"["alpha"] trailing"#, "text").is_err());
        assert!(extract_json_payloads(r#"["alpha"] ["beta"]"#, "text").is_err());
        assert!(extract_json_payloads(r#"["alpha", "#, "text").is_err());
    }

    #[test]
    fn json_payload_reader_stops_when_the_consumer_fails() {
        let mut visited = 0;
        let error = for_each_json_payload(r#"["alpha","beta",42]"#.as_bytes(), "text", |_| {
            visited += 1;
            Err("consumer failed".into())
        })
        .unwrap_err();
        assert_eq!(visited, 1);
        assert_eq!(error.to_string(), "consumer failed");
    }

    #[test]
    fn jsonl_batch_payload_skips_missing_key() {
        let payload = extract_json_payload(serde_json::json!({"id":1}), "payload").unwrap();
        assert_eq!(payload, None);
    }

    #[test]
    fn csv_batch_payload_reports_missing_column() {
        let error = parse_csv_record("only-one", 2).unwrap_err().to_string();
        assert!(error.contains("no column 2"));
    }

    #[test]
    fn run_rejects_conflicting_batch_and_text_inputs() {
        let mut cli = cli_with_text(Some("payload"));
        cli.batch = Some(PathBuf::from("unused"));

        let error = run(cli).unwrap_err().to_string();
        assert!(error.contains("cannot be used together"));
    }

    #[test]
    fn run_rejects_generation_inputs_before_dispatching_validation() {
        for (text, batch, expected) in [
            (Some("alpha"), None, "TEXT cannot be used together with validate"),
            (None, Some("unused"), "--batch cannot be used together with validate"),
            (Some("alpha"), Some("unused"), "--batch cannot be used together with TEXT"),
        ] {
            let mut cli = cli_with_text(text);
            cli.batch = batch.map(PathBuf::from);
            cli.command =
                Some(Command::Validate { image: PathBuf::from("missing-image"), expect: None, print_payload: false });
            assert_eq!(run(cli).unwrap_err().to_string(), expected);
        }
    }

    #[test]
    fn run_rejects_zero_png_size() {
        let mut cli = cli_with_text(Some("payload"));
        cli.format = Format::Png;
        cli.size = 0;

        let error = run(cli).unwrap_err().to_string();
        assert!(error.contains("greater than zero"));
    }

    #[test]
    fn run_rejects_oversized_png_size() {
        let mut cli = cli_with_text(Some("payload"));
        cli.format = Format::Png;
        cli.size = 1_000_000;

        let error = run(cli).unwrap_err().to_string();
        assert!(error.contains("exceeds"));
    }

    #[test]
    fn run_rejects_invalid_svg_color() {
        let mut cli = cli_with_text(Some("payload"));
        cli.format = Format::Svg;
        cli.dark = r##"black"/><script>alert(1)</script>"##.to_owned();

        let error = run(cli).unwrap_err().to_string();
        assert!(error.contains("invalid dark color"));
    }

    #[test]
    fn run_rejects_empty_batch() {
        let input = temporary_path("empty-batch");
        let output = temporary_path("empty-output");
        fs::write(&input, "\n  \r\n").unwrap();
        let mut cli = cli_with_text(None);
        cli.batch = Some(input.clone());
        cli.output = Some(output.to_string_lossy().into_owned());

        let error = run(cli).unwrap_err().to_string();
        assert!(error.contains("no non-empty input records"));
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn write_output_uses_stable_batch_names() {
        let output = temporary_path("batch-output");
        write_label(&output, Format::Unicode, 0, |out| out.write_all(b"first")).unwrap();
        write_label(&output, Format::Unicode, 2, |out| out.write_all(b"qr")).unwrap();
        let file = output.join("qr-0003.txt");
        assert_eq!(fs::read(file).unwrap(), b"qr");
        fs::remove_dir_all(output).unwrap();
    }

    #[test]
    fn parallel_batch_writes_stable_order() {
        let input = temporary_path("parallel-batch-input");
        let output = temporary_path("parallel-batch-output");
        fs::write(&input, "alpha\nbeta\n").unwrap();
        let mut cli = cli_with_text(None);
        cli.batch = Some(input.clone());
        cli.output = Some(output.to_string_lossy().into_owned());
        cli.format = Format::Svg;
        cli.parallel = true;

        assert_eq!(render_batch(&cli).unwrap(), 2);
        let first = fs::read_to_string(output.join("qr-0001.svg")).unwrap();
        let second = fs::read_to_string(output.join("qr-0002.svg")).unwrap();
        assert_ne!(first, second);

        fs::remove_file(input).unwrap();
        fs::remove_dir_all(output).unwrap();
    }

    #[test]
    fn zip_batch_writes_stable_entry_names() {
        let input = temporary_path("zip-batch-input");
        let mut output = temporary_path("zip-batch-output");
        output.set_extension("zip");
        fs::write(&input, "alpha\nbeta\n").unwrap();
        let mut cli = cli_with_text(None);
        cli.batch = Some(input.clone());
        cli.output = Some(output.to_string_lossy().into_owned());
        cli.format = Format::Svg;
        cli.batch_pack = BatchPack::Zip;

        assert_eq!(render_batch(&cli).unwrap(), 2);
        let archive = fs::read(&output).unwrap();
        assert!(archive.starts_with(b"PK\x03\x04"));
        let end = &archive[archive.len() - 22..];
        let central = u32::from_le_bytes(end[16..20].try_into().unwrap()) as usize;
        assert_eq!(&archive[6..10], &[0; 4], "ASCII names, Stored compression");
        assert_eq!(&archive[central..central + 4], b"PK\x01\x02");
        assert_eq!(&archive[central + 8..central + 12], &[0; 4]);
        assert!(archive.windows(b"qr-0001.svg".len()).any(|window| window == b"qr-0001.svg"));
        assert!(archive.windows(b"qr-0002.svg".len()).any(|window| window == b"qr-0002.svg"));

        fs::remove_file(input).unwrap();
        fs::remove_file(output).unwrap();
    }

    #[test]
    fn parallel_zip_reports_the_first_render_error_in_input_order() {
        let input = temporary_path("ordered-zip-error-input");
        let output = temporary_path("ordered-zip-error-output");
        fs::write(&input, format!("{}\nvalid\n", "x".repeat(4_000))).unwrap();
        let mut cli = cli_with_text(None);
        cli.batch = Some(input.clone());
        cli.output = Some(output.to_string_lossy().into_owned());
        cli.format = Format::Svg;
        cli.dark = "invalid-color".to_owned();
        cli.parallel = true;
        cli.batch_pack = BatchPack::Zip;
        let error = render_batch(&cli).unwrap_err().to_string();
        assert!(error.contains("data too long"), "wrong ordered error: {error}");
        assert!(!output.exists());
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn unfinished_zip_cleans_up_temporary_file_and_preserves_output() {
        let output = temporary_path("unfinished-zip");
        fs::write(&output, b"original archive").unwrap();
        let temporary;
        {
            let file = AtomicOutputFile::create(&output).unwrap();
            temporary = file.temporary_path().to_path_buf();
            let mut archive = ZipBytesWriter::new(file, 0);
            archive.write_file("qr.txt".into(), b"partially rendered", ZipCompression::Stored).unwrap();
            assert_eq!(temporary.parent(), output.parent());
            assert_eq!(fs::read(&output).unwrap(), b"original archive");
        }
        assert!(!temporary.exists());
        assert_eq!(fs::read(&output).unwrap(), b"original archive");
        fs::remove_file(output).unwrap();
    }

    #[test]
    fn zip_rename_failure_cleans_up_temporary_file() {
        let output = temporary_path("zip-rename-failure");
        let file = AtomicOutputFile::create(&output).unwrap();
        let temporary = file.temporary_path().to_path_buf();
        let mut archive = ZipBytesWriter::new(file, 0);
        archive.write_file("qr.txt".into(), b"payload", ZipCompression::Stored).unwrap();
        fs::create_dir(&output).unwrap();
        assert!(archive.finish().unwrap().finish().is_err());
        assert!(!temporary.exists());
        assert!(output.is_dir());
        fs::remove_dir(output).unwrap();
    }

    #[test]
    fn verified_grid_checks_each_final_cell_and_identifies_a_bad_neighbor() {
        let mut cli = cli_with_text(None);
        cli.format = Format::Png;
        cli.verify = true;
        let mut expected = vec![(1, "one".to_owned()), (4, "two".to_owned()), (7, "one".to_owned())];
        let codes =
            BatchOutput::from_entries(expected.iter().map(|(_, text)| BatchEntry::new("", QrCode::new(text).unwrap())));
        for columns in [1, 2, 3] {
            cli.grid_columns = columns;
            let bytes = encode_png_grid(&codes, &cli).unwrap();
            image_commands::verify_grid(&bytes, &codes, &expected, &cli).unwrap();
        }
        cli.grid_columns = 1;
        let bytes = encode_png_grid(&codes, &cli).unwrap();
        expected[1].1 = "sensitive".to_owned();
        let error = image_commands::verify_grid(&bytes, &codes, &expected, &cli).unwrap_err().to_string();
        assert!(error.contains("record 2 (line 4)") && error.contains("payload mismatch"), "{error}");
        assert!(!error.contains("sensitive"));
    }

    #[test]
    fn grid_symbol_budget_rejects_excessive_dimensions_before_allocation() {
        let mut cli = cli_with_text(None);
        cli.format = Format::Png;
        for (size, columns) in [(1, 65_536), (300, 1)] {
            cli.size = size;
            cli.grid_columns = columns;
            let code = QrCode::new("alpha").unwrap();
            let codes = BatchOutput::from_entries([BatchEntry::new("", code)]);
            let error = encode_png_grid(&codes, &cli).unwrap_err().to_string();
            assert!(error.contains("PNG grid dimensions"));
            assert!(error.contains("resource limits"));
        }
    }

    #[test]
    fn grid_batch_writes_contact_sheet_png() {
        let input = temporary_path("grid-batch-input");
        let mut output = temporary_path("grid-batch-output");
        output.set_extension("png");
        fs::write(&input, "alpha\nbeta\ngamma\n").unwrap();
        let mut cli = cli_with_text(None);
        cli.batch = Some(input.clone());
        cli.output = Some(output.to_string_lossy().into_owned());
        cli.format = Format::Png;
        cli.size = 2;
        cli.batch_pack = BatchPack::Grid;
        cli.grid_columns = 2;

        assert_eq!(render_batch(&cli).unwrap(), 3);
        let image = image::open(&output).unwrap();
        assert!(image.width() > image.height() / 2);
        assert_eq!((image.width() / 2) * 2, image.width());

        fs::remove_file(input).unwrap();
        fs::remove_file(output).unwrap();
    }

    #[test]
    fn validate_image_accepts_matching_generated_png() {
        let mut path = temporary_path("validate");
        path.set_extension("png");
        let code = QrCode::new("validate me").unwrap();
        let image = code.render::<qrcode_image::Luma<u8>>().min_dimensions(200, 200).build();
        image.save(&path).unwrap();

        validate_image(&path, Some("validate me"), false).unwrap();
        fs::remove_file(path).unwrap();
    }
}
