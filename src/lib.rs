//! QRCode encoder
//!
//! This crate provides a QR code and Micro QR code encoder for binary data.
//!
#![cfg_attr(feature = "image", doc = "```rust")]
#![cfg_attr(not(feature = "image"), doc = "```ignore")]
//! use qrcode_rs::QrCode;
//! use image::Luma;
//!
//! // Encode some data into bits.
//! let code = QrCode::new(b"01234567").unwrap();
//!
//! // Render the bits into an image.
//! let image = code.render::<Luma<u8>>().build();
//!
//! // Save the image.
//! # if cfg!(unix) {
//! image.save("/tmp/qrcode.png").unwrap();
//! # }
//!
//! // You can also render it into a string.
//! let string = code.render()
//!     .light_color(' ')
//!     .dark_color('#')
//!     .build();
//! println!("{}", string);
//! ```

#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(feature = "std"), no_std)]
#![deny(missing_docs)]
#![deny(clippy::uninlined_format_args, clippy::manual_range_contains, clippy::semicolon_if_nothing_returned)]
#![allow(
    clippy::must_use_candidate, // This is just annoying.
)]

extern crate alloc;

#[cfg(feature = "cli-bin")]
mod cli;
#[cfg(feature = "cli-bin")]
#[doc(hidden)]
pub use cli::main as cli_main;

#[cfg(feature = "std")]
#[cfg_attr(docsrs, doc(cfg(feature = "std")))]
pub mod batch;
pub mod render;
pub mod structured_append;

// The encoding primitive layer lives in `qrcode-core` and is re-exported here
// so the public API (`qrcode_rs::bits::Bits`, `qrcode_rs::Version`, …) is unchanged.
pub use qrcode_core::ConstVersion;
pub use qrcode_core::{
    AlphanumericMode, ByteMode, DynEncoder, DynRenderer, EncodeConfig, EncodedOutput, EncoderFactory, EncodingMode,
    EncodingModes, KanjiMode, ModuleGrid, NumericMode, PluginError, PluginRegistry, PostProcessor, QrPlugin,
    RenderConfig, RenderOutput, RendererFactory, ResourceLimits, StaticVersion,
};
pub use qrcode_core::{bits, canvas, ec, optimize, plugin, traits, types};
pub use qrcode_decode as decode;
pub use qrcode_parse as parse;
// `cast` stays crate-private (not part of the public API); re-import it so
// `crate::cast::As` keeps resolving across the facade and render modules.
pub use crate::types::{Color, EcLevel, Mode, QrError, QrResult, Version};
pub use qrcode_core::QrCodeRef;
use qrcode_core::cast;

pub use qrcode_core::traits::{
    Builder, Encoder, ModuleSource, ModuleStorage, ModuleView, QrSymbol, Renderer as CoreRenderer,
};

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use crate::cast::As;
use crate::render::{Pixel, Renderer};
use core::iter::FusedIterator;
use core::ops::Index;

/// The encoded QR code symbol.
///
/// `QrCode` is `Send + Sync`, so it can be shared or moved across threads
/// (e.g. for parallel rendering of many codes). This is verified at compile
/// time below.
#[derive(Clone)]
pub struct QrCode {
    content: Vec<Color>,
    version: Version,
    ec_level: EcLevel,
    width: usize,
    mask_pattern: Option<canvas::MaskPattern>,
    mask_penalty_score: Option<u16>,
    encoding_modes: EncodingModes,
    remaining_capacity_bits: Option<usize>,
}

/// Borrowed plugin view for a QR code.
///
/// This is a convenience wrapper around [`QrCode::render_with`] for code that
/// wants to bind a symbol and registry once, then render through one or more
/// named plugin renderers.
pub struct QrCodePlugins<'a> {
    code: &'a QrCode,
    registry: &'a PluginRegistry,
}

impl QrCodePlugins<'_> {
    /// Returns the QR code bound to this plugin view.
    #[must_use]
    pub fn code(&self) -> &QrCode {
        self.code
    }

    /// Returns the plugin registry bound to this plugin view.
    #[must_use]
    pub fn registry(&self) -> &PluginRegistry {
        self.registry
    }

    /// Renders the bound QR code through a named plugin renderer.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::RendererNotFound`] when no renderer is registered
    /// with `renderer_name`, or another [`PluginError`] from grid construction,
    /// postprocessing, or rendering.
    pub fn render(&self, renderer_name: &str, config: &RenderConfig) -> Result<RenderOutput, PluginError> {
        self.code.render_with(self.registry, renderer_name, config)
    }
}

// Compile-time guarantee that QrCode stays Send + Sync as fields evolve.
const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<QrCode>();
};

impl QrCode {
    /// Constructs a new QR code which automatically encodes the given data.
    ///
    /// This method uses the "medium" error correction level and automatically
    /// chooses the smallest QR code.
    ///
    ///     use qrcode_rs::QrCode;
    ///
    ///     let code = QrCode::new(b"Some data").unwrap();
    ///
    /// # Errors
    ///
    /// Returns error if the QR code cannot be constructed, e.g. when the data
    /// is too long.
    pub fn new<D: AsRef<[u8]>>(data: D) -> QrResult<Self> {
        AutoEncoder::default().encode(data.as_ref())
    }

    /// Constructs a new QR code through the explicit deterministic API.
    ///
    /// The encoder is deterministic by design: it uses no random seed or
    /// process-global state when selecting versions, modes, masks, or rendered
    /// modules. This feature-gated helper gives audit-sensitive callers a
    /// stable, named entry point for that contract.
    ///
    /// # Errors
    ///
    /// Returns error if the QR code cannot be constructed, e.g. when the data
    /// is too long.
    #[cfg(feature = "deterministic")]
    pub fn new_deterministic<D: AsRef<[u8]>>(data: D) -> QrResult<Self> {
        Self::new(data)
    }

    /// Constructs a new QR code which automatically encodes the given data at a
    /// specific error correction level.
    ///
    /// This method automatically chooses the smallest QR code.
    ///
    ///     use qrcode_rs::{QrCode, EcLevel};
    ///
    ///     let code = QrCode::with_error_correction_level(b"Some data", EcLevel::H).unwrap();
    ///
    /// # Errors
    ///
    /// Returns error if the QR code cannot be constructed, e.g. when the data
    /// is too long.
    pub fn with_error_correction_level<D: AsRef<[u8]>>(data: D, ec_level: EcLevel) -> QrResult<Self> {
        AutoEncoder::new(ec_level).encode(data.as_ref())
    }

    /// Constructs a QR code with an explicit input, version, and symbol-size
    /// budget.
    ///
    /// The default [`QrCode::new`] constructor remains source-compatible and
    /// uses the library's bounded defaults. This method is useful at trust
    /// boundaries where an application needs a stricter per-request budget.
    /// Input length is checked before parser allocation against the smaller of
    /// `max_data_length` and the library's conservative maximum QR input size.
    /// Without a timeout, the selected module dimensions are checked before
    /// constructing error-correction data and the final module matrix.
    ///
    /// # Errors
    ///
    /// Returns [`QrError::InvalidResourceLimits`] for a malformed budget,
    /// [`QrError::DataTooLong`] when the input cannot fit within the data or
    /// version budget, and [`QrError::RenderSizeExceeded`] when the resulting
    /// module dimensions exceed `max_render_size`. With `std` and an enabled
    /// timeout, an elapsed [`QrError::EncodingTimeout`] is reported before a
    /// module-size error after successful bitstream encoding.
    pub fn with_limits<D: AsRef<[u8]>>(data: D, limits: ResourceLimits) -> QrResult<Self> {
        limits.validate()?;
        #[cfg(feature = "std")]
        let started_at = limits.encoding_timeout.map(|timeout_ms| (std::time::Instant::now(), timeout_ms));
        let data = data.as_ref();
        if data.len() > limits.max_data_length.min(qrcode_core::DEFAULT_MAX_DATA_LENGTH) {
            return Err(QrError::DataTooLong);
        }
        let max_version = match limits.max_version {
            Version::Normal(version) => version,
            // `validate` above rejects Micro versions. Keeping this branch
            // explicit makes the invariant obvious if validation changes.
            Version::Micro(_) => return Err(QrError::InvalidResourceLimits),
        };
        let bits = bits::encode_auto_with_max_version(data, EcLevel::M, max_version)?;
        if limits.encoding_timeout.is_none() {
            // Automatic encoding only returns valid normal versions. Their
            // width is the same one `with_bits` uses to construct the matrix.
            let width = bits.version().width() as u32;
            if width > limits.max_render_size.0 || width > limits.max_render_size.1 {
                return Err(QrError::RenderSizeExceeded {
                    width,
                    height: width,
                    max_width: limits.max_render_size.0,
                    max_height: limits.max_render_size.1,
                });
            }
            return Self::with_bits(bits, EcLevel::M);
        }
        #[cfg(feature = "std")]
        if started_at
            .is_some_and(|(started_at, timeout_ms)| started_at.elapsed() > std::time::Duration::from_millis(timeout_ms))
        {
            return Err(QrError::EncodingTimeout);
        }
        let code = Self::with_bits(bits, EcLevel::M)?;
        #[cfg(feature = "std")]
        if started_at
            .is_some_and(|(started_at, timeout_ms)| started_at.elapsed() > std::time::Duration::from_millis(timeout_ms))
        {
            return Err(QrError::EncodingTimeout);
        }
        let width = u32::try_from(code.width).map_err(|_| QrError::RenderSizeExceeded {
            width: u32::MAX,
            height: u32::MAX,
            max_width: limits.max_render_size.0,
            max_height: limits.max_render_size.1,
        })?;
        if width > limits.max_render_size.0 || width > limits.max_render_size.1 {
            return Err(QrError::RenderSizeExceeded {
                width,
                height: width,
                max_width: limits.max_render_size.0,
                max_height: limits.max_render_size.1,
            });
        }
        Ok(code)
    }

    /// Constructs a new Micro QR code which automatically encodes the given
    /// data.
    ///
    /// This method uses the "medium" error correction level and automatically
    /// chooses the smallest Micro QR code.
    ///
    ///     use qrcode_rs::QrCode;
    ///
    ///     let code = QrCode::new_micro(b"123").unwrap();
    ///
    /// # Errors
    ///
    /// Returns error if the data cannot be encoded as a Micro QR code, e.g.
    /// when the data is too long.
    pub fn new_micro<D: AsRef<[u8]>>(data: D) -> QrResult<Self> {
        MicroEncoder::default().encode(data.as_ref())
    }

    /// Constructs a new Micro QR code which automatically encodes the given
    /// data at a specific error correction level.
    ///
    /// This method automatically chooses the smallest Micro QR code.
    ///
    ///     use qrcode_rs::{QrCode, EcLevel};
    ///
    ///     let code = QrCode::micro_with_error_correction_level(b"123", EcLevel::L).unwrap();
    ///
    /// # Errors
    ///
    /// Returns error if the data cannot be encoded as a Micro QR code, e.g.
    /// when the data is too long, or when the error correction level is not
    /// supported by any Micro QR version.
    pub fn micro_with_error_correction_level<D: AsRef<[u8]>>(data: D, ec_level: EcLevel) -> QrResult<Self> {
        MicroEncoder::new(ec_level).encode(data.as_ref())
    }

    /// Constructs a new QR code for the given version and error correction
    /// level.
    ///
    ///     use qrcode_rs::{QrCode, Version, EcLevel};
    ///
    ///     let code = QrCode::with_version(b"Some data", Version::Normal(5), EcLevel::M).unwrap();
    ///
    /// This method can also be used to generate Micro QR code.
    ///
    ///     use qrcode_rs::{QrCode, Version, EcLevel};
    ///
    ///     let micro_code = QrCode::with_version(b"123", Version::Micro(1), EcLevel::L).unwrap();
    ///
    /// # Errors
    ///
    /// Returns error if the QR code cannot be constructed, e.g. when the data
    /// is too long, or when the version and error correction level are
    /// incompatible.
    pub fn with_version<D: AsRef<[u8]>>(data: D, version: Version, ec_level: EcLevel) -> QrResult<Self> {
        VersionEncoder::new(version, ec_level).encode(data.as_ref())
    }

    /// Constructs a new QR code with a compile-time checked normal QR version.
    ///
    /// `N` must be in `1..=40`. Invalid values fail during const evaluation
    /// when this fixed-version path is monomorphized.
    ///
    /// ```rust
    /// use qrcode_rs::{EcLevel, QrCode, Version};
    ///
    /// let code = QrCode::with_const_version::<5, _>(b"Some data", EcLevel::M).unwrap();
    /// assert_eq!(code.version(), Version::Normal(5));
    /// ```
    ///
    /// ```compile_fail
    /// use qrcode_rs::{EcLevel, QrCode};
    ///
    /// let _ = QrCode::with_const_version::<41, _>(b"Some data", EcLevel::M);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns error if the QR code cannot be constructed for version `N`, e.g.
    /// when the data is too long for that version and error correction level.
    pub fn with_const_version<const N: i16, D: AsRef<[u8]>>(data: D, ec_level: EcLevel) -> QrResult<Self> {
        ConstVersionEncoder::<N>::new(ec_level).encode(data.as_ref())
    }

    fn encode_auto(data: &[u8], ec_level: EcLevel) -> QrResult<Self> {
        let bits = bits::encode_auto(data, ec_level)?;
        Self::with_bits(bits, ec_level)
    }

    fn encode_auto_micro(data: &[u8], ec_level: EcLevel) -> QrResult<Self> {
        let bits = bits::encode_auto_micro(data, ec_level)?;
        Self::with_bits(bits, ec_level)
    }

    fn encode_with_version(data: &[u8], version: Version, ec_level: EcLevel) -> QrResult<Self> {
        Self::validate_input_length(data)?;
        let capacity = bits::data_capacity_bits(version, ec_level)?;
        let mut bits = bits::Bits::new(version);
        bits.reserve(capacity);
        bits.push_optimal_data(data)?;
        bits.push_terminator(ec_level)?;
        Self::with_bits(bits, ec_level)
    }

    /// Constructs a new QR code with encoded bits.
    ///
    /// Use this method only if there are very special need to manipulate the
    /// raw bits before encoding. Some examples are:
    ///
    /// * Encode data using specific character set with ECI
    /// * Use the FNC1 modes
    /// * Avoid the optimal segmentation algorithm
    ///
    /// See the `Bits` structure for detail.
    ///
    ///     #![allow(unused_must_use)]
    ///
    ///     use qrcode_rs::{QrCode, Version, EcLevel};
    ///     use qrcode_rs::bits::Bits;
    ///
    ///     let mut bits = Bits::new(Version::Normal(1));
    ///     bits.push_eci_designator(9);
    ///     bits.push_byte_data(b"\xca\xfe\xe4\xe9\xea\xe1\xf2 QR");
    ///     bits.push_terminator(EcLevel::L);
    ///     let qrcode = QrCode::with_bits(bits, EcLevel::L);
    ///
    /// # Errors
    ///
    /// Returns error if the QR code cannot be constructed, e.g. when the bits
    /// are too long, or when the version and error correction level are
    /// incompatible.
    pub fn with_bits(bits: bits::Bits, ec_level: EcLevel) -> QrResult<Self> {
        let version = bits.version();
        let encoding_modes = bits.encoding_modes();
        let capacity = bits.max_len(ec_level)?;
        // A partial final codeword can hide up to four extra bits from the
        // byte-length check in construct_codewords.
        if capacity % 8 != 0 && bits.len() > capacity {
            return Err(QrError::DataTooLong);
        }
        let remaining_capacity_bits = capacity.saturating_sub(bits.payload_bits_len());
        #[cfg(feature = "log")]
        log::debug!("qrcode_rs: encoding at version {version:?}, ec {ec_level:?}");
        let data = bits.into_bytes();
        let (encoded_data, ec_data) = ec::construct_codewords(&data, version, ec_level)?;
        let mut canvas = canvas::Canvas::new(version, ec_level);
        canvas.draw_all_functional_patterns();
        canvas.draw_data(&encoded_data, &ec_data);
        let (canvas, mask_pattern, mask_penalty_score) = canvas.apply_best_mask_with_score();
        let width = version.width().as_usize();
        #[cfg(feature = "log")]
        log::info!("qrcode_rs: encoded version {version:?} ec {ec_level:?} ({} modules)", width * width);
        Ok(Self {
            content: canvas.into_colors(),
            version,
            ec_level,
            width,
            mask_pattern: Some(mask_pattern),
            mask_penalty_score: Some(mask_penalty_score),
            encoding_modes,
            remaining_capacity_bits: Some(remaining_capacity_bits),
        })
    }

    /// Encodes many inputs at once at the given error-correction level, stopping
    /// at the first input that fails to encode.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::{QrCode, EcLevel};
    ///
    /// let codes = QrCode::batch(&["alpha", "beta", "gamma"], EcLevel::M).unwrap();
    /// assert_eq!(codes.len(), 3);
    /// ```
    pub fn batch<I, D>(inputs: I, ec_level: EcLevel) -> QrResult<Vec<Self>>
    where
        I: IntoIterator<Item = D>,
        D: AsRef<[u8]>,
    {
        Self::stream_with_error_correction_level(inputs, ec_level).collect()
    }

    /// Creates a library-level batch builder for encoding, rendering, and
    /// packaging named outputs.
    ///
    /// This convenience entry point is available with the `std` feature. It is
    /// useful when callers want stable output names plus helpers such as ZIP
    /// archives or PNG contact sheets without invoking the CLI.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let rendered = QrCode::batch_builder(["alpha", "beta"])
    ///     .file_extension("txt")
    ///     .render::<char>()
    ///     .unwrap();
    ///
    /// assert_eq!(rendered.entries()[0].name(), "qr-0001.txt");
    /// ```
    #[cfg(feature = "std")]
    #[cfg_attr(docsrs, doc(cfg(feature = "std")))]
    pub fn batch_builder<I>(inputs: I) -> batch::QrBatchBuilder<I> {
        batch::QrBatchBuilder::new(inputs)
    }

