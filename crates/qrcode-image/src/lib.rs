//! Image rendering support for `qrcode-rs`.
//!
//! This crate is the format-specific home for the image backend. The actual
//! renderer implementation is shared with [`qrcode-render`](qrcode_render) and re-exported
//! here so applications can depend on a narrow, image-focused crate without
//! changing the renderer API.
//!
//! The crate has no default features. Enable `image` for image pixels and
//! helpers; enable only `std` when an application needs the shared renderer
//! traits without pulling in the image library.
//!
//! # Example
//!
//! ```
//! # #[cfg(feature = "image")]
//! # {
//! use qrcode_core::Color;
//! use qrcode_image::{Luma, Renderer};
//!
//! let modules = [Color::Dark, Color::Light, Color::Light, Color::Dark];
//! let image = Renderer::<Luma<u8>>::new(&modules, 2, 1).build();
//! assert_eq!(image.dimensions(), (32, 32));
//! # }
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
#![deny(missing_docs)]

pub use qrcode_render::{Canvas, Pixel, RenderError, RenderTemplate, Renderer, StyledPixel};

#[cfg(feature = "image")]
use qrcode_core::ModuleSource;

#[cfg(feature = "image")]
pub mod image {
    //! Image crate types and image-specific QR helpers.

    pub use ::image::*;
    pub use qrcode_render::image::{
        Gradient, GradientDirection, ImageFormat, apply_gradient_background, encode_to_format, overlay_logo,
    };
}

#[cfg(feature = "image")]
pub use ::image::{DynamicImage, GrayImage, ImageBuffer, Luma, LumaA, Rgb, RgbImage, Rgba, RgbaImage};

#[cfg(feature = "image")]
pub use qrcode_render::image::{
    Gradient, GradientDirection, ImageFormat, apply_gradient_background, encode_to_format, overlay_logo,
};

#[cfg(feature = "image")]
/// Rendering options shared by the high-level image helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderOptions {
    /// Quiet-zone width in modules when [`Self::include_quiet_zone`] is true.
    pub quiet_zone: u32,
    /// Width of each QR module in output pixels.
    pub module_width: u32,
    /// Height of each QR module in output pixels.
    pub module_height: u32,
    /// Whether to include the quiet zone around the QR modules.
    pub include_quiet_zone: bool,
}

#[cfg(feature = "image")]
impl Default for RenderOptions {
    fn default() -> Self {
        Self { quiet_zone: 4, module_width: 8, module_height: 8, include_quiet_zone: true }
    }
}

#[cfg(feature = "image")]
impl RenderOptions {
    /// Validates the options before rendering.
    ///
    /// Module dimensions must be non-zero. A zero dimension is almost always
    /// a caller configuration error, so the high-level helpers report it
    /// instead of silently changing it to one pixel.
    ///
    /// # Errors
    ///
    /// Returns [`ImageRenderError::InvalidModuleDimensions`] when either
    /// module dimension is zero.
    pub const fn validate(self) -> Result<(), ImageRenderError> {
        if self.module_width == 0 || self.module_height == 0 {
            return Err(ImageRenderError::InvalidModuleDimensions {
                width: self.module_width,
                height: self.module_height,
            });
        }
        Ok(())
    }

    /// Sets the quiet-zone width in modules.
    #[must_use]
    pub const fn quiet_zone(mut self, quiet_zone: u32) -> Self {
        self.quiet_zone = quiet_zone;
        self
    }

    /// Sets the output size of each QR module in pixels.
    #[must_use]
    pub const fn module_size(mut self, width: u32, height: u32) -> Self {
        self.module_width = width;
        self.module_height = height;
        self
    }

    /// Disables the quiet zone around the QR modules.
    #[must_use]
    pub const fn without_quiet_zone(mut self) -> Self {
        self.include_quiet_zone = false;
        self
    }
}

#[cfg(feature = "image")]
/// Errors returned by the high-level image rendering helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageRenderError {
    /// The shared renderer rejected the source grid or the backend resource limits.
    Render(RenderError),
    /// A module dimension was set to zero.
    InvalidModuleDimensions {
        /// Requested width of each module in pixels.
        width: u32,
        /// Requested height of each module in pixels.
        height: u32,
    },
    /// The requested output dimensions exceed the image crate's `u32` limits.
    OutputTooLarge {
        /// Requested output width in pixels.
        width: u32,
        /// Requested output height in pixels.
        height: u32,
    },
}