    /// Creates a builder for rendering an already encoded batch into stable,
    /// named in-memory outputs.
    ///
    /// This keeps existing encoded symbols reusable when callers need multiple
    /// render styles or want to decide packaging separately with the
    /// [`batch`] module.
    ///
    /// ```
    /// use qrcode_rs::{EcLevel, QrCode};
    ///
    /// let codes = QrCode::batch(["alpha", "beta"], EcLevel::M)?;
    /// let rendered = QrCode::batch_render(&codes)
    ///     .extension("txt")
    ///     .build::<char>();
    ///
    /// assert_eq!(rendered[0].name(), "qr-0001.txt");
    /// # Ok::<(), qrcode_rs::QrError>(())
    /// ```
    #[must_use]
    pub fn batch_render(codes: &[Self]) -> BatchRender<'_> {
        BatchRender::new(codes)
    }

    /// Encodes many inputs in parallel at the given error-correction level.
    ///
    /// This method is available with the `parallel` feature. It preserves input
    /// order in the returned vector and returns the first encoding error in
    /// that same order. Small batches should continue to use
    /// [`batch`](Self::batch); this is intended for larger, CPU-bound batches.
    ///
    /// # Examples
    ///
    /// ```rust
    /// # #[cfg(feature = "parallel")]
    /// # {
    /// use qrcode_rs::{EcLevel, QrCode};
    ///
    /// let codes = QrCode::par_batch(vec!["alpha", "beta", "gamma"], EcLevel::M).unwrap();
    /// assert_eq!(codes.len(), 3);
    /// # }
    /// ```
    #[cfg(feature = "parallel")]
    pub fn par_batch<I, D>(inputs: I, ec_level: EcLevel) -> QrResult<Vec<Self>>
    where
        I: rayon::iter::IntoParallelIterator<Item = D>,
        I::Iter: rayon::iter::IndexedParallelIterator,
        D: AsRef<[u8]> + Send,
    {
        use rayon::prelude::*;

        inputs
            .into_par_iter()
            .map(|data| Self::with_error_correction_level(data, ec_level))
            .collect::<Vec<_>>()
            .into_iter()
            .collect()
    }

    /// Lazily encodes inputs into QR codes with the default error-correction level.
    ///
    /// Unlike [`batch`](Self::batch), this returns an iterator and does not
    /// collect every generated code into memory.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::{EcLevel, QrCode};
    ///
    /// let widths = QrCode::stream(["alpha", "beta"])
    ///     .map(|code| code.map(|code| (code.error_correction_level(), code.width())))
    ///     .collect::<Result<Vec<_>, _>>()
    ///     .unwrap();
    ///
    /// assert_eq!(widths, vec![(EcLevel::M, 21), (EcLevel::M, 21)]);
    /// ```
    pub fn stream<I, D>(inputs: I) -> QrCodeStream<I::IntoIter>
    where
        I: IntoIterator<Item = D>,
        D: AsRef<[u8]>,
    {
        Self::stream_with_error_correction_level(inputs, EcLevel::M)
    }

    /// Lazily encodes inputs into QR codes at `ec_level`.
    ///
    /// The iterator yields one [`QrResult<QrCode>`] per input, so callers can
    /// stop at the first error with `collect::<Result<Vec<_>, _>>()` or handle
    /// errors per item while keeping memory usage bounded by the active item.
    pub fn stream_with_error_correction_level<I, D>(inputs: I, ec_level: EcLevel) -> QrCodeStream<I::IntoIter>
    where
        I: IntoIterator<Item = D>,
        D: AsRef<[u8]>,
    {
        QrCodeStream { inputs: inputs.into_iter(), ec_level }
    }

    /// Gets the version of this QR code.
    pub const fn version(&self) -> Version {
        self.version
    }

    /// Gets the error correction level of this QR code.
    pub const fn error_correction_level(&self) -> EcLevel {
        self.ec_level
    }

    /// Gets the number of modules per side, i.e. the width of this QR code.
    ///
    /// The width here does not contain the quiet zone paddings.
    pub const fn width(&self) -> usize {
        self.width
    }

    /// Gets the maximum number of allowed erratic modules can be introduced
    /// before the data becomes corrupted. Note that errors should not be
    /// introduced to functional modules.
    pub fn max_allowed_errors(&self) -> usize {
        ec::max_allowed_errors(self.version, self.ec_level).expect("invalid version or ec_level")
    }

    /// Returns metadata about this QR code (version, error-correction level,
    /// dimensions, module count, error tolerance, and data capacity).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::new(b"hello").unwrap();
    /// let info = code.info();
    /// assert_eq!(info.width(), code.width());
    /// assert_eq!(info.module_count(), code.width() * code.width());
    /// assert!(info.data_capacity_bytes() > 0);
    /// ```
    #[must_use]
    pub fn info(&self) -> Info {
        Info {
            version: self.version,
            ec_level: self.ec_level,
            width: self.width,
            module_count: self.width * self.width,
            max_allowed_errors: self.max_allowed_errors(),
            data_capacity_bytes: bits::data_capacity_bits(self.version, self.ec_level).map(|b| b / 8).unwrap_or(0),
            mask_pattern: self.mask_pattern,
            mask_penalty_score: self.mask_penalty_score,
            encoding_modes: self.encoding_modes,
            remaining_capacity_bits: self.remaining_capacity_bits,
        }
    }

    /// Returns diagnostic stats for this code: dark-module ratio and the split
    /// between functional and data modules. Combine with [`QrCode::info`] for
    /// version / capacity. Computed on demand (scans the grid).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::new(b"hello").unwrap();
    /// let a = code.analyze();
    /// assert!(a.dark_ratio() > 0.0 && a.dark_ratio() < 1.0);
    /// assert_eq!(a.functional_modules() + a.data_modules(), code.width() * code.width());
    /// ```
    #[must_use]
    pub fn analyze(&self) -> Analysis {
        let total = self.width * self.width;
        let dark = self.content.iter().filter(|c| **c == Color::Dark).count();
        let functional = match canvas::functional_module_count(self.version) {
            Some(count) if self.width == self.version.width().as_usize() => count,
            _ => (0..self.width).map(|y| (0..self.width).filter(|x| self.is_functional(*x, y)).count()).sum::<usize>(),
        };
        Analysis {
            dark_ratio: if total == 0 { 0.0 } else { dark as f64 / total as f64 },
            functional_modules: functional,
            data_modules: total - functional,
        }
    }

    /// Checks whether a module at coordinate (x, y) is a functional module or
    /// not.
    pub fn is_functional(&self, x: usize, y: usize) -> bool {
        let x = x.try_into().expect("coordinate is too large for QR code");
        let y = y.try_into().expect("coordinate is too large for QR code");
        canvas::is_functional(self.version, self.version.width(), x, y)
    }

    /// Converts the QR code into a human-readable string. This is mainly for
    /// debugging only.
    pub fn to_debug_str(&self, on_char: char, off_char: char) -> String {
        self.render().quiet_zone(false).dark_color(on_char).light_color(off_char).build()
    }

    /// Returns the module colors as a borrowed slice — no allocation. Use this
    /// in preference to [`to_colors`](Self::to_colors) when you only need to
    /// read the modules.
    ///
    /// The slice is row-major, with `width() * width()` entries and no quiet
    /// zone.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::new(b"hi").unwrap();
    /// let colors = code.colors();
    /// assert_eq!(colors.len(), code.width() * code.width());
    /// ```
    pub fn colors(&self) -> &[Color] {
        &self.content
    }

    /// Returns a borrowed, read-only module-grid view.
    ///
    /// This is the facade-friendly [`ModuleSource`] adapter for APIs that accept
    /// a borrowed QR module source without needing ownership of the full
    /// [`QrCode`].
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::{ModuleSource, QrCode};
    ///
    /// let code = QrCode::new(b"hi").unwrap();
    /// let view = code.module_view();
    /// assert_eq!(view.width(), code.width());
    /// assert_eq!(view.modules(), code.colors());
    /// ```
    #[must_use]
    pub fn module_view(&self) -> ModuleView<'_> {
        ModuleView::new(&self.content, self.width).expect("QrCode stores a non-empty square module grid")
    }

    /// Returns a borrowed QR symbol view with module data and metadata.
    ///
    /// Unlike [`to_colors`](Self::to_colors), this does not allocate or clone
    /// the module grid. It is useful for renderers and analyzers that accept a
    /// [`QrSymbol`] and need version/error-correction metadata in addition to
    /// read-only module access.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::{ModuleSource, QrCode, QrSymbol};
    ///
    /// let code = QrCode::new(b"hi").unwrap();
    /// let borrowed = code.as_ref();
    /// assert_eq!(borrowed.version(), code.version());
    /// assert_eq!(borrowed.modules(), code.colors());
    /// ```
    #[must_use]
    pub fn as_ref(&self) -> QrCodeRef<'_> {
        QrCodeRef::new(&self.content, self.width, self.version, self.ec_level)
            .expect("QrCode stores a non-empty square module grid")
    }

    /// Converts the QR code to a vector of colors.
    pub fn to_colors(&self) -> Vec<Color> {
        self.content.clone()
    }

    /// Converts the QR code to a vector of colors.
    pub fn into_colors(self) -> Vec<Color> {
        self.content
    }

    /// Renders the QR code into an image. The result is an image builder, which
    /// you may do some additional configuration before copying it into a
    /// concrete image.
    ///  Note: the`image` crate itself also provides method to rotate the image,
    /// or overlay a logo on top of the QR code.
    /// # Examples
    ///
    #[cfg_attr(feature = "image", doc = " ```rust")]
    #[cfg_attr(not(feature = "image"), doc = " ```ignore")]
    /// # use qrcode_rs::QrCode;
    /// # use image::Rgb;
    ///
    /// let image = QrCode::new(b"hello").unwrap()
    ///                     .render()
    ///                     .dark_color(Rgb([0, 0, 128]))
    ///                     .light_color(Rgb([224, 224, 224])) // adjust colors
    ///                     .quiet_zone(false)          // disable quiet zone (white border)
    ///                     .min_dimensions(300, 300)   // sets minimum image size
    ///                     .build();
    /// ```
    ///
    pub fn render<P: Pixel>(&self) -> Renderer<'_, P> {
        Renderer::from_symbol(self)
    }

    /// Returns the render builder for this QR code.
    ///
    /// This is an explicit builder-style alias for [`render`](Self::render),
    /// useful when code wants the construction and rendering paths to read the
    /// same way (`QrCode::builder(...).build()?.render_builder::<P>()...`).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let text = QrCode::new(b"hello").unwrap()
    ///     .render_builder::<char>()
    ///     .dark_color('#')
    ///     .quiet_zone(false)
    ///     .module_dimensions(1, 1)
    ///     .build();
    ///
    /// assert!(text.contains('#'));
    /// ```
    pub fn render_builder<P: Pixel>(&self) -> Renderer<'_, P> {
        self.render()
    }

    /// Renders the QR code on Tokio's blocking thread pool.
    ///
    /// This opt-in async helper is available with the `async` feature. It clones
    /// the compact module grid and performs the synchronous render work inside
    /// [`tokio::task::spawn_blocking`], so callers running inside a Tokio
    /// runtime do not execute CPU-heavy rendering on the async worker thread.
    ///
    /// # Errors
    ///
    /// Returns [`tokio::task::JoinError`] if the blocking task is cancelled or
    /// panics.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::new(b"hello").unwrap();
    /// let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    /// let text = runtime.block_on(code.render_async::<char>()).unwrap();
    /// assert!(!text.is_empty());
    /// ```
    #[cfg(feature = "async")]
    #[cfg_attr(docsrs, doc(cfg(feature = "async")))]
    pub async fn render_async<P>(&self) -> Result<P::Image, tokio::task::JoinError>
    where
        P: Pixel + Send + 'static,
        P::Image: Send + 'static,
    {
        let code = self.clone();
        tokio::task::spawn_blocking(move || code.render::<P>().build()).await
    }

    /// Encodes raw input through a named plugin encoder.
    ///
    /// This is the encoder-side counterpart to [`QrCode::render_with`]: it
    /// looks up `encoder_name` in `registry`, builds the dynamic encoder with
    /// `config`, and returns the encoder's type-erased output.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::EncoderNotFound`] when no encoder is registered
    /// with `encoder_name`, or another [`PluginError`] returned by the encoder.
    pub fn encode_with(
        registry: &PluginRegistry,
        encoder_name: &str,
        input: &[u8],
        config: &EncodeConfig,
    ) -> Result<EncodedOutput, PluginError> {
        registry.build_encoder(encoder_name, config)?.encode(input)
    }

    /// Renders the QR code through a named plugin renderer.
    ///
    /// Validates this QR code's module grid and applies registered
    /// [`PostProcessor`] values in registration order before looking up the
    /// dynamic renderer and validating its configuration.
    ///
    /// With no postprocessors, the renderer borrows the original modules.
    /// Registered postprocessors operate on a private mutable [`ModuleGrid`]
    /// copy, leaving this QR code unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::RendererNotFound`] when no renderer is registered
    /// with `renderer_name`, or another [`PluginError`] from grid construction,
    /// postprocessing, or rendering.
    pub fn render_with(
        &self,
        registry: &PluginRegistry,
        renderer_name: &str,
        config: &RenderConfig,
    ) -> Result<RenderOutput, PluginError> {
        if registry.postprocessors().is_empty() {
            let modules = ModuleView::new(&self.content, self.width).ok_or(PluginError::InvalidModuleGrid)?;
            return registry.build_renderer(renderer_name, config)?.render(&modules);
        }
        let mut modules = ModuleGrid::new(self.content.clone(), self.width, self.width)?;
        registry.process_modules(&mut modules)?;
        registry.build_renderer(renderer_name, config)?.render(&modules)
    }

    /// Binds this QR code to a plugin registry for fluent plugin rendering.
    ///
    /// The returned view borrows both values and delegates to
    /// [`QrCode::render_with`], so it has the same deterministic, explicit
    /// registry behavior without introducing global plugin state.
    pub fn with_plugins<'a>(&'a self, registry: &'a PluginRegistry) -> QrCodePlugins<'a> {
        QrCodePlugins { code: self, registry }
    }
}

impl QrCode {
    /// Creates a [`QrCodeBuilder`] for configuring and constructing a QR code.
    ///
    /// This is an ergonomic alternative to the `with_*` constructors. The
    /// builder uses the same encoding paths, so its output is identical to the
    /// equivalent constructor.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::{QrCode, EcLevel};
    ///
    /// let code = QrCode::builder(b"https://example.com")
    ///     .ec_level(EcLevel::H)
    ///     .build()
    ///     .unwrap();
    /// # let _ = code;
    /// ```
    pub fn builder<D: AsRef<[u8]>>(data: D) -> QrCodeBuilder<D> {
        QrCodeBuilder::new(data)
    }

    /// Returns an iterator yielding one [`Row`] of modules at a time.
    ///
    /// Each row iterates over the module [`Color`]s from left to right. The
    /// quiet zone is *not* included.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::new(b"hi").unwrap();
    /// for row in code.rows() {
    ///     for color in row {
    ///         # let _ = color;
    ///     }
    /// }
    /// ```
    pub fn rows(&self) -> Rows<'_> {
        Rows { code: self, y: 0 }
    }

    /// Returns an iterator over the `(x, y)` coordinates of every dark module,
    /// convenient for custom rendering. The quiet zone is *not* included.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::new(b"hi").unwrap();
    /// let dark_count = code.dark_modules().count();
    /// # let _ = dark_count;
    /// ```
    pub fn dark_modules(&self) -> DarkModules<'_> {
        DarkModules { code: self, idx: 0 }
    }

    /// Encodes a URL, using high error correction (robust to print damage).
    ///
    /// # Errors
    ///
    /// Returns an error only if the URL is too long to encode.
    pub fn for_url<D: AsRef<[u8]>>(url: D) -> QrResult<Self> {
        Self::with_error_correction_level(url, EcLevel::H)
    }

    /// Encodes plain text at the default (medium) error correction level.
    ///
    /// # Errors
    ///
    /// Returns an error only if the text is too long to encode.
    pub fn for_text<D: AsRef<[u8]>>(text: D) -> QrResult<Self> {
        Self::new(text)
    }

    /// Encodes a WiFi configuration that most phone cameras will offer to join.
    ///
    /// `auth` is one of `WPA`, `WEP` or `nopass`. Special characters in the
    /// SSID/password are backslash-escaped per the WiFi QR specification.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting payload is too long to encode.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::for_wifi("MyNetwork", "p\\a;ss", "WPA").unwrap();
    /// # let _ = code;
    /// ```
    pub fn for_wifi(ssid: &str, password: &str, auth: &str) -> QrResult<Self> {
        Self::new(parse::wifi::encode_wifi(ssid, password, auth))
    }

    /// Encodes a minimal vCard 3.0 contact card.
    ///
    /// # Errors
    ///
    /// Returns an error if the resulting payload is too long to encode.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::for_vcard("John Doe", "+1234567890", "john@example.com").unwrap();
    /// # let _ = code;
    /// ```
    pub fn for_vcard(name: &str, phone: &str, email: &str) -> QrResult<Self> {
        Self::new(parse::vcard::encode_vcard(name, phone, email))
    }

    /// Encodes a GS1 data carrier (FNC1 in first position), e.g. a GTIN /
    /// application-identifier payload such as
    /// `"010491234512345915970331301234561842"`. Uses medium error correction
    /// and the smallest fitting version.
    ///
    /// # Errors
    ///
    /// Returns an error if the data is too long to encode.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let code = QrCode::for_gs1("010491234512345915970331301234561842").unwrap();
    /// # let _ = code;
    /// ```
    pub fn for_gs1<D: AsRef<[u8]>>(data: D) -> QrResult<Self> {
        Self::encode_with_header(data.as_ref(), EcLevel::M, 4, bits::Bits::push_fnc1_first_position)
    }

    // Within each of the three normal QR tiers the character-count fields
    // have constant widths, so a version-independent prefix needs one plan
    // per tier and a single write of the selected bitstream.
    fn encode_with_header(
        data: &[u8],
        ec_level: EcLevel,
        header_bits: usize,
        write_header: impl FnOnce(&mut bits::Bits) -> QrResult<()>,
    ) -> QrResult<Self> {
        Self::validate_input_length(data)?;
        let segments = optimize::Parser::new(data).collect::<Vec<_>>();
        for checkpoint in [Version::Normal(9), Version::Normal(26), Version::Normal(40)] {
            let plan = optimize::optimize_segments(&segments, checkpoint);
            let len = optimize::total_encoded_len(&plan, checkpoint) + header_bits;
            if len <= bits::data_capacity_bits(checkpoint, ec_level)? {
                let version = bits::find_min_version(len, ec_level);
                let mut bits = bits::Bits::new(version);
                bits.reserve(bits.max_len(ec_level)?);
                write_header(&mut bits)?;
                debug_assert_eq!(bits.len(), header_bits);
                bits.push_segments(data, plan.into_iter())?;
                bits.push_terminator(ec_level)?;
                return Self::with_bits(bits, ec_level);
            }
        }
        Err(QrError::DataTooLong)
    }

    /// Splits `payload` across `symbols` QR codes (2..=16) using Structured
    /// Append (ISO/IEC 18004 §7.4), each at error-correction level `ec`. Every
    /// symbol is the smallest version that fits its chunk plus the 20-bit
    /// Structured Append header.
    ///
    /// This is a thin convenience over
    /// [`structured_append::StructuredAppend`]; see that type for the
    /// split and parity details, and [`structured_append::reassemble`]
    /// for recombining decoded symbols.
    ///
    /// # Errors
    ///
    /// Returns [`QrError::InvalidStructuredAppend`] if `symbols` is not in
    /// `2..=16`, or [`QrError::DataTooLong`] if a chunk cannot fit even version
    /// 40 at `ec`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::{EcLevel, QrCode};
    ///
    /// let codes = QrCode::structured_append(b"split across multiple symbols", 3, EcLevel::M)?;
    /// assert_eq!(codes.len(), 3);
    /// # Ok::<(), qrcode_rs::QrError>(())
    /// ```
    pub fn structured_append<D: AsRef<[u8]>>(payload: D, symbols: u8, ec: EcLevel) -> QrResult<Vec<Self>> {
        let sa = structured_append::StructuredAppend::new(symbols, payload.as_ref())?;
        sa.encode(ec)
    }

    /// Generates accessible alt text describing a QR code that encodes `data`.
    ///
    /// URLs are described as "linking to …"; other payloads as "containing: …".
    /// Use the result as the `alt` of an `<img>` or the `aria-label` of an inline
    /// SVG so assistive technology can describe the code without decoding it.
    ///
    /// This is an associated function (it does not require a constructed
    /// [`QrCode`]), so the input data does not need to be retained on the code.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// assert_eq!(QrCode::alt_text("https://example.com"), "QR code linking to https://example.com");
    /// assert_eq!(QrCode::alt_text("hello"), "QR code containing: hello");
    /// ```
    #[must_use]
    pub fn alt_text<D: AsRef<[u8]>>(data: D) -> String {
        let text = String::from_utf8_lossy(data.as_ref());
        if text.starts_with("http://") || text.starts_with("https://") {
            format!("QR code linking to {text}")
        } else {
            format!("QR code containing: {text}")
        }
    }

    /// Generates alt text with a custom formatter that receives the raw bytes.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use qrcode_rs::QrCode;
    ///
    /// let alt = QrCode::alt_text_custom("hello", |data| {
    ///     format!("A QR code with {} bytes", data.len())
    /// });
    /// assert_eq!(alt, "A QR code with 5 bytes");
    /// ```
    #[must_use]
    pub fn alt_text_custom<D: AsRef<[u8]>, F: FnOnce(&[u8]) -> String>(data: D, f: F) -> String {
        f(data.as_ref())
    }

    /// Encodes `data` forced into a single `mode` at a pinned version. Used by
    /// [`QrCodeBuilder::build`] when both a version and an encoding-mode hint
    /// are set.
    fn with_mode<D: AsRef<[u8]>>(data: D, version: Version, ec_level: EcLevel, mode: Mode) -> QrResult<Self> {
        let data = data.as_ref();
        Self::validate_input_length(data)?;
        let capacity = bits::data_capacity_bits(version, ec_level)?;
        let mut bits = bits::Bits::new(version);
        bits.reserve(capacity);
        match mode {
            Mode::Numeric => bits.push_numeric_data(data)?,
            Mode::Alphanumeric => bits.push_alphanumeric_data(data)?,
            Mode::Byte => bits.push_byte_data(data)?,
            Mode::Kanji => bits.push_kanji_data(data)?,
        }
        bits.push_terminator(ec_level)?;
        Self::with_bits(bits, ec_level)
    }

    /// Encodes `data` forced into a single `mode`, auto-selecting the smallest
    /// fitting version. Used by [`QrCodeBuilder::build`] when an encoding-mode
    /// hint is set without a pinned version. Returns the underlying error
    /// (e.g. [`QrError::InvalidCharacter`]) if the data is incompatible with the
    /// forced mode.
    fn with_mode_auto(data: &[u8], ec_level: EcLevel, mode: Mode, micro: bool) -> QrResult<Self> {
        Self::validate_input_length(data)?;
        let segment = optimize::Segment { mode, begin: 0, end: data.len() };
        if micro {
            let first = match mode {
                Mode::Numeric => 1,
                Mode::Alphanumeric => 2,
                Mode::Byte | Mode::Kanji => 3,
            };
            // M4 supports every Micro mode. Let the fixed-version writer
            // report the precise error if even the largest symbol cannot fit.
            let version = (first..4)
                .map(Version::Micro)
                .find(|&v| bits::data_capacity_bits(v, ec_level).is_ok_and(|cap| segment.encoded_len(v) <= cap))
                .unwrap_or(Version::Micro(4));
            return Self::with_mode(data, version, ec_level, mode);
        }
        for checkpoint in [Version::Normal(9), Version::Normal(26), Version::Normal(40)] {
            let len = segment.encoded_len(checkpoint);
            if len <= bits::data_capacity_bits(checkpoint, ec_level)? {
                return Self::with_mode(data, bits::find_min_version(len, ec_level), ec_level, mode);
            }
        }
        // Invalid input takes precedence over capacity in the mode writers.
        let invalid = match mode {
            Mode::Numeric => NumericMode::invalid_character(data),
            Mode::Alphanumeric => AlphanumericMode::invalid_character(data),
            Mode::Kanji => KanjiMode::invalid_character(data),
            Mode::Byte => None,
        };
        match invalid {
            Some((position, byte)) => Err(QrError::InvalidCharacter { position, byte }),
            None => Err(QrError::DataTooLong),
        }
    }

    fn validate_input_length(data: &[u8]) -> QrResult<()> {
        if data.len() > qrcode_core::DEFAULT_MAX_DATA_LENGTH { Err(QrError::DataTooLong) } else { Ok(()) }
    }
}