#[cfg(feature = "image")]
impl core::fmt::Display for ImageRenderError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Render(error) => error.fmt(f),
            Self::InvalidModuleDimensions { width, height } => {
                write!(f, "module dimensions must be non-zero: {width}x{height}")
            }
            Self::OutputTooLarge { width, height } => {
                write!(f, "requested image dimensions are too large: {width}x{height}")
            }
        }
    }
}

#[cfg(feature = "image")]
impl std::error::Error for ImageRenderError {}

#[cfg(feature = "image")]
impl From<RenderError> for ImageRenderError {
    fn from(error: RenderError) -> Self {
        Self::Render(error)
    }
}

#[cfg(feature = "image")]
/// Errors returned by direct source-to-image encoding helpers.
#[derive(Debug)]
pub enum EncodeError {
    /// Rendering the source failed.
    Render(ImageRenderError),
    /// Encoding the rendered image failed.
    Image(::image::ImageError),
}

#[cfg(feature = "image")]
impl core::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Render(error) => error.fmt(f),
            Self::Image(error) => error.fmt(f),
        }
    }
}

#[cfg(feature = "image")]
impl std::error::Error for EncodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Render(error) => Some(error),
            Self::Image(error) => Some(error),
        }
    }
}

#[cfg(feature = "image")]
/// Renders any borrowed module source with the image backend.
///
/// The source remains borrowed and the options are applied consistently to
/// any image pixel type supported by `qrcode-render`.
///
/// # Errors
///
/// Returns an error for malformed module grids, when the requested image
/// dimensions cannot be represented by the `image` crate, or when the image
/// pixel buffer exceeds the shared backend resource limits.
pub fn render<P, S>(source: &S, options: RenderOptions) -> Result<P::Image, ImageRenderError>
where
    P: Pixel,
    S: ModuleSource + ?Sized,
{
    options.validate()?;
    let mut renderer = Renderer::<P>::try_from_source(source, options.quiet_zone)?;
    let module_width = options.module_width;
    let module_height = options.module_height;
    let quiet_zone = if options.include_quiet_zone { options.quiet_zone } else { 0 };
    let quiet_zone_pixels =
        quiet_zone.checked_mul(2).ok_or(ImageRenderError::OutputTooLarge { width: u32::MAX, height: u32::MAX })?;
    let total_modules = (source.width() as u32)
        .checked_add(quiet_zone_pixels)
        .ok_or(ImageRenderError::OutputTooLarge { width: u32::MAX, height: u32::MAX })?;
    let width = total_modules
        .checked_mul(module_width)
        .ok_or(ImageRenderError::OutputTooLarge { width: u32::MAX, height: u32::MAX })?;
    let height =
        total_modules.checked_mul(module_height).ok_or(ImageRenderError::OutputTooLarge { width, height: u32::MAX })?;
    let _ = (width, height);
    renderer.module_dimensions(module_width, module_height).quiet_zone(options.include_quiet_zone);
    renderer.try_build().map_err(ImageRenderError::Render)
}

#[cfg(feature = "image")]
/// Renders a module source as an RGBA8 image.
pub fn render_rgba<S>(source: &S, options: RenderOptions) -> Result<RgbaImage, ImageRenderError>
where
    S: ModuleSource + ?Sized,
{
    render::<Rgba<u8>, _>(source, options)
}

#[cfg(feature = "image")]
/// Renders a module source as a grayscale 8-bit image.
pub fn render_luma<S>(source: &S, options: RenderOptions) -> Result<GrayImage, ImageRenderError>
where
    S: ModuleSource + ?Sized,
{
    render::<Luma<u8>, _>(source, options)
}

#[cfg(feature = "image")]
/// Renders a module source as a dynamic RGBA8 image.
pub fn render_dynamic<S>(source: &S, options: RenderOptions) -> Result<DynamicImage, ImageRenderError>
where
    S: ModuleSource + ?Sized,
{
    Ok(DynamicImage::ImageRgba8(render_rgba(source, options)?))
}