impl Index<(usize, usize)> for QrCode {
    type Output = Color;

    fn index(&self, (x, y): (usize, usize)) -> &Color {
        assert!(x < self.width && y < self.width, "module coordinates out of bounds");
        let index = y * self.width + x;
        &self.content[index]
    }
}

impl ModuleStorage for QrCode {
    fn get(&self, x: usize, y: usize) -> Color {
        self[(x, y)]
    }

    fn set(&mut self, x: usize, y: usize, color: Color) {
        assert!(x < self.width && y < self.width, "module coordinates out of bounds");
        let index = y * self.width + x;
        self.content[index] = color;
    }

    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.width
    }

    fn modules(&self) -> &[Color] {
        self.colors()
    }
}

impl QrSymbol for QrCode {
    fn version(&self) -> Version {
        self.version
    }

    fn error_correction_level(&self) -> EcLevel {
        self.ec_level
    }
}

#[cfg(test)]
mod resource_limit_boundary_tests {
    use super::{Color, EcLevel, Info, QrCode, QrError, QrResult, ResourceLimits, Version, bits};
    use alloc::{vec, vec::Vec};
    use core::cell::Cell;

    fn reference_with_limits(data: &[u8], limits: ResourceLimits) -> QrResult<QrCode> {
        limits.validate()?;
        #[cfg(feature = "std")]
        let started_at = std::time::Instant::now();
        if data.len() > limits.max_data_length {
            return Err(QrError::DataTooLong);
        }
        let max_version = match limits.max_version {
            Version::Normal(version) => version,
            Version::Micro(_) => return Err(QrError::InvalidResourceLimits),
        };
        let bits = bits::encode_auto_with_max_version(data, EcLevel::M, max_version)?;
        #[cfg(feature = "std")]
        if limits
            .encoding_timeout
            .is_some_and(|timeout_ms| started_at.elapsed() > std::time::Duration::from_millis(timeout_ms))
        {
            return Err(QrError::EncodingTimeout);
        }
        let code = QrCode::with_bits(bits, EcLevel::M)?;
        #[cfg(feature = "std")]
        if limits
            .encoding_timeout
            .is_some_and(|timeout_ms| started_at.elapsed() > std::time::Duration::from_millis(timeout_ms))
        {
            return Err(QrError::EncodingTimeout);
        }
        let width = u32::try_from(code.width()).map_err(|_| QrError::RenderSizeExceeded {
            width: u32::MAX,
            height: u32::MAX,
            max_width: limits.max_render_size.0,
            max_height: limits.max_render_size.1,
        })?;
        if width > limits.max_render_size.0 || width > limits.max_render_size.1 {
            return Err(QrError::RenderSizeExceeded {
                width,
                height: width,
                max_width: limits.max_render_size.0,
                max_height: limits.max_render_size.1,
            });
        }
        Ok(code)
    }

    fn representation(result: QrResult<QrCode>) -> Result<(Version, Vec<Color>, Info), QrError> {
        result.map(|code| (code.version(), code.to_colors(), code.info()))
    }

    struct CountedInput<'a> {
        data: &'a [u8],
        calls: &'a Cell<usize>,
    }

    impl AsRef<[u8]> for CountedInput<'_> {
        fn as_ref(&self) -> &[u8] {
            self.calls.set(self.calls.get() + 1);
            self.data
        }
    }

    #[test]
    fn malformed_limits_are_rejected_before_borrowing_input() {
        for limits in [
            ResourceLimits::new(0, Version::Normal(0), (4096, 4096)),
            ResourceLimits::new(0, Version::Micro(1), (4096, 4096)),
            ResourceLimits::new(0, Version::Normal(40), (0, 1)),
            ResourceLimits::new(0, Version::Normal(40), (1, 0)),
            ResourceLimits::new(0, Version::Normal(40), (1, 1)).with_encoding_timeout_millis(0),
        ] {
            let calls = Cell::new(0);
            assert_eq!(
                QrCode::with_limits(CountedInput { data: b"too long", calls: &calls }, limits).err(),
                Some(QrError::InvalidResourceLimits)
            );
            assert_eq!(calls.get(), 0);
        }
    }

    #[test]
    fn valid_limits_borrow_input_once_on_success_and_rejection_paths() {
        for limits in [
            ResourceLimits::default(),
            ResourceLimits::new(3, Version::Normal(40), (4096, 4096)),
            ResourceLimits::new(64, Version::Normal(40), (1, 1)),
            ResourceLimits::new(64, Version::Normal(40), (4096, 4096)).with_encoding_timeout_millis(u64::MAX),
        ] {
            let calls = Cell::new(0);
            let _ = QrCode::with_limits(CountedInput { data: b"hello", calls: &calls }, limits);
            assert_eq!(calls.get(), 1);
        }
    }

    #[test]
    fn custom_large_input_budgets_keep_the_conservative_qr_ceiling_and_error_priority() {
        let oversized = vec![b'1'; qrcode_core::DEFAULT_MAX_DATA_LENGTH + 1];
        let limits = ResourceLimits::new(usize::MAX, Version::Normal(40), (1, 1));
        assert_eq!(QrCode::with_limits(&oversized, limits).err(), Some(QrError::DataTooLong));
        assert_eq!(reference_with_limits(&oversized, limits).err(), Some(QrError::DataTooLong));

        let stricter = ResourceLimits::new(2, Version::Normal(40), (1, 1));
        assert_eq!(QrCode::with_limits(b"123", stricter).err(), Some(QrError::DataTooLong));
    }

    #[test]
    fn version_rejection_still_precedes_module_size_rejection() {
        let limits = ResourceLimits::new(qrcode_core::DEFAULT_MAX_DATA_LENGTH, Version::Normal(1), (1, 1));
        assert_eq!(QrCode::with_limits([0_u8; 100], limits).err(), Some(QrError::DataTooLong));
    }

    #[test]
    fn untimed_module_size_rejection_checks_both_axes_and_matches_old_geometry() {
        for max_render_size in [(20, 40), (40, 20), (20, 20)] {
            let limits = ResourceLimits::new(64, Version::Normal(40), max_render_size);
            let expected = QrError::RenderSizeExceeded {
                width: 21,
                height: 21,
                max_width: max_render_size.0,
                max_height: max_render_size.1,
            };
            assert_eq!(QrCode::with_limits(b"hello", limits).err(), Some(expected));
            assert_eq!(reference_with_limits(b"hello", limits).err(), Some(expected));
        }
    }

    #[test]
    fn successful_limits_preserve_old_modules_and_encoding_metadata() {
        let payloads =
            [Vec::new(), b"hello".to_vec(), b"123ABC\x93\x5f".to_vec(), (0_u8..=255).collect(), vec![b'1'; 5_000]];
        for data in payloads {
            for limits in [
                ResourceLimits::default(),
                ResourceLimits::new(usize::MAX, Version::Normal(40), (4096, 4096)),
                ResourceLimits::default().with_encoding_timeout_millis(u64::MAX),
            ] {
                let actual = representation(QrCode::with_limits(&data, limits));
                assert!(actual.is_ok());
                assert_eq!(actual, representation(reference_with_limits(&data, limits)));
            }
        }
        let empty_limit = ResourceLimits::new(0, Version::Normal(40), (4096, 4096));
        assert_eq!(
            representation(QrCode::with_limits([], empty_limit)),
            representation(reference_with_limits(&[], empty_limit))
        );
    }

    #[cfg(feature = "std")]
    struct SlowInput<'a>(CountedInput<'a>);

    #[cfg(feature = "std")]
    impl AsRef<[u8]> for SlowInput<'_> {
        fn as_ref(&self) -> &[u8] {
            std::thread::sleep(std::time::Duration::from_millis(20));
            self.0.as_ref()
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn enabled_timeout_still_counts_input_borrowing_and_precedes_geometry_errors() {
        let calls = Cell::new(0);
        let limits = ResourceLimits::new(64, Version::Normal(40), (1, 1)).with_encoding_timeout_millis(1);
        let input = SlowInput(CountedInput { data: b"hello", calls: &calls });
        assert_eq!(QrCode::with_limits(input, limits).err(), Some(QrError::EncodingTimeout));
        assert_eq!(calls.get(), 1);
    }

    #[cfg(feature = "std")]
    #[test]
    fn impossible_input_still_precedes_an_elapsed_timeout() {
        let calls = Cell::new(0);
        let oversized = vec![b'1'; qrcode_core::DEFAULT_MAX_DATA_LENGTH + 1];
        let limits = ResourceLimits::new(usize::MAX, Version::Normal(40), (1, 1)).with_encoding_timeout_millis(1);
        let input = SlowInput(CountedInput { data: &oversized, calls: &calls });
        assert_eq!(QrCode::with_limits(input, limits).err(), Some(QrError::DataTooLong));
        assert_eq!(calls.get(), 1);
    }

    #[cfg(not(feature = "std"))]
    #[test]
    fn no_std_timeout_settings_keep_the_original_untimed_result() {
        let limits = ResourceLimits::default().with_encoding_timeout_millis(1);
        assert_eq!(
            representation(QrCode::with_limits(b"hello", limits)),
            representation(reference_with_limits(b"hello", limits))
        );
    }
}

#[cfg(test)]
mod module_coordinate_tests {
    use super::{Color, EcLevel, ModuleSource, ModuleStorage, QrCode, Version};

    #[test]
    fn valid_module_coordinates_match_row_major_storage_for_normal_and_micro_symbols() {
        for (version, ec_level) in [(Version::Normal(1), EcLevel::M), (Version::Micro(1), EcLevel::L)] {
            let mut code = QrCode::with_version(b"1", version, ec_level).unwrap();
            for y in 0..code.width() {
                for x in 0..code.width() {
                    let expected = code.colors()[y * code.width() + x];
                    assert_eq!(code[(x, y)], expected);
                    assert_eq!(ModuleSource::get(&code, x, y), expected);
                    assert_eq!(ModuleStorage::get(&code, x, y), expected);
                    ModuleStorage::set(&mut code, x, y, !expected);
                    assert_eq!(code[(x, y)], !expected);
                    ModuleStorage::set(&mut code, x, y, expected);
                }
            }
        }
    }

    #[test]
    #[should_panic(expected = "module coordinates out of bounds")]
    fn indexing_cannot_alias_the_next_row() {
        let code = QrCode::new(b"coordinates").unwrap();
        let _ = code[(code.width(), 0)];
    }

    #[test]
    #[should_panic(expected = "module coordinates out of bounds")]
    fn indexing_rejects_a_row_past_the_grid() {
        let code = QrCode::new(b"coordinates").unwrap();
        let _ = code[(0, code.width())];
    }

    #[test]
    #[should_panic(expected = "module coordinates out of bounds")]
    fn indexing_rejects_large_coordinates_before_offset_arithmetic() {
        let code = QrCode::new(b"coordinates").unwrap();
        let _ = code[(usize::MAX, usize::MAX)];
    }

    #[test]
    #[should_panic(expected = "module coordinates out of bounds")]
    fn module_source_access_cannot_alias_the_next_row() {
        let code = QrCode::new(b"coordinates").unwrap();
        let _ = ModuleSource::get(&code, code.width(), 0);
    }

    #[test]
    #[should_panic(expected = "module coordinates out of bounds")]
    fn module_storage_access_rejects_a_row_past_the_grid() {
        let code = QrCode::new(b"coordinates").unwrap();
        let _ = ModuleStorage::get(&code, 0, code.width());
    }

    #[test]
    #[should_panic(expected = "module coordinates out of bounds")]
    fn module_storage_write_cannot_alias_the_next_row() {
        let mut code = QrCode::new(b"coordinates").unwrap();
        let width = code.width();
        ModuleStorage::set(&mut code, width, 0, Color::Light);
    }

    #[cfg(feature = "std")]
    #[test]
    fn rejected_module_writes_leave_the_entire_grid_unchanged() {
        let mut code = QrCode::new(b"coordinates").unwrap();
        let original = code.to_colors();
        let width = code.width();
        for (x, y) in [(width, 0), (0, width), (usize::MAX, 0), (0, usize::MAX)] {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ModuleStorage::set(&mut code, x, y, Color::Light);
            }));
            assert!(result.is_err());
            assert_eq!(code.colors(), original.as_slice());
        }
    }
}

#[cfg(test)]
mod plugin_borrowed_render_tests {
    use super::{
        Color, DynRenderer, EcLevel, ModuleGrid, ModuleSource, ModuleStorage, PluginError, PluginRegistry,
        PostProcessor, QrCode, RenderConfig, RenderOutput, RendererFactory, Version,
    };
    use alloc::{boxed::Box, vec::Vec};

    fn reference_render_with(
        code: &QrCode,
        registry: &PluginRegistry,
        renderer_name: &str,
        config: &RenderConfig,
    ) -> Result<RenderOutput, PluginError> {
        let mut modules = ModuleGrid::new(code.content.clone(), code.width, code.width)?;
        registry.process_modules(&mut modules)?;
        registry.build_renderer(renderer_name, config)?.render(&modules)
    }

    #[derive(Clone, Copy)]
    struct InspectRenderer {
        original_pointer: usize,
        expect_borrowed: bool,
        expected_first: Color,
    }

    impl DynRenderer for InspectRenderer {
        fn render(&self, source: &dyn ModuleSource) -> Result<RenderOutput, PluginError> {
            let modules = source.modules();
            assert_eq!(modules.as_ptr() as usize == self.original_pointer, self.expect_borrowed);
            assert_eq!(modules[0], self.expected_first);
            Ok(RenderOutput::Bytes(modules.iter().map(|color| *color as u8).collect()))
        }
    }

    impl RendererFactory for InspectRenderer {
        fn build(&self, _config: &RenderConfig) -> Box<dyn DynRenderer> {
            Box::new(*self)
        }
    }

    struct FlipFirst;

    impl PostProcessor for FlipFirst {
        fn process(&self, modules: &mut dyn ModuleStorage) -> Result<(), PluginError> {
            modules.set(0, 0, !modules.get(0, 0));
            Ok(())
        }
    }

    struct FailPostprocessor;

    impl PostProcessor for FailPostprocessor {
        fn process(&self, _modules: &mut dyn ModuleStorage) -> Result<(), PluginError> {
            Err(PluginError::PostProcessFailed("first processor failed".into()))
        }
    }

    #[test]
    fn unprocessed_plugin_renderers_borrow_the_original_normal_and_micro_modules() {
        for (version, ec_level) in
            [(Version::Normal(1), EcLevel::M), (Version::Normal(40), EcLevel::L), (Version::Micro(1), EcLevel::L)]
        {
            let code = QrCode::with_version(b"1", version, ec_level).unwrap();
            let mut registry = PluginRegistry::new();
            registry.register_renderer(
                "inspect",
                Box::new(InspectRenderer {
                    original_pointer: code.content.as_ptr() as usize,
                    expect_borrowed: true,
                    expected_first: code.content[0],
                }),
            );
            let expected = RenderOutput::Bytes(code.content.iter().map(|color| *color as u8).collect());
            assert_eq!(code.render_with(&registry, "inspect", &RenderConfig::new()), Ok(expected));
        }
    }

    #[test]
    fn registered_postprocessors_keep_the_private_owned_grid_and_original_symbol() {
        let code = QrCode::new(b"private processing").unwrap();
        let original = code.to_colors();
        let mut registry = PluginRegistry::new();
        registry.register_postprocessor(Box::new(FlipFirst));
        registry.register_renderer(
            "inspect",
            Box::new(InspectRenderer {
                original_pointer: code.content.as_ptr() as usize,
                expect_borrowed: false,
                expected_first: !original[0],
            }),
        );
        let actual = code.render_with(&registry, "inspect", &RenderConfig::new()).unwrap();
        let mut expected = original.iter().map(|color| *color as u8).collect::<Vec<_>>();
        expected[0] = (!original[0]) as u8;
        assert_eq!(actual, RenderOutput::Bytes(expected));
        assert_eq!(code.colors(), original.as_slice());
    }

    #[test]
    fn borrowed_plugin_views_preserve_old_plain_text_payloads_and_styles() {
        let mut registry = PluginRegistry::new();
        registry.register_plugin(&crate::render::plugin::PlainTextRendererPlugin);
        let name = crate::render::plugin::PlainTextRendererPlugin::RENDERER_NAME;
        for (version, ec_level) in
            [(Version::Normal(1), EcLevel::M), (Version::Normal(40), EcLevel::L), (Version::Micro(1), EcLevel::L)]
        {
            let code = QrCode::with_version(b"1", version, ec_level).unwrap();
            for config in [
                RenderConfig::new(),
                RenderConfig::new().with_option("dark", "X").with_option("light", ".").with_option("quiet_zone", "0"),
                RenderConfig::new().with_option("dark", "界").with_option("light", ".").with_option("quiet_zone", "2"),
            ] {
                assert_eq!(
                    code.render_with(&registry, name, &config),
                    reference_render_with(&code, &registry, name, &config)
                );
            }
        }
    }

    #[test]
    fn malformed_geometry_keeps_the_original_error_before_renderer_lookup_or_configuration() {
        let code = QrCode::new(b"geometry").unwrap();
        let empty = PluginRegistry::new();
        let mut configured = PluginRegistry::new();
        configured.register_plugin(&crate::render::plugin::PlainTextRendererPlugin);
        let name = crate::render::plugin::PlainTextRendererPlugin::RENDERER_NAME;
        let bad_config = RenderConfig::new().with_option("dark", "multiple");
        for bad_width in [0, code.width, usize::MAX] {
            let mut invalid = code.clone();
            invalid.width = bad_width;
            invalid.content.clear();
            for registry in [&empty, &configured] {
                assert_eq!(invalid.render_with(registry, name, &bad_config), Err(PluginError::InvalidModuleGrid));
                assert_eq!(
                    invalid.render_with(registry, name, &bad_config),
                    reference_render_with(&invalid, registry, name, &bad_config)
                );
            }
        }
    }

    #[test]
    fn processor_errors_keep_priority_over_missing_renderer_and_invalid_configuration() {
        let code = QrCode::new(b"priority").unwrap();
        for register_renderer in [false, true] {
            let mut registry = PluginRegistry::new();
            registry.register_postprocessor(Box::new(FailPostprocessor));
            if register_renderer {
                registry.register_plugin(&crate::render::plugin::PlainTextRendererPlugin);
            }
            let config = RenderConfig::new().with_option("dark", "multiple");
            let name = crate::render::plugin::PlainTextRendererPlugin::RENDERER_NAME;
            assert_eq!(
                code.render_with(&registry, name, &config),
                Err(PluginError::PostProcessFailed("first processor failed".into()))
            );
        }
    }

    struct FailRenderer;

    impl DynRenderer for FailRenderer {
        fn render(&self, _source: &dyn ModuleSource) -> Result<RenderOutput, PluginError> {
            Err(PluginError::RenderFailed("renderer failed".into()))
        }
    }

    impl RendererFactory for FailRenderer {
        fn build(&self, _config: &RenderConfig) -> Box<dyn DynRenderer> {
            Box::new(Self)
        }
    }

    #[test]
    fn borrowed_plugin_path_propagates_configuration_and_renderer_errors() {
        let code = QrCode::new(b"failures").unwrap();
        let mut registry = PluginRegistry::new();
        registry.register_plugin(&crate::render::plugin::PlainTextRendererPlugin);
        registry.register_renderer("failure", Box::new(FailRenderer));
        let config = RenderConfig::new().with_option("dark", "multiple");
        let name = crate::render::plugin::PlainTextRendererPlugin::RENDERER_NAME;
        assert!(matches!(code.render_with(&registry, name, &config), Err(PluginError::InvalidConfig(_))));
        assert_eq!(
            code.render_with(&registry, "failure", &RenderConfig::new()),
            Err(PluginError::RenderFailed("renderer failed".into()))
        );
    }
}

//------------------------------------------------------------------------------
//{{{ Encoder adapters

/// Encoder adapter for automatically sized normal QR codes.
///
/// This is the trait-friendly counterpart to
/// [`QrCode::with_error_correction_level`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoEncoder {
    ec_level: EcLevel,
}

impl AutoEncoder {
    /// Creates an encoder with the given error-correction level.
    #[must_use]
    pub const fn new(ec_level: EcLevel) -> Self {
        Self { ec_level }
    }

    /// Returns the configured error-correction level.
    #[must_use]
    pub const fn ec_level(&self) -> EcLevel {
        self.ec_level
    }
}

impl Default for AutoEncoder {
    fn default() -> Self {
        Self { ec_level: EcLevel::M }
    }
}

impl Encoder for AutoEncoder {
    type Output = QrCode;
    type Error = QrError;

    fn encode(&self, input: &[u8]) -> QrResult<QrCode> {
        QrCode::encode_auto(input, self.ec_level)
    }
}

/// Encoder adapter for automatically sized Micro QR codes.
///
/// This is the trait-friendly counterpart to
/// [`QrCode::micro_with_error_correction_level`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicroEncoder {
    ec_level: EcLevel,
}

impl MicroEncoder {
    /// Creates a Micro QR encoder with the given error-correction level.
    #[must_use]
    pub const fn new(ec_level: EcLevel) -> Self {
        Self { ec_level }
    }

    /// Returns the configured error-correction level.
    #[must_use]
    pub const fn ec_level(&self) -> EcLevel {
        self.ec_level
    }
}

impl Default for MicroEncoder {
    fn default() -> Self {
        Self { ec_level: EcLevel::M }
    }
}

impl Encoder for MicroEncoder {
    type Output = QrCode;
    type Error = QrError;

    fn encode(&self, input: &[u8]) -> QrResult<QrCode> {
        QrCode::encode_auto_micro(input, self.ec_level)
    }
}

/// Encoder adapter for a pinned [`Version`] and [`EcLevel`].
///
/// This is the trait-friendly counterpart to [`QrCode::with_version`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VersionEncoder {
    version: Version,
    ec_level: EcLevel,
}

impl VersionEncoder {
    /// Creates an encoder for a specific version and error-correction level.
    #[must_use]
    pub const fn new(version: Version, ec_level: EcLevel) -> Self {
        Self { version, ec_level }
    }

    /// Returns the configured version.
    #[must_use]
    pub const fn version(&self) -> Version {
        self.version
    }

    /// Returns the configured error-correction level.
    #[must_use]
    pub const fn ec_level(&self) -> EcLevel {
        self.ec_level
    }
}

impl Encoder for VersionEncoder {
    type Output = QrCode;
    type Error = QrError;

    fn encode(&self, input: &[u8]) -> QrResult<QrCode> {
        QrCode::encode_with_version(input, self.version, self.ec_level)
    }
}

/// Encoder adapter for a compile-time checked normal QR version and [`EcLevel`].
///
/// This is the trait-friendly counterpart to
/// [`QrCode::with_const_version`]. `N` must be in `1..=40`.
///
/// ```rust
/// use qrcode_rs::{ConstVersionEncoder, EcLevel, Encoder, Version};
///
/// let code = ConstVersionEncoder::<5>::new(EcLevel::M).encode(b"Some data").unwrap();
/// assert_eq!(code.version(), Version::Normal(5));
/// ```
///
/// ```compile_fail
/// use qrcode_rs::{ConstVersionEncoder, EcLevel};
///
/// const INVALID: ConstVersionEncoder<0> = ConstVersionEncoder::<0>::new(EcLevel::M);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConstVersionEncoder<const N: i16> {
    ec_level: EcLevel,
}

impl<const N: i16> ConstVersionEncoder<N> {
    /// Creates an encoder for fixed normal QR version `N`.
    #[must_use]
    pub const fn new(ec_level: EcLevel) -> Self {
        let _ = ConstVersion::<N>::VALUE;
        Self { ec_level }
    }

    /// Returns the compile-time checked dynamic version value.
    #[must_use]
    pub const fn version(&self) -> Version {
        ConstVersion::<N>::VALUE
    }

    /// Returns the configured error-correction level.
    #[must_use]
    pub const fn ec_level(&self) -> EcLevel {
        self.ec_level
    }
}

impl<const N: i16> Encoder for ConstVersionEncoder<N> {
    type Output = QrCode;
    type Error = QrError;

    fn encode(&self, input: &[u8]) -> QrResult<QrCode> {
        QrCode::encode_with_version(input, ConstVersion::<N>::VALUE, self.ec_level)
    }
}

//}}}

//------------------------------------------------------------------------------
//{{{ QrCodeBuilder

/// A builder for [`QrCode`], offering ergonomic, chainable configuration.
///
/// Construct one with [`QrCode::builder`]. The builder delegates to the
/// existing constructors, so its output is identical to calling them directly.
#[derive(Clone, Debug)]
pub struct QrCodeBuilder<D: AsRef<[u8]>> {
    data: D,
    ec_level: EcLevel,
    version: Option<Version>,
    micro: bool,
    mode_hint: Option<Mode>,
}

impl<D: AsRef<[u8]>> QrCodeBuilder<D> {
    fn new(data: D) -> Self {
        Self { data, ec_level: EcLevel::M, version: None, micro: false, mode_hint: None }
    }

    /// Sets the error correction level (default [`EcLevel::M`]).
    #[must_use]
    pub fn ec_level(mut self, ec_level: EcLevel) -> Self {
        self.ec_level = ec_level;
        self
    }

    /// Pins a specific QR [`Version`]. When set, `build()` behaves like
    /// [`QrCode::with_version`]. If [`micro`](Self::micro) is also set, the
    /// explicit version takes precedence.
    #[must_use]
    pub fn version(mut self, version: Version) -> Self {
        self.version = Some(version);
        self
    }

    /// Requests a Micro QR code (the smallest fitting Micro version), behaving
    /// like [`QrCode::micro_with_error_correction_level`] when no explicit
    /// [`version`](Self::version) is set. A forced mode limits the search
    /// to Micro versions that support that mode.
    #[must_use]
    pub fn micro(mut self, yes: bool) -> Self {
        self.micro = yes;
        self
    }

    /// Hints the encoding [`Mode`] (e.g. [`Mode::Byte`]), bypassing automatic
    /// mode optimization. When a [`version`](Self::version) is also set it is
    /// used directly; otherwise the smallest fitting version for that mode is
    /// auto-selected.
    ///
    /// The selected mode validates the input when building the code.
    /// [`Mode::Kanji`] requires Shift-JIS pairs and [`Mode::Byte`] accepts any bytes.
    #[must_use]
    pub fn encoding_mode(mut self, mode: Mode) -> Self {
        self.mode_hint = Some(mode);
        self
    }

    /// Hints the encoding mode with a type-level [`EncodingMode`] marker.
    ///
    /// Unlike [`encoding_mode`](Self::encoding_mode), this validates `data`
    /// immediately and returns [`QrError::InvalidCharacter`] when the selected
    /// mode cannot represent it.
    ///
    /// ```rust
    /// use qrcode_rs::{NumericMode, QrCode, QrError, Version};
    ///
    /// let code = QrCode::builder(b"01234567")
    ///     .version(Version::Normal(1))
    ///     .encoding_mode_typed::<NumericMode>()
    ///     .unwrap()
    ///     .build()
    ///     .unwrap();
    /// assert_eq!(code.version(), Version::Normal(1));
    ///
    /// let err = QrCode::builder(b"12a")
    ///     .encoding_mode_typed::<NumericMode>()
    ///     .unwrap_err();
    /// assert_eq!(err, QrError::InvalidCharacter { position: 2, byte: b'a' });
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`QrError::InvalidCharacter`] with the first invalid byte when
    /// `data` is not valid for `M`.
    pub fn encoding_mode_typed<M: EncodingMode>(mut self) -> QrResult<Self> {
        if let Some((position, byte)) = M::invalid_character(self.data.as_ref()) {
            return Err(QrError::InvalidCharacter { position, byte });
        }
        self.mode_hint = Some(M::MODE);
        Ok(self)
    }

    /// Forces a specific encoding [`Mode`], bypassing automatic optimization.
    /// This is an alias for [`encoding_mode`](Self::encoding_mode), provided for
    /// familiarity with the QR-code vocabulary.
    #[must_use]
    pub fn force_mode(self, mode: Mode) -> Self {
        self.encoding_mode(mode)
    }

    /// Forces a type-level encoding mode after validating the input.
    ///
    /// This is an alias for [`encoding_mode_typed`](Self::encoding_mode_typed).
    ///
    /// # Errors
    ///
    /// Returns [`QrError::InvalidCharacter`] with the first invalid byte when
    /// `data` is not valid for `M`.
    pub fn force_mode_typed<M: EncodingMode>(self) -> QrResult<Self> {
        self.encoding_mode_typed::<M>()
    }

    /// Builds the [`QrCode`].
    ///
    /// # Errors
    ///
    /// Propagates any [`QrError`] from the underlying encoder
    /// (e.g. data too long, or an incompatible version / error-correction
    /// combination).
    pub fn build(self) -> QrResult<QrCode> {
        if let Some(version) = self.version {
            if let Some(mode) = self.mode_hint {
                return QrCode::with_mode(self.data, version, self.ec_level, mode);
            }
            return QrCode::with_version(self.data, version, self.ec_level);
        }
        if let Some(mode) = self.mode_hint {
            return QrCode::with_mode_auto(self.data.as_ref(), self.ec_level, mode, self.micro);
        }
        if self.micro {
            return QrCode::micro_with_error_correction_level(self.data, self.ec_level);
        }
        QrCode::with_error_correction_level(self.data, self.ec_level)
    }
}

impl<D: AsRef<[u8]>> Builder for QrCodeBuilder<D> {
    type Output = QrCode;
    type Error = QrError;