#[cfg(feature = "image")]
fn encode_source<S>(source: &S, options: RenderOptions, format: ImageFormat) -> Result<Vec<u8>, EncodeError>
where
    S: ModuleSource + ?Sized,
{
    let image = match format {
        ImageFormat::Jpeg => {
            DynamicImage::ImageRgb8(render::<Rgb<u8>, _>(source, options).map_err(EncodeError::Render)?)
        }
        _ => render_dynamic(source, options).map_err(EncodeError::Render)?,
    };
    encode_to_format(&image, format).map_err(EncodeError::Image)
}

#[cfg(feature = "image")]
/// Renders and encodes a module source as PNG bytes.
pub fn encode_png<S>(source: &S, options: RenderOptions) -> Result<Vec<u8>, EncodeError>
where
    S: ModuleSource + ?Sized,
{
    encode_source(source, options, ImageFormat::Png)
}

#[cfg(feature = "image")]
/// Renders and encodes a module source as JPEG bytes.
///
/// Renders directly in RGB8, avoiding an intermediate RGBA8 image and its
/// conversion. The shared pixel-buffer budget therefore counts three bytes per
/// output pixel; this can fit dimensions rejected by the four-byte RGBA8 path.
pub fn encode_jpeg<S>(source: &S, options: RenderOptions) -> Result<Vec<u8>, EncodeError>
where
    S: ModuleSource + ?Sized,
{
    encode_source(source, options, ImageFormat::Jpeg)
}

#[cfg(all(test, feature = "image"))]
mod tests {
    use super::{
        EncodeError, ImageRenderError, Luma, RenderError, RenderOptions, Renderer, Rgb, encode_jpeg, encode_png,
        render, render_dynamic, render_luma, render_rgba,
    };
    use qrcode_core::{Color, ModuleView};

    #[test]
    fn image_backend_reexports_rendered_pixels() {
        let modules = [Color::Dark, Color::Light, Color::Light, Color::Dark];
        let image = Renderer::<Luma<u8>>::new(&modules, 2, 1).build();

        assert_eq!(image.dimensions(), (32, 32));
        assert_eq!(image.get_pixel(8, 8).0, [0]);
        assert_eq!(image.get_pixel(16, 8).0, [255]);
    }

    #[test]
    fn high_level_render_honors_options_without_quiet_zone() {
        let modules = [Color::Dark, Color::Light, Color::Light, Color::Dark];
        let source = ModuleView::new(&modules, 2).expect("valid test grid");
        let image = render_luma(&source, RenderOptions::default().module_size(3, 2).without_quiet_zone())
            .expect("source is valid");

        assert_eq!(image.dimensions(), (6, 4));
    }