    fn build(self) -> QrResult<QrCode> {
        QrCodeBuilder::build(self)
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ QrCodeStream

/// Lazy iterator returned by [`QrCode::stream`] and
/// [`QrCode::stream_with_error_correction_level`].
#[derive(Clone, Debug)]
pub struct QrCodeStream<I> {
    inputs: I,
    ec_level: EcLevel,
}

impl<I> Iterator for QrCodeStream<I>
where
    I: Iterator,
    I::Item: AsRef<[u8]>,
{
    type Item = QrResult<QrCode>;

    fn next(&mut self) -> Option<Self::Item> {
        self.inputs.next().map(|input| QrCode::with_error_correction_level(input, self.ec_level))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inputs.size_hint()
    }
}

impl<I> FusedIterator for QrCodeStream<I>
where
    I: FusedIterator,
    I::Item: AsRef<[u8]>,
{
}

impl<I> ExactSizeIterator for QrCodeStream<I>
where
    I: ExactSizeIterator,
    I::Item: AsRef<[u8]>,
{
    fn len(&self) -> usize {
        self.inputs.len()
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ Batch render

/// A named output produced by [`BatchRender`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchRendered<T> {
    name: String,
    image: T,
}

impl<T> BatchRendered<T> {
    /// Creates a named batch-rendered output.
    #[must_use]
    pub fn new(name: impl Into<String>, image: T) -> Self {
        Self { name: name.into(), image }
    }

    /// Stable output name for this rendered item.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Borrow the rendered image payload.
    #[must_use]
    pub const fn image(&self) -> &T {
        &self.image
    }

    /// Consume this item and return only the rendered image payload.
    #[must_use]
    pub fn into_image(self) -> T {
        self.image
    }

    /// Consume this item into `(name, image)`.
    #[must_use]
    pub fn into_parts(self) -> (String, T) {
        (self.name, self.image)
    }
}

/// Builder for rendering a slice of [`QrCode`] values into stable, named
/// in-memory outputs.
#[derive(Clone)]
pub struct BatchRender<'a> {
    codes: &'a [QrCode],
    prefix: String,
    extension: String,
    start_index: usize,
    index_width: usize,
    quiet_zone: bool,
    module_dimensions: Option<(u32, u32)>,
}

impl<'a> BatchRender<'a> {
    /// Creates a batch-render builder for `codes`.
    #[must_use]
    pub fn new(codes: &'a [QrCode]) -> Self {
        Self {
            codes,
            prefix: "qr-".into(),
            extension: "bin".into(),
            start_index: 1,
            index_width: 4,
            quiet_zone: true,
            module_dimensions: None,
        }
    }

    /// Sets the output name prefix.
    #[must_use]
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Sets the output extension. A leading dot is accepted and stripped.
    ///
    /// Pass an empty string to omit the extension.
    #[must_use]
    pub fn extension(mut self, extension: impl Into<String>) -> Self {
        self.extension = extension.into();
        self
    }

    /// Sets the first numeric index used in generated names.
    ///
    /// Suffixes continue beyond `usize::MAX` without wrapping or repeating.
    #[must_use]
    pub const fn start_index(mut self, start_index: usize) -> Self {
        self.start_index = start_index;
        self
    }

    /// Sets the minimum zero-padded index width. The formatter accepts
    /// widths up to 65,535. Larger widths fail in [`Self::try_build`].
    #[must_use]
    pub const fn index_width(mut self, index_width: usize) -> Self {
        self.index_width = index_width;
        self
    }

    /// Sets whether rendered symbols include their quiet zone.
    #[must_use]
    pub const fn quiet_zone(mut self, quiet_zone: bool) -> Self {
        self.quiet_zone = quiet_zone;
        self
    }

    /// Sets fixed module dimensions for every rendered output.
    #[must_use]
    pub const fn module_dimensions(mut self, width: u32, height: u32) -> Self {
        self.module_dimensions = Some((width, height));
        self
    }

    /// Clears fixed module dimensions, returning to the renderer default.
    #[must_use]
    pub const fn default_module_dimensions(mut self) -> Self {
        self.module_dimensions = None;
        self
    }

    /// Render every code in order.
    ///
    /// # Panics
    ///
    /// Panics on any error from [`Self::try_build`].
    #[must_use]
    pub fn build<P: Pixel>(&self) -> Vec<BatchRendered<P::Image>> {
        self.try_build::<P>().unwrap_or_else(|err| panic!("{err}"))
    }

    /// Tries to render every code in order with the same names and settings as
    /// [`build`](Self::build).
    ///
    /// Collects the rendered outputs into memory. Rendering stops at the first
    /// error; successfully rendered earlier outputs are dropped on failure.
    ///
    /// # Errors
    ///
    /// Returns the first [`RenderError`](render::RenderError) in code
    /// order when a symbol has an invalid module grid, its configured geometry
    /// overflows, its index width exceeds 65,535, or the pixel backend rejects
    /// its output budget. Limits are checked before constructing the canvas.
    ///
    /// # Examples
    ///
    /// ```
    /// use qrcode_rs::QrCode;
    ///
    /// let codes = [QrCode::new(b"alpha").unwrap()];
    /// let rendered = QrCode::batch_render(&codes).extension("txt").try_build::<char>()?;
    /// assert_eq!(rendered[0].name(), "qr-0001.txt");
    /// # Ok::<(), qrcode_rs::render::RenderError>(())
    /// ```
    pub fn try_build<P: Pixel>(&self) -> Result<Vec<BatchRendered<P::Image>>, render::RenderError> {
        self.codes
            .iter()
            .enumerate()
            .map(|(offset, code)| {
                let mut renderer = Renderer::<P>::try_from_symbol(code)?;
                if self.index_width > usize::from(u16::MAX) {
                    return Err(render::RenderError::OutputTooLarge);
                }
                renderer.quiet_zone(self.quiet_zone);
                if let Some((width, height)) = self.module_dimensions {
                    renderer.module_dimensions(width, height);
                }
                let image = renderer.try_build()?;
                Ok(BatchRendered::new(self.name_for(offset), image))
            })
            .collect()
    }

    fn name_for(&self, offset: usize) -> String {
        let index = self.start_index as u128 + offset as u128;
        let mut name = format!("{}{:0width$}", self.prefix, index, width = self.index_width);
        let extension = self.extension.trim_start_matches('.');
        if !extension.is_empty() {
            name.push('.');
            name.push_str(extension);
        }
        name
    }
}

#[cfg(test)]
mod batch_render_fallible_tests {
    use super::{BatchRender, Color, EcLevel, QrCode, Version};
    use crate::render::{Canvas, Pixel, RenderError};
    use alloc::format;
    use qrcode_core::QrSymbol;

    #[test]
    fn fallible_batch_matches_names_geometry_and_pixels_of_existing_build() {
        let codes =
            [QrCode::with_version(b"1", Version::Micro(1), EcLevel::L).unwrap(), QrCode::new(b"alpha").unwrap()];
        for quiet in [false, true] {
            for dimensions in [None, Some((2, 3)), Some((0, 0))] {
                let mut batch = BatchRender::new(&codes)
                    .prefix("ticket-")
                    .extension(".txt")
                    .start_index(7)
                    .index_width(3)
                    .quiet_zone(quiet);
                if let Some((width, height)) = dimensions {
                    batch = batch.module_dimensions(width, height);
                }
                let actual = batch.try_build::<char>().unwrap();
                assert_eq!(actual, batch.build::<char>());
                assert_eq!(actual[0].name(), "ticket-007.txt");
                assert_eq!(actual[1].name(), "ticket-008.txt");
                for (entry, code) in actual.iter().zip(&codes) {
                    let modules = code.width() + if quiet { 2 * code.quiet_zone() as usize } else { 0 };
                    let (width, height) = dimensions.unwrap_or((1u32, 1u32));
                    assert_eq!(entry.image().lines().count(), modules * height.max(1) as usize);
                    assert!(entry.image().lines().all(|line| line.chars().count() == modules * width.max(1) as usize));
                }
            }
        }
    }

    #[test]
    fn fallible_batch_reports_geometry_and_backend_budget_errors_without_large_allocation() {
        let codes = [QrCode::new(b"alpha").unwrap()];
        for size in [u32::MAX, 1024] {
            let batch = BatchRender::new(&codes).module_dimensions(size, size);
            assert_eq!(batch.try_build::<char>(), Err(RenderError::OutputTooLarge));
        }
    }

    #[test]
    fn fallible_batch_rejects_an_unrepresentable_index_width() {
        let codes = [QrCode::new(b"alpha").unwrap()];
        let batch = BatchRender::new(&codes).index_width(usize::from(u16::MAX) + 1);
        assert!(matches!(batch.try_build::<char>(), Err(RenderError::OutputTooLarge)));
    }

    #[test]
    fn fallible_batch_keeps_unique_indices_beyond_usize_max() {
        let codes = QrCode::batch(["alpha", "beta"], EcLevel::M).unwrap();
        let batch = BatchRender::new(&codes).extension("txt").start_index(usize::MAX);
        let actual = batch.try_build::<char>().unwrap();
        assert_eq!(actual, batch.build::<char>());
        assert_eq!(actual[1].name(), format!("qr-{}.txt", usize::MAX as u128 + 1));
    }

    #[test]
    fn empty_fallible_batch_does_not_render_even_with_excessive_dimensions() {
        let batch = BatchRender::new(&[]).module_dimensions(u32::MAX, u32::MAX);
        assert!(batch.try_build::<char>().unwrap().is_empty());
    }

    #[derive(Clone, Copy)]
    struct GuardPixel;

    struct GuardCanvas(u32, u32);

    impl Pixel for GuardPixel {
        type Image = (u32, u32);
        type Canvas = GuardCanvas;

        fn default_unit_size() -> (u32, u32) {
            (1, 1)
        }

        fn default_color(_color: Color) -> Self {
            Self
        }
    }

    impl Canvas for GuardCanvas {
        type Pixel = GuardPixel;
        type Image = (u32, u32);

        fn new(width: u32, height: u32, _dark: GuardPixel, _light: GuardPixel) -> Self {
            Self(width, height)
        }

        fn validate_dimensions(
            width: u32,
            _height: u32,
            _dark: &GuardPixel,
            _light: &GuardPixel,
        ) -> Result<(), RenderError> {
            assert!(width <= 21, "later symbols must not be processed after the first error");
            Ok(())
        }

        fn draw_dark_pixel(&mut self, _x: u32, _y: u32) {}

        fn into_image(self) -> Self::Image {
            (self.0, self.1)
        }
    }

    #[test]
    fn fallible_batch_returns_the_first_source_error_and_skips_later_symbols() {
        let first = QrCode::with_version(b"alpha", Version::Normal(1), EcLevel::M).unwrap();
        let mut invalid = first.clone();
        invalid.content.clear();
        let later = QrCode::with_version(b"alpha", Version::Normal(2), EcLevel::M).unwrap();
        let codes = [first, invalid, later];
        let batch = BatchRender::new(&codes).quiet_zone(false);
        assert_eq!(
            batch.try_build::<GuardPixel>(),
            Err(RenderError::InvalidModuleSource { width: 21, height: 21, len: 0 })
        );
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ Info

/// Metadata about a constructed [`QrCode`], returned by [`QrCode::info`].
///
/// `encoding_modes` records the set of data modes used by the encoder. It does
/// not retain input bytes or expose every segment boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Info {
    version: Version,
    ec_level: EcLevel,
    width: usize,
    module_count: usize,
    max_allowed_errors: usize,
    data_capacity_bytes: usize,
    mask_pattern: Option<canvas::MaskPattern>,
    mask_penalty_score: Option<u16>,
    encoding_modes: EncodingModes,
    remaining_capacity_bits: Option<usize>,
}

impl Info {
    /// The QR [`Version`].
    #[must_use]
    pub const fn version(&self) -> Version {
        self.version
    }

    /// The error correction level.
    #[must_use]
    pub const fn ec_level(&self) -> EcLevel {
        self.ec_level
    }

    /// Modules per side (excluding the quiet zone).
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// Total number of modules (`width * width`).
    #[must_use]
    pub const fn module_count(&self) -> usize {
        self.module_count
    }

    /// Maximum number of erroneous modules that can still be recovered.
    #[must_use]
    pub const fn max_allowed_errors(&self) -> usize {
        self.max_allowed_errors
    }

    /// Data capacity of this symbol in bytes.
    #[must_use]
    pub const fn data_capacity_bytes(&self) -> usize {
        self.data_capacity_bytes
    }

    /// Distinct data modes used by the encoded payload.
    ///
    /// Codes rebuilt from legacy [`QrCodeData`] do not contain encoding-time
    /// metadata and return an empty set.
    #[must_use]
    pub const fn encoding_modes(&self) -> EncodingModes {
        self.encoding_modes
    }

    /// Remaining payload capacity in bits before terminator and padding bits.
    ///
    /// Codes rebuilt from legacy [`QrCodeData`] do not contain encoding-time
    /// metadata and return `None`.
    #[must_use]
    pub const fn remaining_capacity(&self) -> Option<usize> {
        self.remaining_capacity_bits
    }

    /// Alias for [`remaining_capacity`](Self::remaining_capacity), making the
    /// unit explicit at call sites.
    #[must_use]
    pub const fn remaining_capacity_bits(&self) -> Option<usize> {
        self.remaining_capacity_bits
    }

    /// The selected mask pattern, when this code was produced by an encoder
    /// path that records it.
    ///
    /// Serializable legacy payloads do not contain this metadata, so codes
    /// rebuilt from [`QrCodeData`] return `None`.
    #[must_use]
    pub const fn mask_pattern(&self) -> Option<canvas::MaskPattern> {
        self.mask_pattern
    }

    /// The penalty score of the selected mask, when this code was produced by
    /// an encoder path that records it.
    ///
    /// Lower scores indicate a visually better matrix according to the QR mask
    /// evaluation rules. Serializable legacy payloads do not contain this
    /// metadata, so codes rebuilt from [`QrCodeData`] return `None`.
    ///
    /// Scores above [`u16::MAX`] are reported as `u16::MAX`. Mask selection
    /// compares the full scores internally; this saturation affects only the
    /// exposed metadata.
    #[must_use]
    pub const fn mask_penalty_score(&self) -> Option<u16> {
        self.mask_penalty_score
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ Serde (QrCodeData)

/// A serializable view of a [`QrCode`] (matrix + metadata), enabled by the
/// `serde` feature. Round-trips via [`QrCode::to_serializable`] and
/// [`QrCode::from_serializable`].
///
/// Deserialization preserves the fields without validating the version or
/// matrix dimensions. Use [`QrCode::try_from_serializable`] when the data comes
/// from an untrusted source.
#[cfg(feature = "serde")]
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct QrCodeData {
    /// The [`Version`].
    pub version: Version,
    /// The error-correction level.
    pub ec_level: EcLevel,
    /// Modules per side (excluding the quiet zone).
    pub width: usize,
    /// Module colors, row-major (`width * width` entries).
    pub content: Vec<Color>,
}

/// Errors returned when checking serialized QR metadata and matrix dimensions.
///
/// A successful check establishes a supported version / error-correction-level
/// combination and a square matrix of the required size. It does not establish
/// that the module colors represent a decodable QR symbol.
#[cfg(feature = "serde")]
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QrCodeDataError {
    /// The version or its error-correction-level combination is unsupported.
    InvalidVersion {
        /// The supplied QR version.
        version: Version,
        /// The supplied error-correction level.
        ec_level: EcLevel,
    },
    /// The supplied matrix width does not match the supported version.
    WidthMismatch {
        /// Required number of modules per side.
        expected: usize,
        /// Supplied number of modules per side.
        actual: usize,
    },
    /// The matrix does not contain exactly one color per module.
    ContentLengthMismatch {
        /// Required number of module colors.
        expected: usize,
        /// Supplied number of module colors.
        actual: usize,
    },
}

#[cfg(feature = "serde")]
impl core::fmt::Display for QrCodeDataError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidVersion { version, ec_level } => {
                write!(f, "invalid serialized QR version {version:?} for error correction level {ec_level:?}")
            }
            Self::WidthMismatch { expected, actual } => {
                write!(f, "serialized QR width mismatch: expected {expected} modules, got {actual}")
            }
            Self::ContentLengthMismatch { expected, actual } => {
                write!(f, "serialized QR content length mismatch: expected {expected} module colors, got {actual}")
            }
        }
    }
}

#[cfg(feature = "serde")]
impl core::error::Error for QrCodeDataError {}

#[cfg(feature = "serde")]
impl QrCode {
    /// Serializes this QR code into a [`QrCodeData`] (requires the `serde` feature).
    #[must_use]
    pub fn to_serializable(&self) -> QrCodeData {
        QrCodeData { version: self.version, ec_level: self.ec_level, width: self.width, content: self.content.clone() }
    }

    /// Reconstructs a [`QrCode`] from [`QrCodeData`] (requires the `serde` feature).
    ///
    /// `data` is trusted: the version / error-correction-level combination must
    /// be supported, `width` must match the version, and `content.len()` must
    /// equal `width * width` (the length is checked in debug builds). Pair with
    /// [`QrCode::to_serializable`]. For data from an untrusted source, use
    /// [`Self::try_from_serializable`].
    #[must_use]
    pub fn from_serializable(data: QrCodeData) -> Self {
        debug_assert_eq!(data.content.len(), data.width * data.width, "malformed QrCodeData");
        Self {
            content: data.content,
            version: data.version,
            ec_level: data.ec_level,
            width: data.width,
            mask_pattern: None,
            mask_penalty_score: None,
            encoding_modes: EncodingModes::empty(),
            remaining_capacity_bits: None,
        }
    }

    /// Reconstructs a [`QrCode`] after checking serialized metadata and matrix
    /// dimensions (requires the `serde` feature).
    ///
    /// The supplied version and error-correction level must be supported, the
    /// width must match that version, and there must be exactly `width * width`
    /// module colors. The checks run in both debug and release builds and do
    /// not clone the matrix. Encoding-time metadata remains unavailable, as
    /// with [`Self::from_serializable`].
    ///
    /// This validates the matrix shape, not its QR patterns, encoded payload,
    /// or error-correction bytes. A matrix with valid dimensions may still be
    /// undecodable.
    ///
    /// # Errors
    ///
    /// Returns [`QrCodeDataError::InvalidVersion`] before computing dimensions
    /// when the version / correction-level combination is unsupported, then
    /// [`QrCodeDataError::WidthMismatch`] or
    /// [`QrCodeDataError::ContentLengthMismatch`] for inconsistent dimensions.
    pub fn try_from_serializable(data: QrCodeData) -> Result<Self, QrCodeDataError> {
        bits::data_capacity_bits(data.version, data.ec_level)
            .map_err(|_| QrCodeDataError::InvalidVersion { version: data.version, ec_level: data.ec_level })?;
        // Only supported versions reach this point: the required width is
        // 11..=177, so computing its square is representable on every target.
        let expected_width = data.version.width().as_usize();
        if data.width != expected_width {
            return Err(QrCodeDataError::WidthMismatch { expected: expected_width, actual: data.width });
        }
        let expected = expected_width * expected_width;
        if data.content.len() != expected {
            return Err(QrCodeDataError::ContentLengthMismatch { expected, actual: data.content.len() });
        }
        Ok(Self::from_serializable(data))
    }
}

#[cfg(all(test, feature = "serde"))]
mod serialized_data_tests {
    use super::{Color, EcLevel, ModuleSource, QrCode, QrCodeData, QrCodeDataError, Version};
    use alloc::{format, vec};

    fn data(version: Version, ec_level: EcLevel, width: usize, length: usize) -> QrCodeData {
        QrCodeData { version, ec_level, width, content: vec![Color::Light; length] }
    }

    #[test]
    fn checked_reconstruction_round_trips_normal_and_micro_without_cloning_modules() {
        for (version, ec_level) in [
            (Version::Normal(1), EcLevel::M),
            (Version::Normal(40), EcLevel::H),
            (Version::Micro(1), EcLevel::L),
            (Version::Micro(4), EcLevel::Q),
        ] {
            let code = QrCode::with_version(b"1", version, ec_level).unwrap();
            let serialized = code.to_serializable();
            let modules = serialized.content.as_ptr();
            let rebuilt = QrCode::try_from_serializable(serialized).unwrap();
            assert_eq!(rebuilt.to_serializable(), code.to_serializable());
            assert_eq!(rebuilt.colors().as_ptr(), modules);
            assert_eq!(rebuilt.info().mask_pattern(), None);
            assert_eq!(rebuilt.info().mask_penalty_score(), None);
            assert!(rebuilt.info().encoding_modes().is_empty());
            assert_eq!(rebuilt.info().remaining_capacity(), None);
        }
    }

    #[test]
    fn checked_reconstruction_accepts_every_supported_normal_version_and_correction_level() {
        for number in 1..=40 {
            let version = Version::Normal(number);
            let width = version.width() as usize;
            for ec_level in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H] {
                let code = QrCode::try_from_serializable(data(version, ec_level, width, width * width)).unwrap();
                assert_eq!(code.info().version(), version);
                assert_eq!(code.info().ec_level(), ec_level);
                assert_eq!(code.module_view().width(), width);
            }
        }
    }

    #[test]
    fn checked_reconstruction_checks_micro_correction_level_compatibility() {
        for number in 1..=4 {
            let version = Version::Micro(number);
            let width = version.width() as usize;
            for ec_level in [EcLevel::L, EcLevel::M, EcLevel::Q, EcLevel::H] {
                let actual = QrCode::try_from_serializable(data(version, ec_level, width, width * width));
                let supported =
                    matches!((number, ec_level), (1..=4, EcLevel::L) | (2..=4, EcLevel::M) | (4, EcLevel::Q));
                if supported {
                    assert_eq!(actual.unwrap().info().version(), version);
                } else {
                    assert_eq!(actual.err(), Some(QrCodeDataError::InvalidVersion { version, ec_level }));
                }
            }
        }
    }

    #[test]
    fn checked_reconstruction_rejects_invalid_versions_before_width_arithmetic() {
        for version in [
            Version::Normal(i16::MIN),
            Version::Normal(0),
            Version::Normal(41),
            Version::Normal(i16::MAX),
            Version::Micro(i16::MIN),
            Version::Micro(0),
            Version::Micro(5),
            Version::Micro(i16::MAX),
        ] {
            assert_eq!(
                QrCode::try_from_serializable(data(version, EcLevel::M, usize::MAX, 0)).err(),
                Some(QrCodeDataError::InvalidVersion { version, ec_level: EcLevel::M })
            );
        }
    }

    #[test]
    fn checked_reconstruction_rejects_wrong_width_before_matrix_area_arithmetic() {
        for width in [0, 1, 20, 22, usize::MAX] {
            assert_eq!(
                QrCode::try_from_serializable(data(Version::Normal(1), EcLevel::M, width, 0)).err(),
                Some(QrCodeDataError::WidthMismatch { expected: 21, actual: width })
            );
        }
    }

    #[test]
    fn checked_reconstruction_rejects_short_and_long_module_buffers() {
        for length in [0, 440, 442] {
            assert_eq!(
                QrCode::try_from_serializable(data(Version::Normal(1), EcLevel::M, 21, length)).err(),
                Some(QrCodeDataError::ContentLengthMismatch { expected: 441, actual: length })
            );
        }
    }

    #[test]
    fn checked_reconstruction_validates_shape_without_claiming_scan_validity() {
        let code = QrCode::try_from_serializable(data(Version::Normal(1), EcLevel::M, 21, 441)).unwrap();
        assert!(code.colors().iter().all(|color| *color == Color::Light));
        assert_eq!(code.rows().flatten().count(), 441);
        assert_eq!(code.analyze().dark_ratio(), 0.0);
    }

    #[test]
    fn checked_reconstruction_rejects_untrusted_deserialized_metadata() {
        let json = r#"{"version":{"Normal":32767},"ec_level":"M","width":0,"content":[]}"#;
        let decoded: QrCodeData = serde_json::from_str(json).unwrap();
        assert_eq!(
            QrCode::try_from_serializable(decoded).err(),
            Some(QrCodeDataError::InvalidVersion { version: Version::Normal(i16::MAX), ec_level: EcLevel::M })
        );
    }

    #[test]
    fn serialized_data_errors_implement_core_error_and_report_rejected_values() {
        fn assert_error<T: core::error::Error>() {}
        assert_error::<QrCodeDataError>();
        let error = QrCodeDataError::WidthMismatch { expected: 21, actual: 0 };
        assert_eq!(format!("{error}"), "serialized QR width mismatch: expected 21 modules, got 0");
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ Analysis

/// Diagnostic stats for a constructed [`QrCode`], returned by [`QrCode::analyze`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Analysis {
    dark_ratio: f64,
    functional_modules: usize,
    data_modules: usize,
}

impl Analysis {
    /// Fraction of modules that are dark, in `0.0..=1.0`.
    #[must_use]
    pub const fn dark_ratio(&self) -> f64 {
        self.dark_ratio
    }

    /// Number of functional modules (finder / alignment / timing / format / version).
    #[must_use]
    pub const fn functional_modules(&self) -> usize {
        self.functional_modules
    }

    /// Number of data + error-correction modules (`width² − functional`).
    #[must_use]
    pub const fn data_modules(&self) -> usize {
        self.data_modules
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ QrTemplate

/// A reusable render-time style: dark/light hex colors, module size, and quiet
/// zone. Apply to a [`Renderer`] with [`Renderer::template`] when the pixel type
/// is a [`StyledPixel`](render::StyledPixel).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QrTemplate {
    /// Dark module color as a CSS hex string (e.g. `"#1a1a2e"`).
    pub dark_color: String,
    /// Light module color as a CSS hex string (e.g. `"#e0e0e0"`).
    pub light_color: String,
    /// Optional module dimensions `(width, height)` in output units/pixels.
    pub module_size: Option<(u32, u32)>,
    /// Whether to include the quiet zone.
    pub quiet_zone: bool,
}

/// Optional overrides applied to a parent [`QrTemplate`].
///
/// `None` means the value is inherited from the parent template. Module size
/// uses a nested option so a patch can either inherit, set, or explicitly clear
/// the parent's size.
///
/// With `serde`, human-readable formats omit inherited fields and represent a
/// cleared module size as `null`. Binary formats retain all four fields and
/// the nested module-size option representation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
pub struct QrTemplatePatch {
    /// Optional dark module color override.
    pub dark_color: Option<String>,
    /// Optional light module color override.
    pub light_color: Option<String>,
    /// Optional module-size override; `Some(None)` clears the inherited size.
    #[cfg_attr(feature = "serde", serde(default, deserialize_with = "deserialize_module_size_patch"))]
    pub module_size: Option<Option<(u32, u32)>>,
    /// Optional quiet-zone override.
    pub quiet_zone: Option<bool>,
}

#[cfg(feature = "serde")]
impl serde::Serialize for QrTemplatePatch {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;

        let human_readable = serializer.is_human_readable();
        let field_count = if human_readable {
            usize::from(self.dark_color.is_some())
                + usize::from(self.light_color.is_some())
                + usize::from(self.module_size.is_some())
                + usize::from(self.quiet_zone.is_some())
        } else {
            4
        };
        let mut state = serializer.serialize_struct("QrTemplatePatch", field_count)?;
        if !human_readable || self.dark_color.is_some() {
            state.serialize_field("dark_color", &self.dark_color)?;
        }
        if !human_readable || self.light_color.is_some() {
            state.serialize_field("light_color", &self.light_color)?;
        }
        if !human_readable || self.module_size.is_some() {
            state.serialize_field("module_size", &self.module_size)?;
        }
        if !human_readable || self.quiet_zone.is_some() {
            state.serialize_field("quiet_zone", &self.quiet_zone)?;
        }
        state.end()
    }
}

#[cfg(feature = "serde")]
fn deserialize_module_size_patch<'de, D>(deserializer: D) -> Result<Option<Option<(u32, u32)>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    if deserializer.is_human_readable() {
        // The field's default handles absence; a present null must remain an
        // explicit clear rather than becoming the same value as an absent field.
        <Option<(u32, u32)> as serde::Deserialize>::deserialize(deserializer).map(Some)
    } else {
        <Option<Option<(u32, u32)>> as serde::Deserialize>::deserialize(deserializer)
    }
}

impl QrTemplatePatch {
    /// Creates an empty patch that inherits every value.
    #[must_use]
    pub const fn new() -> Self {
        Self { dark_color: None, light_color: None, module_size: None, quiet_zone: None }
    }

    /// Sets the dark module color override.
    #[must_use]
    pub fn dark_color(mut self, color: impl Into<String>) -> Self {
        self.dark_color = Some(color.into());
        self
    }

    /// Sets the light module color override.
    #[must_use]
    pub fn light_color(mut self, color: impl Into<String>) -> Self {
        self.light_color = Some(color.into());
        self
    }

    /// Sets the module-size override.
    #[must_use]
    pub const fn module_size(mut self, width: u32, height: u32) -> Self {
        self.module_size = Some(Some((width, height)));
        self
    }

    /// Clears an inherited module-size override.
    #[must_use]
    pub const fn clear_module_size(mut self) -> Self {
        self.module_size = Some(None);
        self
    }

    /// Sets the quiet-zone override.
    #[must_use]
    pub const fn quiet_zone(mut self, quiet_zone: bool) -> Self {
        self.quiet_zone = Some(quiet_zone);
        self
    }
}

impl QrTemplate {
    /// Black on white, default size, with quiet zone — the standard look.
    #[must_use]
    pub fn minimal() -> Self {
        Self { dark_color: "#000000".into(), light_color: "#ffffff".into(), module_size: None, quiet_zone: true }
    }

    /// Light modules on a dark background.
    #[must_use]
    pub fn dark_mode() -> Self {
        Self { dark_color: "#e0e0e0".into(), light_color: "#1a1a2e".into(), module_size: None, quiet_zone: true }
    }

    /// Pure black/white, maximum contrast (accessibility).
    #[must_use]
    pub fn high_contrast() -> Self {
        Self { dark_color: "#000000".into(), light_color: "#ffffff".into(), module_size: None, quiet_zone: true }
    }

    /// Corporate navy on white.
    #[must_use]
    pub fn corporate() -> Self {
        Self { dark_color: "#003366".into(), light_color: "#ffffff".into(), module_size: None, quiet_zone: true }
    }

    /// Returns a copy of this template with a different dark module color.
    #[must_use]
    pub fn with_dark_color(mut self, color: impl Into<String>) -> Self {
        self.dark_color = color.into();
        self
    }

    /// Returns a copy of this template with a different light module color.
    #[must_use]
    pub fn with_light_color(mut self, color: impl Into<String>) -> Self {
        self.light_color = color.into();
        self
    }

    /// Returns a copy of this template with fixed module dimensions.
    #[must_use]
    pub const fn with_module_size(mut self, width: u32, height: u32) -> Self {
        self.module_size = Some((width, height));
        self
    }

    /// Returns a copy of this template without fixed module dimensions.
    #[must_use]
    pub const fn without_module_size(mut self) -> Self {
        self.module_size = None;
        self
    }

    /// Returns a copy of this template with the requested quiet-zone setting.
    #[must_use]
    pub const fn with_quiet_zone(mut self, quiet_zone: bool) -> Self {
        self.quiet_zone = quiet_zone;
        self
    }

    /// Applies optional overrides to this template, inheriting unspecified
    /// fields from `self`.
    #[must_use]
    pub fn extend(&self, patch: &QrTemplatePatch) -> Self {
        Self {
            dark_color: patch.dark_color.clone().unwrap_or_else(|| self.dark_color.clone()),
            light_color: patch.light_color.clone().unwrap_or_else(|| self.light_color.clone()),
            module_size: patch.module_size.unwrap_or(self.module_size),
            quiet_zone: patch.quiet_zone.unwrap_or(self.quiet_zone),
        }
    }

    /// Parses a template from a JSON string.
    ///
    /// This helper is available with the `template-json` feature. It preserves
    /// the dependency-light default build while offering a stable JSON entry
    /// point for applications that store style presets outside Rust code.
    ///
    /// # Errors
    ///
    /// Returns the underlying `serde_json` error when the JSON is malformed or
    /// does not match the [`QrTemplate`] schema.
    #[cfg(feature = "template-json")]
    pub fn from_json_str(input: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(input)
    }

    /// Serializes this template to a compact JSON string.
    ///
    /// This helper is available with the `template-json` feature.
    ///
    /// # Errors
    ///
    /// Returns the underlying `serde_json` error if serialization fails.
    #[cfg(feature = "template-json")]
    pub fn to_json_string(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

impl QrTemplatePatch {
    /// Parses a template patch from a JSON string.
    ///
    /// This helper is available with the `template-json` feature. Missing fields
    /// inherit from the parent template when passed to [`QrTemplate::extend`].
    ///
    /// # Errors
    ///
    /// Returns the underlying `serde_json` error when the JSON is malformed or
    /// does not match the [`QrTemplatePatch`] schema.
    #[cfg(feature = "template-json")]
    pub fn from_json_str(input: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(input)
    }

    /// Serializes this patch to a compact JSON string.
    ///
    /// This helper is available with the `template-json` feature.
    ///
    /// # Errors
    ///
    /// Returns the underlying `serde_json` error if serialization fails.
    #[cfg(feature = "template-json")]
    pub fn to_json_string(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

impl qrcode_render::RenderTemplate for QrTemplate {
    fn dark_color(&self) -> &str {
        &self.dark_color
    }

    fn light_color(&self) -> &str {
        &self.light_color
    }

    fn module_size(&self) -> Option<(u32, u32)> {
        self.module_size
    }

    fn quiet_zone(&self) -> bool {
        self.quiet_zone
    }
}

//}}}
//------------------------------------------------------------------------------
//{{{ Module iterators

/// Iterator over the rows of a [`QrCode`], created by [`QrCode::rows`].
pub struct Rows<'a> {
    code: &'a QrCode,
    y: usize,
}

impl<'a> Iterator for Rows<'a> {
    type Item = Row<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let w = self.code.width;
        if self.y < w {
            let row = Row { code: self.code, y: self.y, x: 0 };
            self.y += 1;
            Some(row)
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.code.width - self.y;
        (rem, Some(rem))
    }
}

impl<'a> ExactSizeIterator for Rows<'a> {
    fn len(&self) -> usize {
        self.code.width - self.y
    }
}

impl<'a> FusedIterator for Rows<'a> {}

/// A single row of modules, yielded by [`Rows`]. Iterates over [`Color`]s from
/// left to right (quiet zone excluded).
pub struct Row<'a> {
    code: &'a QrCode,
    y: usize,
    x: usize,
}

impl<'a> Row<'a> {
    /// The number of modules in this row.
    #[must_use]
    pub fn len(&self) -> usize {
        self.code.width
    }

    /// Whether the row is empty (always `false` for a valid QR code).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.code.width == 0
    }
}

impl<'a> Iterator for Row<'a> {
    type Item = Color;

    fn next(&mut self) -> Option<Color> {
        let w = self.code.width;
        if self.x < w {
            let color = self.code.content[self.y * w + self.x];
            self.x += 1;
            Some(color)
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.code.width - self.x;
        (rem, Some(rem))
    }
}

impl<'a> ExactSizeIterator for Row<'a> {
    fn len(&self) -> usize {
        self.code.width - self.x
    }
}

impl<'a> FusedIterator for Row<'a> {}

/// Iterator over the `(x, y)` coordinates of every dark module in a [`QrCode`],
/// created by [`QrCode::dark_modules`].
pub struct DarkModules<'a> {
    code: &'a QrCode,
    idx: usize,
}

impl<'a> Iterator for DarkModules<'a> {
    type Item = (usize, usize);

    fn next(&mut self) -> Option<(usize, usize)> {
        let w = self.code.width;
        let content = &self.code.content;
        while self.idx < content.len() {
            let i = self.idx;
            self.idx += 1;
            if content[i] == Color::Dark {
                return Some((i % w, i / w));
            }
        }
        None
    }
}

impl<'a> FusedIterator for DarkModules<'a> {}

//}}}

#[cfg(test)]
mod tests {
    use crate::{EcLevel, QrCode, Version};

    #[test]
    fn test_annex_i_qr() {
        // This uses the ISO Annex I as test vector.
        let code = QrCode::with_version(b"01234567", Version::Normal(1), EcLevel::M).unwrap();
        assert_eq!(
            &*code.to_debug_str('#', '.'),
            "\
             #######..#.##.#######\n\
             #.....#..####.#.....#\n\
             #.###.#.#.....#.###.#\n\
             #.###.#.##....#.###.#\n\
             #.###.#.#.###.#.###.#\n\
             #.....#.#...#.#.....#\n\
             #######.#.#.#.#######\n\
             ........#..##........\n\
             #.#####..#..#.#####..\n\
             ...#.#.##.#.#..#.##..\n\
             ..#...##.#.#.#..#####\n\
             ....#....#.....####..\n\
             ...######..#.#..#....\n\
             ........#.#####..##..\n\
             #######..##.#.##.....\n\
             #.....#.#.#####...#.#\n\
             #.###.#.#...#..#.##..\n\
             #.###.#.##..#..#.....\n\
             #.###.#.#.##.#..#.#..\n\
             #.....#........##.##.\n\
             #######.####.#..#.#.."
        );
    }

    #[test]
    fn test_annex_i_micro_qr() {
        let code = QrCode::with_version(b"01234567", Version::Micro(2), EcLevel::L).unwrap();
        assert_eq!(
            &*code.to_debug_str('#', '.'),
            "\
             #######.#.#.#\n\
             #.....#.###.#\n\
             #.###.#..##.#\n\
             #.###.#..####\n\
             #.###.#.###..\n\
             #.....#.#...#\n\
             #######..####\n\
             .........##..\n\
             ##.#....#...#\n\
             .##.#.#.#.#.#\n\
             ###..#######.\n\
             ...#.#....##.\n\
             ###.#..##.###"
        );
    }
}

#[cfg(test)]
mod api_tests {
    use crate::{
        AutoEncoder, Builder as CoreBuilder, Color, ConstVersion, ConstVersionEncoder, DynEncoder, DynRenderer,
        EcLevel, EncodeConfig, EncodedOutput, EncoderFactory, MicroEncoder, Mode, ModuleView, NumericMode,
        PluginRegistry, PostProcessor, QrCode, QrError, QrSymbol, RenderConfig, RenderOutput, RendererFactory,
        ResourceLimits, Version, VersionEncoder,
    };
    use alloc::{
        boxed::Box,
        format,
        string::{String, ToString},
        vec,
        vec::Vec,
    };
    use qrcode_core::traits::{
        Encoder as CoreEncoder, ModuleSource as CoreModuleSource, ModuleStorage as CoreModuleStorage,
        Renderer as CoreRenderer,
    };

    fn colors(code: &QrCode) -> Vec<Color> {
        code.to_colors()
    }

    struct TextPluginRenderer;

    impl DynRenderer for TextPluginRenderer {
        fn render(&self, code: &dyn CoreModuleSource) -> Result<RenderOutput, crate::PluginError> {
            let mut output = String::new();
            for y in 0..code.height() {
                for x in 0..code.width() {
                    output.push(if code.get(x, y) == Color::Dark { '#' } else { '.' });
                }
            }
            Ok(RenderOutput::Text(output))
        }
    }

    struct TextPluginFactory;

    impl RendererFactory for TextPluginFactory {
        fn build(&self, _config: &RenderConfig) -> Box<dyn DynRenderer> {
            Box::new(TextPluginRenderer)
        }
    }

    struct LengthPluginEncoder;

    impl DynEncoder for LengthPluginEncoder {
        fn encode(&self, input: &[u8]) -> Result<EncodedOutput, crate::PluginError> {
            Ok(EncodedOutput::Bytes(input.len().to_string().into_bytes()))
        }
    }

    struct LengthPluginFactory;

    impl EncoderFactory for LengthPluginFactory {
        fn build(&self, _config: &EncodeConfig) -> Box<dyn DynEncoder> {
            Box::new(LengthPluginEncoder)
        }
    }

    struct DarkenFirstModule;

    impl PostProcessor for DarkenFirstModule {
        fn process(&self, modules: &mut dyn CoreModuleStorage) -> Result<(), crate::PluginError> {
            modules.set(0, 0, Color::Dark);
            Ok(())
        }
    }

    #[test]
    fn builder_matches_with_error_correction_level() {
        let direct = QrCode::with_error_correction_level(b"Some data", EcLevel::H).unwrap();
        let built = QrCode::builder(b"Some data").ec_level(EcLevel::H).build().unwrap();
        assert_eq!(colors(&direct), colors(&built));
        assert_eq!(direct.version(), built.version());
        assert_eq!(direct.error_correction_level(), built.error_correction_level());
    }