    #[test]
    fn source_helpers_encode_png_and_jpeg() {
        let modules = [Color::Dark, Color::Light, Color::Light, Color::Dark];
        let source = ModuleView::new(&modules, 2).expect("valid test grid");
        let options = RenderOptions::default().module_size(2, 2);

        let png = encode_png(&source, options).expect("PNG encoding should succeed");
        let jpeg = encode_jpeg(&source, options).expect("JPEG encoding should succeed");

        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff]));
    }

    #[test]
    fn direct_rgb_jpeg_matches_previous_rgba_pipeline_byte_for_byte() {
        let modules = [
            Color::Dark,
            Color::Light,
            Color::Dark,
            Color::Light,
            Color::Dark,
            Color::Light,
            Color::Dark,
            Color::Light,
            Color::Light,
        ];
        let source = ModuleView::new(&modules, 3).expect("valid test grid");
        for options in [
            RenderOptions::default(),
            RenderOptions::default().module_size(1, 1).without_quiet_zone(),
            RenderOptions::default().module_size(2, 7).without_quiet_zone(),
            RenderOptions::default().module_size(7, 8).quiet_zone(1),
            RenderOptions::default().module_size(8, 8).quiet_zone(2),
            RenderOptions::default().module_size(32, 8).quiet_zone(1),
            RenderOptions::default().module_size(8, 64).quiet_zone(1),
            RenderOptions::default().module_size(32, 64).without_quiet_zone(),
        ] {
            let previous_image = render_dynamic(&source, options).unwrap();
            let previous = super::encode_to_format(&previous_image, super::ImageFormat::Jpeg).unwrap();
            let actual = encode_jpeg(&source, options).unwrap();
            assert_eq!(actual, previous, "options {options:?}");
        }
    }

    #[test]
    fn dynamic_render_returns_rgba_image() {
        let modules = [Color::Dark, Color::Light, Color::Light, Color::Dark];
        let source = ModuleView::new(&modules, 2).expect("valid test grid");
        let image = render_dynamic(&source, RenderOptions::default().without_quiet_zone()).expect("source is valid");

        assert_eq!(image.color(), ::image::ColorType::Rgba8);
    }

    #[test]
    fn oversized_output_is_rejected_before_building() {
        let modules = [Color::Dark];
        let source = ModuleView::new(&modules, 1).expect("valid test grid");
        let error = render_luma(&source, RenderOptions::default().module_size(u32::MAX, 1)).unwrap_err();

        assert!(matches!(error, super::ImageRenderError::OutputTooLarge { .. }));
    }

    #[test]
    fn image_helpers_return_backend_budget_errors_without_allocating() {
        let modules = [Color::Dark];
        let source = ModuleView::new(&modules, 1).expect("valid test grid");
        let options = RenderOptions::default().module_size(65_536, 65_536).without_quiet_zone();
        let expected = ImageRenderError::Render(RenderError::OutputTooLarge);

        assert_eq!(render_luma(&source, options).unwrap_err(), expected);
        assert_eq!(render_rgba(&source, options).unwrap_err(), expected);
        assert_eq!(render_dynamic(&source, options).unwrap_err(), expected);
        assert_eq!(render::<Rgb<u16>, _>(&source, options).unwrap_err(), expected);
        assert_eq!(render::<Rgb<f64>, _>(&source, options).unwrap_err(), expected);
    }

    #[test]
    fn encoders_preserve_backend_budget_errors_without_allocating() {
        let modules = [Color::Light];
        let source = ModuleView::new(&modules, 1).expect("valid test grid");
        let options = RenderOptions::default().module_size(65_536, 65_536).without_quiet_zone();

        for result in [encode_png(&source, options), encode_jpeg(&source, options)] {
            assert!(matches!(result, Err(EncodeError::Render(ImageRenderError::Render(RenderError::OutputTooLarge)))));
        }
    }

    #[test]
    fn high_level_rgba_render_preserves_exact_non_square_module_pixels() {
        let modules = [Color::Dark, Color::Light, Color::Light, Color::Dark];
        let source = ModuleView::new(&modules, 2).expect("valid test grid");
        let options = RenderOptions::default().module_size(3, 2).without_quiet_zone();
        let actual = render_rgba(&source, options).unwrap();
        let expected = ::image::RgbaImage::from_fn(6, 4, |x, y| {
            let index = (y / 2 * 2 + x / 3) as usize;
            if modules[index] == Color::Dark { ::image::Rgba([0, 0, 0, 255]) } else { ::image::Rgba([255; 4]) }
        });
        assert_eq!(actual, expected);
    }

    #[test]
    fn zero_module_dimensions_are_rejected() {
        let modules = [Color::Dark];
        let source = ModuleView::new(&modules, 1).expect("valid test grid");

        let width_error = render_luma(&source, RenderOptions::default().module_size(0, 2)).unwrap_err();
        assert!(matches!(width_error, super::ImageRenderError::InvalidModuleDimensions { width: 0, height: 2 }));

        let height_error = render_luma(&source, RenderOptions::default().module_size(2, 0)).unwrap_err();
        assert!(matches!(height_error, super::ImageRenderError::InvalidModuleDimensions { width: 2, height: 0 }));
    }

    #[test]
    fn render_options_validation_is_const_friendly() {
        const VALID: Result<(), super::ImageRenderError> =
            RenderOptions { quiet_zone: 4, module_width: 8, module_height: 8, include_quiet_zone: true }.validate();
        const INVALID: Result<(), super::ImageRenderError> =
            RenderOptions { quiet_zone: 4, module_width: 0, module_height: 8, include_quiet_zone: true }.validate();

        assert!(VALID.is_ok());
        assert!(matches!(INVALID, Err(super::ImageRenderError::InvalidModuleDimensions { width: 0, height: 8 })));
    }
}