    #[test]
    fn with_limits_rejects_input_before_encoding() {
        let limits = ResourceLimits::new(3, Version::Normal(40), (4096, 4096));
        assert!(matches!(QrCode::with_limits(b"abcd", limits), Err(QrError::DataTooLong)));
    }

    #[test]
    fn with_limits_caps_version_and_render_dimensions() {
        let version_limits = ResourceLimits::new(128, Version::Normal(1), (4096, 4096));
        assert!(matches!(QrCode::with_limits([0_u8; 128], version_limits), Err(QrError::DataTooLong)));

        let render_limits = ResourceLimits::new(128, Version::Normal(1), (20, 20));
        assert!(matches!(
            QrCode::with_limits(b"hello", render_limits),
            Err(QrError::RenderSizeExceeded { width: 21, height: 21, .. })
        ));
    }

    #[test]
    fn with_limits_rejects_malformed_budget() {
        let invalid_version = ResourceLimits::new(1, Version::Micro(1), (1, 1));
        assert!(matches!(QrCode::with_limits(b"x", invalid_version), Err(QrError::InvalidResourceLimits)));

        let invalid_dimensions = ResourceLimits::new(1, Version::Normal(1), (0, 1));
        assert!(matches!(QrCode::with_limits(b"x", invalid_dimensions), Err(QrError::InvalidResourceLimits)));

        let invalid_timeout = ResourceLimits::new(1, Version::Normal(1), (1, 1)).with_encoding_timeout_millis(0);
        assert!(matches!(QrCode::with_limits(b"x", invalid_timeout), Err(QrError::InvalidResourceLimits)));
    }

    #[cfg(feature = "deterministic")]
    #[test]
    fn deterministic_constructor_matches_default_constructor() {
        let input = b"https://example.com/deterministic";
        let default = QrCode::new(input).unwrap();
        let deterministic = QrCode::new_deterministic(input).unwrap();

        assert_eq!(deterministic.version(), default.version());
        assert_eq!(deterministic.error_correction_level(), default.error_correction_level());
        assert_eq!(deterministic.colors(), default.colors());
    }

    #[test]
    fn stream_lazily_encodes_with_default_error_correction_level() {
        let codes = QrCode::stream(["alpha", "beta"]).collect::<Result<Vec<_>, _>>().unwrap();

        assert_eq!(codes.iter().map(QrCode::error_correction_level).collect::<Vec<_>>(), [EcLevel::M, EcLevel::M]);
    }

    #[test]
    fn stream_with_error_correction_level_matches_batch() {
        let inputs = ["alpha", "beta", "gamma"];
        let streamed =
            QrCode::stream_with_error_correction_level(inputs, EcLevel::H).collect::<Result<Vec<_>, _>>().unwrap();
        let batched = QrCode::batch(inputs, EcLevel::H).unwrap();

        assert_eq!(streamed.iter().map(colors).collect::<Vec<_>>(), batched.iter().map(colors).collect::<Vec<_>>());
    }

    #[test]
    fn stream_exposes_exact_remaining_len() {
        let mut stream = QrCode::stream(["alpha", "beta", "gamma"]);

        assert_eq!(stream.len(), 3);
        assert!(stream.next().unwrap().is_ok());
        assert_eq!(stream.len(), 2);
    }

    #[test]
    fn core_builder_trait_builds_qrcode_builder() {
        let code = CoreBuilder::build(QrCode::builder(b"Some data").ec_level(EcLevel::H)).unwrap();

        assert_eq!(code.error_correction_level(), EcLevel::H);
    }

    #[test]
    fn auto_encoder_matches_constructor() {
        let direct = QrCode::with_error_correction_level(b"Some data", EcLevel::H).unwrap();
        let encoded = AutoEncoder::new(EcLevel::H).encode(b"Some data").unwrap();
        assert_eq!(colors(&direct), colors(&encoded));
    }

    #[test]
    fn micro_encoder_matches_constructor() {
        let direct = QrCode::micro_with_error_correction_level(b"123", EcLevel::L).unwrap();
        let encoded = MicroEncoder::new(EcLevel::L).encode(b"123").unwrap();
        assert_eq!(colors(&direct), colors(&encoded));
    }

    #[test]
    fn version_encoder_matches_constructor() {
        let direct = QrCode::with_version(b"Some data", Version::Normal(1), EcLevel::M).unwrap();
        let encoded = VersionEncoder::new(Version::Normal(1), EcLevel::M).encode(b"Some data").unwrap();
        assert_eq!(colors(&direct), colors(&encoded));
    }

    #[test]
    fn const_version_encoder_matches_dynamic_version() {
        const V5: Version = ConstVersion::<5>::VALUE;
        let direct = QrCode::with_version(b"Some data", Version::Normal(5), EcLevel::M).unwrap();
        let const_ctor = QrCode::with_const_version::<5, _>(b"Some data", EcLevel::M).unwrap();
        let encoded = ConstVersionEncoder::<5>::new(EcLevel::M).encode(b"Some data").unwrap();

        assert_eq!(V5, Version::Normal(5));
        assert_eq!(ConstVersion::<5>::new().version(), Version::Normal(5));
        assert_eq!(ConstVersionEncoder::<5>::new(EcLevel::M).version(), Version::Normal(5));
        assert_eq!(colors(&direct), colors(&const_ctor));
        assert_eq!(colors(&direct), colors(&encoded));
    }

    #[test]
    fn builder_matches_with_version() {
        let direct = QrCode::with_version(b"Some data", Version::Normal(1), EcLevel::M).unwrap();
        let built = QrCode::builder(b"Some data").version(Version::Normal(1)).build().unwrap();
        assert_eq!(colors(&direct), colors(&built));
    }

    #[test]
    fn builder_micro_matches() {
        let direct = QrCode::micro_with_error_correction_level(b"123", EcLevel::L).unwrap();
        let built = QrCode::builder(b"123").ec_level(EcLevel::L).micro(true).build().unwrap();
        assert_eq!(colors(&direct), colors(&built));
        assert!(built.version().is_micro());
    }

    #[test]
    fn render_with_uses_registered_renderer_and_postprocessors() {
        let code = QrCode::new(b"plugin").unwrap();
        let mut registry = PluginRegistry::new();
        registry.register_renderer("text", Box::new(TextPluginFactory));
        registry.register_postprocessor(Box::new(DarkenFirstModule));

        let output = code.render_with(&registry, "text", &RenderConfig::new()).unwrap();
        let RenderOutput::Text(text) = output else {
            panic!("expected text output");
        };

        assert_eq!(text.len(), code.width() * code.width());
        assert!(text.starts_with('#'));
    }

    #[test]
    fn with_plugins_renders_through_bound_registry() {
        let code = QrCode::new(b"plugin").unwrap();
        let mut registry = PluginRegistry::new();
        registry.register_renderer("text", Box::new(TextPluginFactory));
        registry.register_postprocessor(Box::new(DarkenFirstModule));

        let bound = code.with_plugins(&registry);
        let output = bound.render("text", &RenderConfig::new()).unwrap();

        assert_eq!(bound.code().width(), code.width());
        assert!(bound.registry().renderer("text").is_some());
        assert_eq!(output, code.render_with(&registry, "text", &RenderConfig::new()).unwrap());
    }

    #[test]
    fn render_with_reports_missing_renderer() {
        let code = QrCode::new(b"plugin").unwrap();
        let registry = PluginRegistry::new();

        assert!(matches!(
            code.render_with(&registry, "missing", &RenderConfig::new()),
            Err(crate::PluginError::RendererNotFound(name)) if name == "missing"
        ));
    }

    #[test]
    fn render_with_uses_builtin_plain_text_plugin() {
        let code = QrCode::new(b"plugin").unwrap();
        let mut registry = PluginRegistry::new();
        registry.register_plugin(&crate::render::plugin::PlainTextRendererPlugin);
        let config =
            RenderConfig::new().with_option("dark", "X").with_option("light", ".").with_option("quiet_zone", "0");

        let output = code
            .render_with(&registry, crate::render::plugin::PlainTextRendererPlugin::RENDERER_NAME, &config)
            .unwrap();
        let expected =
            code.render::<char>().dark_color('X').light_color('.').quiet_zone(false).module_dimensions(1, 1).build();

        assert_eq!(output, RenderOutput::Text(expected));
    }

    #[test]
    fn render_with_uses_builtin_invert_modules_plugin() {
        let code = QrCode::new(b"plugin").unwrap();
        let mut registry = PluginRegistry::new();
        registry.register_plugin(&crate::render::plugin::PlainTextRendererPlugin);
        registry.register_plugin(&crate::render::plugin::InvertModulesPlugin);
        let config =
            RenderConfig::new().with_option("dark", "X").with_option("light", ".").with_option("quiet_zone", "0");

        let output = code
            .render_with(&registry, crate::render::plugin::PlainTextRendererPlugin::RENDERER_NAME, &config)
            .unwrap();
        let direct =
            code.render::<char>().dark_color('.').light_color('X').quiet_zone(false).module_dimensions(1, 1).build();

        assert_eq!(output, RenderOutput::Text(direct));
    }

    #[test]
    fn encode_with_uses_registered_encoder() {
        let mut registry = PluginRegistry::new();
        registry.register_encoder("length", Box::new(LengthPluginFactory));

        let output = QrCode::encode_with(&registry, "length", b"abcd", &EncodeConfig::new()).unwrap();

        assert_eq!(output, EncodedOutput::Bytes(b"4".to_vec()));
    }

    #[test]
    fn encode_with_reports_missing_encoder() {
        let registry = PluginRegistry::new();

        assert!(matches!(
            QrCode::encode_with(&registry, "missing", b"abcd", &EncodeConfig::new()),
            Err(crate::PluginError::EncoderNotFound(name)) if name == "missing"
        ));
    }

    #[test]
    fn builder_version_wins_over_micro() {
        let built = QrCode::builder(b"01234567").version(Version::Micro(2)).micro(true).build().unwrap();
        assert_eq!(built.version(), Version::Micro(2));
    }

    #[test]
    fn builder_forces_byte_mode() {
        // Forcing Byte mode on digits must differ from the optimal (Numeric) mode.
        let optimal = QrCode::builder(b"01234567").version(Version::Normal(2)).build().unwrap();
        let byte = QrCode::builder(b"01234567").version(Version::Normal(2)).encoding_mode(Mode::Byte).build().unwrap();
        assert_ne!(colors(&optimal), colors(&byte));
    }

    #[test]
    fn builder_typed_encoding_mode_matches_dynamic_mode() {
        let typed = QrCode::builder(b"01234567")
            .version(Version::Normal(2))
            .encoding_mode_typed::<NumericMode>()
            .unwrap()
            .build()
            .unwrap();
        let dynamic =
            QrCode::builder(b"01234567").version(Version::Normal(2)).encoding_mode(Mode::Numeric).build().unwrap();

        assert_eq!(colors(&typed), colors(&dynamic));
    }

    #[test]
    fn builder_typed_encoding_mode_rejects_invalid_input() {
        let err = QrCode::builder(b"12a").encoding_mode_typed::<NumericMode>().unwrap_err();

        assert_eq!(err, QrError::InvalidCharacter { position: 2, byte: b'a' });
    }

    #[test]
    fn rows_iterate_full_grid() {
        let code = QrCode::new(b"hello").unwrap();
        let w = code.width();
        let rows: Vec<Vec<Color>> = code.rows().map(|r| r.collect()).collect();
        assert_eq!(rows.len(), w);
        assert!(rows.iter().all(|r| r.len() == w));
        for y in 0..w {
            for x in 0..w {
                assert_eq!(rows[y][x], code[(x, y)]);
            }
        }
    }

    #[test]
    fn rows_exact_size() {
        let code = QrCode::new(b"hello").unwrap();
        let mut rows = code.rows();
        let total = rows.len();
        let mut counted = 0;
        while rows.next().is_some() {
            counted += 1;
            assert_eq!(rows.len(), total - counted);
        }
    }

    #[test]
    fn dark_modules_match_indexed_dark_cells() {
        let code = QrCode::new(b"hello").unwrap();
        let w = code.width();
        let expected: Vec<(usize, usize)> =
            (0..w).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| code[(x, y)] == Color::Dark).collect();
        let actual: Vec<(usize, usize)> = code.dark_modules().collect();
        // dark_modules scans in row-major order, matching the construction above.
        assert_eq!(expected, actual);
    }

    #[test]
    fn for_url_uses_high_ec() {
        let code = QrCode::for_url(b"https://example.com").unwrap();
        assert_eq!(code.error_correction_level(), EcLevel::H);
    }

    #[test]
    fn for_wifi_encodes_with_special_chars() {
        let code = QrCode::for_wifi("My;Net", "a,b", "WPA").unwrap();
        assert!(code.width() > 0);
    }

    #[test]
    fn for_vcard_encodes() {
        let code = QrCode::for_vcard("John Doe", "+1234567890", "john@example.com").unwrap();
        assert!(code.width() > 0);
    }

    #[test]
    fn for_gs1_encodes() {
        let code = QrCode::for_gs1("010491234512345915970331301234561842").unwrap();
        assert!(code.width() > 0);
        // GS1 uses FNC1 first position; smallest fitting version, medium EC.
        assert!(!code.version().is_micro());
        assert_eq!(code.error_correction_level(), EcLevel::M);
    }

    #[test]
    fn structured_append_encodes_n_symbols() {
        let codes = QrCode::structured_append(b"hello structured append world", 3, EcLevel::M).unwrap();
        assert_eq!(codes.len(), 3);
        assert!(codes.iter().all(|c| !c.version().is_micro()));
    }

    #[test]
    fn structured_append_rejects_invalid_symbol_count() {
        assert_eq!(
            QrCode::structured_append(b"x", 1, EcLevel::M).err(),
            Some(QrError::InvalidStructuredAppend { value: 1 })
        );
        assert_eq!(
            QrCode::structured_append(b"x", 17, EcLevel::M).err(),
            Some(QrError::InvalidStructuredAppend { value: 17 })
        );
    }

    #[test]
    fn info_reports_metadata() {
        let code = QrCode::with_version(b"01234567", Version::Normal(1), EcLevel::M).unwrap();
        let info = code.info();
        assert_eq!(info.version(), Version::Normal(1));
        assert_eq!(info.ec_level(), EcLevel::M);
        assert_eq!(info.width(), code.width());
        assert_eq!(info.module_count(), code.width() * code.width());
        assert!(info.data_capacity_bytes() > 0);
        assert!(info.mask_pattern().is_some());
        assert!(info.mask_penalty_score().is_some());
        assert!(info.encoding_modes().contains(Mode::Numeric));
        assert!(!info.encoding_modes().contains(Mode::Byte));
        assert_eq!(info.remaining_capacity(), Some(87));
        assert_eq!(info.remaining_capacity_bits(), Some(87));
        // higher EC level => fewer data bytes for the same version
        let code_h = QrCode::with_version(b"01234567", Version::Normal(1), EcLevel::H).unwrap();
        assert!(info.data_capacity_bytes() > code_h.info().data_capacity_bytes());
    }

    #[test]
    fn info_reports_forced_encoding_mode() {
        let code = QrCode::builder(b"01234567").version(Version::Normal(1)).encoding_mode(Mode::Byte).build().unwrap();

        assert!(code.info().encoding_modes().contains(Mode::Byte));
        assert!(!code.info().encoding_modes().contains(Mode::Numeric));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn info_reports_unknown_mask_for_serialized_legacy_data() {
        let data = QrCode::new(b"legacy").unwrap().to_serializable();
        let code = QrCode::from_serializable(data);

        assert_eq!(code.info().mask_pattern(), None);
        assert_eq!(code.info().mask_penalty_score(), None);
        assert!(code.info().encoding_modes().is_empty());
        assert_eq!(code.info().remaining_capacity(), None);
    }

    #[test]
    fn colors_borrows_without_clone() {
        let code = QrCode::new(b"hello").unwrap();
        let borrowed = code.colors();
        assert_eq!(borrowed.len(), code.width() * code.width());
        // matches the cloning accessor
        assert_eq!(borrowed, code.to_colors().as_slice());
    }

    #[test]
    fn module_storage_reads_and_writes_grid() {
        let mut code = QrCode::new(b"hello").unwrap();
        let width = code.width();
        let before = CoreModuleStorage::get(&code, 0, 0);
        CoreModuleStorage::set(&mut code, 0, 0, !before);
        assert_eq!(CoreModuleStorage::width(&code), width);
        assert_eq!(CoreModuleStorage::height(&code), width);
        assert_eq!(CoreModuleStorage::modules(&code).len(), width * width);
        assert_eq!(CoreModuleStorage::get(&code, 0, 0), !before);
    }

    #[test]
    fn module_source_exposes_read_only_grid() {
        let code = QrCode::new(b"hello").unwrap();
        let width = code.width();
        assert_eq!(CoreModuleSource::width(&code), width);
        assert_eq!(CoreModuleSource::height(&code), width);
        assert_eq!(CoreModuleSource::modules(&code), code.colors());
        assert_eq!(CoreModuleSource::get(&code, 0, 0), code[(0, 0)]);
    }

    #[test]
    fn qr_symbol_exposes_metadata() {
        let code = QrCode::with_version(b"hello", Version::Normal(1), EcLevel::H).unwrap();

        assert_eq!(QrSymbol::version(&code), Version::Normal(1));
        assert_eq!(QrSymbol::error_correction_level(&code), EcLevel::H);
        assert_eq!(QrSymbol::quiet_zone(&code), 4);
    }

    #[test]
    fn qr_symbol_uses_micro_quiet_zone() {
        let code = QrCode::with_version(b"123", Version::Micro(1), EcLevel::L).unwrap();

        assert_eq!(QrSymbol::quiet_zone(&code), 2);
    }

    #[test]
    fn module_view_exposes_borrowed_source() {
        let code = QrCode::new(b"hello").unwrap();
        let view = code.module_view();

        assert_eq!(view.width(), code.width());
        assert_eq!(view.height(), code.width());
        assert_eq!(view.modules(), code.colors());
        assert_eq!(view.get(0, 0), code[(0, 0)]);
    }

    #[test]
    fn qr_code_ref_exposes_borrowed_symbol() {
        let code = QrCode::with_version(b"hello", Version::Normal(1), EcLevel::H).unwrap();
        let borrowed = code.as_ref();

        assert_eq!(borrowed.width(), code.width());
        assert_eq!(borrowed.height(), code.width());
        assert_eq!(borrowed.modules(), code.colors());
        assert_eq!(borrowed.get(0, 0), code[(0, 0)]);
        assert_eq!(borrowed.version(), code.version());
        assert_eq!(borrowed.error_correction_level(), code.error_correction_level());
        assert_eq!(borrowed.quiet_zone(), 4);
    }

    #[test]
    fn render_error_is_available_from_facade() {
        let err = crate::render::RenderError::InvalidModuleSource { width: 3, height: 2, len: 4 };

        assert_eq!(err.to_string(), "invalid module source dimensions: width=3, height=2, len=4");
    }

    #[test]
    fn renderer_trait_path_matches_builder_output() {
        let code = QrCode::new(b"hello").unwrap();
        let builder_output = code.render::<char>().build();
        let renderer = code.render::<char>();
        let trait_output = CoreRenderer::render(&renderer, &code).unwrap();
        assert_eq!(trait_output, builder_output);
    }

    #[test]
    fn render_builder_matches_render_output() {
        let code = QrCode::new(b"render builder").unwrap();

        assert_eq!(code.render_builder::<char>().build(), code.render::<char>().build());
    }

    #[cfg(feature = "async")]
    #[test]
    fn render_async_matches_render_output() {
        let code = QrCode::new(b"render async").unwrap();
        let expected = code.render::<char>().build();
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let rendered = runtime.block_on(code.render_async::<char>()).unwrap();

        assert_eq!(rendered, expected);
    }

    #[test]
    fn renderer_from_symbol_matches_qrcode_render() {
        let code = QrCode::new(b"hello").unwrap();

        let from_symbol = crate::render::Renderer::<char>::from_symbol(&code)
            .quiet_zone(false)
            .dark_color('X')
            .light_color('.')
            .build();
        let from_qrcode = code.render::<char>().quiet_zone(false).dark_color('X').light_color('.').build();
        assert_eq!(from_symbol, from_qrcode);
    }

    #[test]
    fn renderer_from_borrowed_symbol_matches_owned_symbol() {
        let code = QrCode::with_version(b"123", Version::Micro(1), EcLevel::L).unwrap();
        let borrowed = code.as_ref();

        let from_borrowed =
            crate::render::Renderer::<char>::from_symbol(&borrowed).dark_color('X').light_color('.').build();
        let from_owned = crate::render::Renderer::<char>::from_symbol(&code).dark_color('X').light_color('.').build();

        assert_eq!(borrowed.quiet_zone(), 2);
        assert_eq!(from_borrowed, from_owned);
    }

    #[test]
    fn renderer_trait_accepts_read_only_module_source() {
        let code = QrCode::new(b"hello").unwrap();
        let mut inverted = code.to_colors();
        for color in &mut inverted {
            *color = !*color;
        }
        let view = ModuleView::new(&inverted, code.width()).unwrap();
        let mut renderer = code.render::<char>();
        renderer.quiet_zone(false).dark_color('X').light_color('.');

        let trait_output = CoreRenderer::render(&renderer, &view).unwrap();
        let expected = crate::render::Renderer::<char>::from_source(&view, 4)
            .quiet_zone(false)
            .dark_color('X')
            .light_color('.')
            .build();
        let original = code.render::<char>().quiet_zone(false).dark_color('X').light_color('.').build();
        assert_eq!(trait_output, expected);
        assert_ne!(trait_output, original);
    }

    #[test]
    fn batch_encodes_many_and_short_circuits() {
        let codes = QrCode::batch(vec![b"hi"; 1000], EcLevel::M).unwrap();
        assert_eq!(codes.len(), 1000);
        // short-circuit: a 5000-byte input cannot fit even v40-L.
        let huge: Vec<u8> = (0..5000).map(|i| (i % 256) as u8).collect();
        let mixed: Vec<&[u8]> = vec![&b"ok"[..], &huge[..], &b"also ok"[..]];
        assert!(QrCode::batch(mixed, EcLevel::L).is_err());
    }

    #[test]
    fn batch_render_builds_stably_named_outputs() {
        let codes = QrCode::batch(["alpha", "beta"], EcLevel::M).unwrap();
        let rendered = QrCode::batch_render(&codes)
            .prefix("ticket-")
            .extension(".txt")
            .start_index(7)
            .index_width(3)
            .quiet_zone(false)
            .build::<char>();

        assert_eq!(rendered[0].name(), "ticket-007.txt");
        assert_eq!(rendered[1].name(), "ticket-008.txt");
        assert_eq!(rendered[0].image(), &codes[0].render::<char>().quiet_zone(false).build());
    }

    #[test]
    fn batch_render_can_omit_extension_and_apply_dimensions() {
        let codes = QrCode::batch(["alpha"], EcLevel::M).unwrap();
        let rendered =
            QrCode::batch_render(&codes).extension("").index_width(0).module_dimensions(1, 1).build::<char>();

        assert_eq!(rendered[0].name(), "qr-1");
        let (_, image) = rendered.into_iter().next().unwrap().into_parts();
        assert!(!image.is_empty());
    }

    #[test]
    fn batch_render_indices_continue_past_usize_max_without_duplicates() {
        let codes = QrCode::batch(["alpha", "beta", "gamma"], EcLevel::M).unwrap();
        let rendered = QrCode::batch_render(&codes).start_index(usize::MAX).extension("txt").build::<char>();
        for (offset, entry) in rendered.iter().enumerate() {
            let index = usize::MAX as u128 + offset as u128;
            assert_eq!(entry.name(), format!("qr-{index}.txt"));
        }
    }

    #[cfg(feature = "parallel")]
    #[test]
    fn par_batch_preserves_order_and_matches_batch() {
        let inputs = vec!["alpha", "beta", "gamma", "delta"];
        let sequential = QrCode::batch(inputs.clone(), EcLevel::Q).unwrap();
        let parallel = QrCode::par_batch(inputs, EcLevel::Q).unwrap();

        assert_eq!(parallel.iter().map(colors).collect::<Vec<_>>(), sequential.iter().map(colors).collect::<Vec<_>>());
    }

    #[cfg(feature = "parallel")]
    #[test]
    fn par_batch_returns_first_ordered_error() {
        let too_large_for_v1 = vec![b'x'; 32];
        let too_large_for_any_qr = vec![b'y'; qrcode_core::DEFAULT_MAX_DATA_LENGTH + 1];
        let inputs: Vec<&[u8]> = vec![b"ok", &too_large_for_v1, &too_large_for_any_qr];

        let sequential = match QrCode::batch(inputs.clone(), EcLevel::H) {
            Ok(_) => panic!("sequential batch should reject the oversized input"),
            Err(error) => error,
        };
        let parallel = match QrCode::par_batch(inputs, EcLevel::H) {
            Ok(_) => panic!("parallel batch should reject the oversized input"),
            Err(error) => error,
        };

        assert_eq!(parallel, sequential);
    }

    #[cfg(feature = "eps")]
    #[test]
    fn template_applies_colors() {
        let code = QrCode::new(b"template").unwrap();
        let minimal = code.render::<crate::render::eps::Color>().template(&crate::QrTemplate::minimal()).build();
        let dark = code.render::<crate::render::eps::Color>().template(&crate::QrTemplate::dark_mode()).build();
        // minimal => black foreground ("0 0 0 setrgbcolor"); dark_mode changes it.
        assert!(minimal.contains("0 0 0 setrgbcolor"), "minimal should use a black foreground");
        assert!(!dark.contains("0 0 0 setrgbcolor"), "dark_mode should change the foreground");
        assert_ne!(minimal, dark);
    }

    #[test]
    fn template_patch_inherits_unspecified_values() {
        let base = crate::QrTemplate::corporate().with_module_size(8, 9).with_quiet_zone(false);
        let patch = crate::QrTemplatePatch::new().dark_color("#112233").quiet_zone(true);
        let extended = base.extend(&patch);

        assert_eq!(extended.dark_color, "#112233");
        assert_eq!(extended.light_color, base.light_color);
        assert_eq!(extended.module_size, Some((8, 9)));
        assert!(extended.quiet_zone);
    }

    #[test]
    fn template_patch_can_clear_inherited_module_size() {
        let base = crate::QrTemplate::minimal().with_module_size(4, 4);
        let extended = base.extend(&crate::QrTemplatePatch::new().clear_module_size());

        assert_eq!(extended.module_size, None);
    }

    #[cfg(feature = "template-json")]
    #[test]
    fn template_json_helpers_round_trip_templates_and_patches() {
        let template = crate::QrTemplate::from_json_str(
            r##"{
                "dark_color":"#112233",
                "light_color":"#ffffff",
                "module_size":[4,5],
                "quiet_zone":false
            }"##,
        )
        .unwrap();
        assert_eq!(template.dark_color, "#112233");
        assert_eq!(template.module_size, Some((4, 5)));
        assert!(!template.quiet_zone);

        let encoded = template.to_json_string().unwrap();
        assert_eq!(crate::QrTemplate::from_json_str(&encoded).unwrap(), template);

        let patch = crate::QrTemplatePatch::from_json_str(r##"{"dark_color":"#445566","module_size":null}"##).unwrap();
        let extended = template.extend(&patch);
        assert_eq!(extended.dark_color, "#445566");
        assert_eq!(extended.light_color, template.light_color);
        assert_eq!(extended.module_size, None);
        assert!(!extended.quiet_zone);
        assert!(patch.to_json_string().unwrap().contains("#445566"));
    }

    #[cfg(feature = "template-json")]
    #[test]
    fn template_json_helpers_report_malformed_input() {
        assert!(crate::QrTemplate::from_json_str("{").is_err());
        assert!(crate::QrTemplatePatch::from_json_str(r#"{"quiet_zone":"yes"}"#).is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn template_patch_serde_preserves_absent_clear_and_set_module_sizes() {
        let base = crate::QrTemplate::minimal().with_module_size(4, 5);
        for (json, expected_patch, expected_size) in [
            ("{}", None, Some((4, 5))),
            (r#"{"module_size":null}"#, Some(None), None),
            (r#"{"module_size":[2,3]}"#, Some(Some((2, 3))), Some((2, 3))),
        ] {
            let patch: crate::QrTemplatePatch = serde_json::from_str(json).unwrap();
            assert_eq!(patch.module_size, expected_patch);
            let encoded = serde_json::to_string(&patch).unwrap();
            let decoded: crate::QrTemplatePatch = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, patch);
            assert_eq!(base.extend(&decoded).module_size, expected_size);
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn template_patch_json_serializes_only_overridden_fields() {
        assert_eq!(serde_json::to_string(&crate::QrTemplatePatch::new()).unwrap(), "{}");
        assert_eq!(
            serde_json::to_string(&crate::QrTemplatePatch::new().clear_module_size()).unwrap(),
            r#"{"module_size":null}"#
        );
        let patch = crate::QrTemplatePatch::new()
            .dark_color("#123456")
            .light_color("#abcdef")
            .module_size(2, 3)
            .quiet_zone(false);
        let encoded = serde_json::to_string(&patch).unwrap();
        assert_eq!(
            encoded,
            r##"{"dark_color":"#123456","light_color":"#abcdef","module_size":[2,3],"quiet_zone":false}"##
        );
        assert_eq!(serde_json::from_str::<crate::QrTemplatePatch>(&encoded).unwrap(), patch);
    }

    #[cfg(feature = "template-json")]
    #[test]
    fn template_json_patch_export_keeps_inherited_module_size() {
        let base = crate::QrTemplate::minimal().with_module_size(4, 5);
        let patch = crate::QrTemplatePatch::new().dark_color("#123456");
        let exported = patch.to_json_string().unwrap();
        assert!(!exported.contains("module_size"));
        let imported = crate::QrTemplatePatch::from_json_str(&exported).unwrap();
        assert_eq!(base.extend(&imported).module_size, Some((4, 5)));
        assert_eq!(base.extend(&imported).dark_color, "#123456");
    }

    #[test]
    fn analyze_reports_diagnostics() {
        let code = QrCode::with_version(b"01234567", Version::Normal(1), EcLevel::M).unwrap();
        let a = code.analyze();
        let total = code.width() * code.width();
        assert!(a.functional_modules() > 0, "should have functional modules");
        assert!(a.data_modules() > 0, "should have data modules");
        assert_eq!(a.functional_modules() + a.data_modules(), total);
        assert!(a.dark_ratio() > 0.0 && a.dark_ratio() < 1.0);
        let dark = code.colors().iter().filter(|c| **c == Color::Dark).count();
        assert!((a.dark_ratio() - dark as f64 / total as f64).abs() < 1e-9);
    }

    #[test]
    fn analyze_matches_functional_scan_for_every_version() {
        for version in (1..=40).map(Version::Normal).chain((1..=4).map(Version::Micro)) {
            let code = QrCode::with_version(b"1", version, EcLevel::L).unwrap();
            let width = code.width();
            let total = width * width;
            let functional =
                (0..width).map(|y| (0..width).filter(|&x| code.is_functional(x, y)).count()).sum::<usize>();
            let dark = code.colors().iter().filter(|&&color| color == Color::Dark).count();
            let analysis = code.analyze();

            assert_eq!(analysis.functional_modules(), functional, "{version:?}");
            assert_eq!(analysis.data_modules(), total - functional, "{version:?}");
            assert_eq!(analysis.dark_ratio(), dark as f64 / total as f64, "{version:?}");
        }
    }

    #[test]
    fn analyze_includes_reserved_version_information_in_functional_modules() {
        for version in [Version::Normal(7), Version::Normal(40)] {
            let mut bits = crate::bits::Bits::new(version);
            bits.push_numeric_data(b"1").unwrap();
            bits.push_terminator(EcLevel::L).unwrap();
            let (data, correction) = crate::ec::construct_codewords(&bits.into_bytes(), version, EcLevel::L).unwrap();
            let code = QrCode::with_version(b"1", version, EcLevel::L).unwrap();
            let analysis = code.analyze();
            let codeword_bits = (data.len() + correction.len()) * 8;
            assert_eq!(analysis.data_modules(), codeword_bits);
            assert_eq!(analysis.functional_modules(), code.width() * code.width() - codeword_bits);
            assert!(code.is_functional(code.width() - 9, 3));
            assert!(code.is_functional(4, code.width() - 9));
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn analyze_keeps_the_existing_scan_for_noncanonical_trusted_geometry() {
        let code = QrCode::from_serializable(crate::QrCodeData {
            version: crate::Version::Normal(3),
            ec_level: EcLevel::L,
            width: 2,
            content: vec![crate::Color::Light; 4],
        });
        let analysis = code.analyze();
        assert_eq!(analysis.functional_modules(), 4);
        assert_eq!(analysis.data_modules(), 0);
        assert_eq!(analysis.dark_ratio(), 0.0);
    }

    #[test]
    fn force_mode_without_version_auto_selects() {
        // Forcing Byte on digits must differ from auto (Numeric) without pinning a version.
        let auto = QrCode::new(b"0123456789").unwrap();
        let forced_byte = QrCode::builder(b"0123456789").force_mode(Mode::Byte).build().unwrap();
        assert_ne!(colors(&auto), colors(&forced_byte));
        // Forcing Numeric on digits matches auto (which also picks Numeric).
        let forced_num = QrCode::builder(b"0123456789").force_mode(Mode::Numeric).build().unwrap();
        assert_eq!(colors(&auto), colors(&forced_num));
        // Odd-length Kanji input surfaces InvalidCharacter via the length check.
        let err = QrCode::builder(b"\x93").force_mode(Mode::Kanji).build();
        assert!(matches!(err, Err(QrError::InvalidCharacter { .. })));
    }
}

#[cfg(all(test, feature = "image"))]
mod image_tests {
    use crate::{EcLevel, QrCode, Version};
    use image::{Luma, Rgb, load_from_memory};

    #[test]
    fn test_annex_i_qr_as_image() {
        let code = QrCode::new(b"01234567").unwrap();
        let image = code.render::<Luma<u8>>().build();
        let expected =
            load_from_memory(include_bytes!("../docs/images/test_annex_i_qr_as_image.png")).unwrap().to_luma8();
        assert_eq!(image.dimensions(), expected.dimensions());
        assert_eq!(image.into_raw(), expected.into_raw());
    }

    #[test]
    fn test_annex_i_micro_qr_as_image() {
        let code = QrCode::with_version(b"01234567", Version::Micro(2), EcLevel::L).unwrap();
        let image = code
            .render()
            .min_dimensions(200, 200)
            .dark_color(Rgb([128, 0, 0]))
            .light_color(Rgb([255, 255, 128]))
            .build();
        let expected =
            load_from_memory(include_bytes!("../docs/images/test_annex_i_micro_qr_as_image.png")).unwrap().to_rgb8();
        assert_eq!(image.dimensions(), expected.dimensions());
        assert_eq!(image.into_raw(), expected.into_raw());
    }
}

#[cfg(all(test, feature = "svg"))]
mod svg_tests {
    use crate::render::svg::Color as SvgColor;
    use crate::{EcLevel, QrCode, Version};

    #[test]
    fn test_annex_i_qr_as_svg() {
        let code = QrCode::new(b"01234567").unwrap();
        let image = code.render::<SvgColor>().build();
        let expected = include_str!("../docs/images/test_annex_i_qr_as_svg.svg");
        assert_eq!(&image, expected);
    }

    #[test]
    fn test_annex_i_micro_qr_as_svg() {
        let code = QrCode::with_version(b"01234567", Version::Micro(2), EcLevel::L).unwrap();
        let image = code
            .render()
            .min_dimensions(200, 200)
            .dark_color(SvgColor("#800000"))
            .light_color(SvgColor("#ffff80"))
            .build();
        let expected = include_str!("../docs/images/test_annex_i_micro_qr_as_svg.svg");
        assert_eq!(&image, expected);
    }
}

#[cfg(all(test, feature = "eps"))]
mod eps_tests {
    use crate::render::eps::Color as EpsColor;
    use crate::{EcLevel, QrCode, Version};

    #[test]
    fn test_annex_i_qr_as_eps() {
        let code = QrCode::new(b"01234567").unwrap();
        let image = code.render::<EpsColor>().build();
        let expected = include_str!("../docs/images/test_annex_i_qr_as_eps.eps");
        assert_eq!(&image, expected);
    }

    #[test]
    fn test_annex_i_micro_qr_as_eps() {
        let code = QrCode::with_version(b"01234567", Version::Micro(2), EcLevel::L).unwrap();
        let image = code
            .render()
            .min_dimensions(200, 200)
            .dark_color(EpsColor([0.5, 0.0, 0.0]))
            .light_color(EpsColor([1.0, 1.0, 0.5]))
            .build();
        let expected = include_str!("../docs/images/test_annex_i_micro_qr_as_eps.eps");
        assert_eq!(&image, expected);
    }
}

#[cfg(all(test, feature = "pic"))]
mod pic_tests {
    use crate::render::pic::Color as PicColor;
    use crate::{EcLevel, QrCode, Version};

    #[test]
    fn test_annex_i_qr_as_pic() {
        let code = QrCode::new(b"01234567").unwrap();
        let image = code.render::<PicColor>().build();
        let expected = include_str!("../docs/images/test_annex_i_qr_as_pic.pic");
        assert_eq!(&image, expected);
    }

    #[test]
    fn test_annex_i_micro_qr_as_pic() {
        let code = QrCode::with_version(b"01234567", Version::Micro(2), EcLevel::L).unwrap();
        let image = code.render::<PicColor>().min_dimensions(1, 1).build();
        let expected = include_str!("../docs/images/test_annex_i_micro_qr_as_pic.pic");
        assert_eq!(&image, expected);
    }
}
