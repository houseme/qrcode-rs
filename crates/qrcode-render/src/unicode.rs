//! UTF-8 rendering, with various pixel densities.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use crate::{Canvas as RenderCanvas, Color, Pixel, RenderError, check_buffer_size, checked_area};

fn layout(
    width: u32,
    height: u32,
    row_group: usize,
    col_step: usize,
    glyph_bytes: usize,
) -> Result<(usize, usize), RenderError> {
    let area = checked_area(width, height)?;
    if area == 0 {
        return Ok((0, 0));
    }
    let rows = (height as usize).div_ceil(row_group);
    let cols = (width as usize).div_ceil(col_step);
    let capacity = rows
        .checked_mul(cols)
        .and_then(|glyphs| glyphs.checked_mul(glyph_bytes))
        .and_then(|bytes| bytes.checked_add(rows - 1))
        .ok_or(RenderError::OutputTooLarge)?;
    check_buffer_size(area.checked_add(capacity).ok_or(RenderError::OutputTooLarge)?)?;
    Ok((area, capacity))
}

//{{{ Shared macro for bit-packed canvas

/// Generates a `Canvas` implementation for Unicode renderers that pack multiple
/// vertical pixels into a single `u8` cell. The `into_image` method processes
/// `ROW_GROUP` rows at a time with zero intermediate allocations.
macro_rules! impl_bit_canvas {
    ($canvas:ident, $pixel:ident, $row_group:expr, $col_step:expr, $glyph_bytes:expr, $push:ident, $encode:ident) => {
        #[doc(hidden)]
        pub struct $canvas {
            canvas: Vec<u8>,
            width: u32,
            height: u32,
            dark_pixel: u8,
            output_capacity: usize,
        }

        impl RenderCanvas for $canvas {
            type Pixel = $pixel;
            type Image = String;

            fn new(width: u32, height: u32, dark_pixel: $pixel, light_pixel: $pixel) -> Self {
                let (area, output_capacity) = layout(width, height, $row_group, $col_step, $glyph_bytes)
                    .unwrap_or_else(|error| panic!("{error}"));
                let a = vec![light_pixel.value(); area];
                $canvas { width, height, canvas: a, dark_pixel: dark_pixel.value(), output_capacity }
            }

            fn validate_dimensions(
                width: u32,
                height: u32,
                _dark: &$pixel,
                _light: &$pixel,
            ) -> Result<(), RenderError> {
                layout(width, height, $row_group, $col_step, $glyph_bytes).map(|_| ())
            }

            fn draw_dark_pixel(&mut self, x: u32, y: u32) {
                self.canvas[x as usize + y as usize * self.width as usize] = self.dark_pixel;
            }

            fn draw_dark_rect(&mut self, left: u32, top: u32, width: u32, height: u32) {
                if width == 0 || height == 0 {
                    return;
                }
                if width == 1 && height == 1 {
                    self.draw_dark_pixel(left, top);
                    return;
                }
                assert!(
                    left < self.width && top < self.height && width <= self.width - left && height <= self.height - top,
                    "rectangle exceeds canvas dimensions"
                );
                let stride = self.width as usize;
                let left = left as usize;
                let width = width as usize;
                for y in top..top + height {
                    let start = y as usize * stride + left;
                    self.canvas[start..start + width].fill(self.dark_pixel);
                }
            }

            fn into_image(self) -> String {
                let w = self.width as usize;
                let data = &self.canvas;
                if data.is_empty() {
                    return String::new();
                }
                let row_group = $row_group;
                let empty: &[u8] = &[];
                let col_step: usize = $col_step;
                let row_count = data.len() / w;
                let mut out = String::with_capacity(self.output_capacity);

                for group_start in (0..row_count).step_by(row_group) {
                    let actual = row_group.min(row_count - group_start);
                    let mut group: [&[u8]; $row_group] = [empty; $row_group];
                    for i in 0..actual {
                        let row_start = (group_start + i) * w;
                        group[i] = &data[row_start..row_start + w];
                    }
                    for col in (0..w).step_by(col_step) {
                        out.$push($encode(&group, col));
                    }
                    if group_start + actual < row_count {
                        out.push('\n');
                    }
                }
                out
            }
        }
    };
}

//}}}
//{{{ Dense1x2 — half-block, 2 rows per character

const CODEPAGE: [&str; 4] = [" ", "\u{2584}", "\u{2580}", "\u{2588}"];

/// Unicode renderer packing 2 vertical pixels per character using half-block
/// elements (U+2580–U+2588). Use with `QrCode::render::<Dense1x2>()`.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Dense1x2 {
    /// A dark module.
    Dark,
    /// A light module.
    Light,
}

impl Pixel for Dense1x2 {
    type Image = String;
    type Canvas = Canvas1x2;
    fn default_unit_size() -> (u32, u32) {
        (1, 1)
    }
    fn default_color(color: Color) -> Dense1x2 {
        color.select(Dense1x2::Dark, Dense1x2::Light)
    }
}

impl Dense1x2 {
    const fn value(self) -> u8 {
        match self {
            Dense1x2::Dark => 1,
            Dense1x2::Light => 0,
        }
    }
}

fn encode_1x2(rows: &[&[u8]], col: usize) -> &'static str {
    let top = rows[0].get(col).copied().unwrap_or(0);
    let bot = rows[1].get(col).copied().unwrap_or(0);
    CODEPAGE[usize::from(top * 2 + bot)]
}

impl_bit_canvas!(Canvas1x2, Dense1x2, 2, 1, 3, push_str, encode_1x2);

//}}}
//{{{ Dense2x2 — quadrant blocks (U+2596–U+259F), 2×2 per character

/// The 16 quadrant characters.
/// Bit layout: bit 0 = top-left, bit 1 = top-right, bit 2 = bottom-left, bit 3 = bottom-right.
const QUADRANT: [&str; 16] = [
    " ",        // 0b0000
    "\u{2598}", // 0b0001 top-left
    "\u{259D}", // 0b0010 top-right
    "\u{2580}", // 0b0011 top
    "\u{2596}", // 0b0100 bottom-left
    "\u{258C}", // 0b0101 left
    "\u{259E}", // 0b0110 anti-diagonal
    "\u{259B}", // 0b0111 all except bottom-right
    "\u{2597}", // 0b1000 bottom-right
    "\u{259A}", // 0b1001 diagonal
    "\u{2590}", // 0b1010 right
    "\u{259C}", // 0b1011 all except bottom-left
    "\u{2584}", // 0b1100 bottom
    "\u{2599}", // 0b1101 all except top-right
    "\u{259F}", // 0b1110 all except top-left
    "\u{2588}", // 0b1111 full
];

/// Unicode renderer packing a 2×2 block of pixels per character using
/// quadrant elements (U+2596–U+259F).
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Dense2x2 {
    /// A dark module.
    Dark,
    /// A light module.
    Light,
}

impl Pixel for Dense2x2 {
    type Image = String;
    type Canvas = Canvas2x2;
    fn default_unit_size() -> (u32, u32) {
        (1, 1)
    }
    fn default_color(color: Color) -> Dense2x2 {
        color.select(Dense2x2::Dark, Dense2x2::Light)
    }
}

impl Dense2x2 {
    const fn value(self) -> u8 {
        match self {
            Dense2x2::Dark => 1,
            Dense2x2::Light => 0,
        }
    }
}

fn encode_2x2(rows: &[&[u8]], col: usize) -> &'static str {
    let tl = rows[0][col] & 1;
    let tr = rows[0].get(col + 1).copied().unwrap_or(0) & 1;
    let bl = rows[1].get(col).copied().unwrap_or(0) & 1;
    let br = rows[1].get(col + 1).copied().unwrap_or(0) & 1;
    QUADRANT[(tl | (tr << 1) | (bl << 2) | (br << 3)) as usize]
}

impl_bit_canvas!(Canvas2x2, Dense2x2, 2, 2, 3, push_str, encode_2x2);

//}}}
//{{{ Braille (U+2800–U+28FF), 2×4 dots per character

/// UTF-8 rendering using Braille characters (U+2800–U+28FF).
///
/// Each character encodes a 2×4 grid of 8 dots, yielding 8 pixels per
/// character — the highest density among Unicode renderers.
///
/// # Example
///
/// ```
/// use qrcode_core::Color as ModuleColor;
/// use qrcode_render::{Renderer, unicode::Braille};
///
/// let modules = [ModuleColor::Dark; 16];
/// let text = Renderer::<Braille>::new(&modules, 4, 0).module_dimensions(1, 1).build();
/// println!("{}", text);
/// ```
/// Unicode renderer packing a 2×4 block of pixels per character using Braille
/// patterns (U+2800–U+28FF) — the densest text output.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Braille {
    /// A dark module.
    Dark,
    /// A light module.
    Light,
}

impl Pixel for Braille {
    type Image = String;
    type Canvas = CanvasBraille;
    fn default_unit_size() -> (u32, u32) {
        (1, 1)
    }
    fn default_color(color: Color) -> Braille {
        color.select(Braille::Dark, Braille::Light)
    }
}

impl Braille {
    const fn value(self) -> u8 {
        match self {
            Braille::Dark => 1,
            Braille::Light => 0,
        }
    }
}

/// Precomputed UTF-8 encodings for all 256 Braille code points (U+2800–U+28FF).
const BRAILLE_UTF8: [[u8; 3]; 256] = {
    let mut table = [[0u8; 3]; 256];
    let mut i = 0usize;
    while i < 256 {
        let cp = 0x2800u32 + i as u32;
        table[i][0] = ((cp >> 12) & 0x0F) as u8 | 0xE0;
        table[i][1] = ((cp >> 6) & 0x3F) as u8 | 0x80;
        table[i][2] = (cp & 0x3F) as u8 | 0x80;
        i += 1;
    }
    table
};

fn encode_braille(rows: &[&[u8]], col: usize) -> &'static str {
    let d1 = rows[0].get(col).copied().unwrap_or(0) & 1;
    let d2 = rows[1].get(col).copied().unwrap_or(0) & 1;
    let d3 = rows[2].get(col).copied().unwrap_or(0) & 1;
    let d4 = rows[0].get(col + 1).copied().unwrap_or(0) & 1;
    let d5 = rows[1].get(col + 1).copied().unwrap_or(0) & 1;
    let d6 = rows[2].get(col + 1).copied().unwrap_or(0) & 1;
    let d7 = rows[3].get(col).copied().unwrap_or(0) & 1;
    let d8 = rows[3].get(col + 1).copied().unwrap_or(0) & 1;

    let bits = d1 | (d2 << 1) | (d3 << 2) | (d4 << 3) | (d5 << 4) | (d6 << 5) | (d7 << 6) | (d8 << 7);
    // SAFETY: BRAILLE_UTF8[bits] is valid UTF-8 for U+2800+bits.
    unsafe { core::str::from_utf8_unchecked(&BRAILLE_UTF8[bits as usize]) }
}

impl_bit_canvas!(CanvasBraille, Braille, 4, 2, 3, push_str, encode_braille);

//}}}
//{{{ Dense3x2 — sextant and block characters, 3×2 per character

/// UTF-8 rendering using Unicode sextant characters (U+1FB00–U+1FB3B)
/// and the existing half- and full-block characters.
///
/// Each character encodes a 3×2 grid of 6 cells, yielding 6 pixels per
/// character — between Dense2x2 (4 px) and Braille (8 px) in density.
///
/// Bit layout (per Unicode sextant specification):
///
/// ```text
/// bit0 bit1     row0[col] row0[col+1]
/// bit2 bit3  =  row1[col] row1[col+1]
/// bit4 bit5     row2[col] row2[col+1]
/// ```
///
/// # Example
///
/// ```
/// use qrcode_core::Color as ModuleColor;
/// use qrcode_render::{Renderer, unicode::Dense3x2};
///
/// let modules = [ModuleColor::Dark; 36];
/// let text = Renderer::<Dense3x2>::new(&modules, 6, 0).module_dimensions(1, 1).build();
/// println!("{}", text);
/// ```
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Dense3x2 {
    /// A dark module.
    Dark,
    /// A light module.
    Light,
}

impl Pixel for Dense3x2 {
    type Image = String;
    type Canvas = Canvas3x2;
    fn default_unit_size() -> (u32, u32) {
        (1, 1)
    }
    fn default_color(color: Color) -> Dense3x2 {
        color.select(Dense3x2::Dark, Dense3x2::Light)
    }
}

impl Dense3x2 {
    const fn value(self) -> u8 {
        match self {
            Dense3x2::Dark => 1,
            Dense3x2::Light => 0,
        }
    }
}

// Indexed by the occupancy mask in Unicode sextant numbering order.
// Empty, left half, right half, and full masks reuse existing block glyphs.
#[rustfmt::skip]
const SEXTANT: [char; 64] = [
    ' ', '\u{1FB00}', '\u{1FB01}', '\u{1FB02}', '\u{1FB03}', '\u{1FB04}', '\u{1FB05}', '\u{1FB06}',
    '\u{1FB07}', '\u{1FB08}', '\u{1FB09}', '\u{1FB0A}', '\u{1FB0B}', '\u{1FB0C}', '\u{1FB0D}', '\u{1FB0E}',
    '\u{1FB0F}', '\u{1FB10}', '\u{1FB11}', '\u{1FB12}', '\u{1FB13}', '\u{258C}', '\u{1FB14}', '\u{1FB15}',
    '\u{1FB16}', '\u{1FB17}', '\u{1FB18}', '\u{1FB19}', '\u{1FB1A}', '\u{1FB1B}', '\u{1FB1C}', '\u{1FB1D}',
    '\u{1FB1E}', '\u{1FB1F}', '\u{1FB20}', '\u{1FB21}', '\u{1FB22}', '\u{1FB23}', '\u{1FB24}', '\u{1FB25}',
    '\u{1FB26}', '\u{1FB27}', '\u{2590}', '\u{1FB28}', '\u{1FB29}', '\u{1FB2A}', '\u{1FB2B}', '\u{1FB2C}',
    '\u{1FB2D}', '\u{1FB2E}', '\u{1FB2F}', '\u{1FB30}', '\u{1FB31}', '\u{1FB32}', '\u{1FB33}', '\u{1FB34}',
    '\u{1FB35}', '\u{1FB36}', '\u{1FB37}', '\u{1FB38}', '\u{1FB39}', '\u{1FB3A}', '\u{1FB3B}', '\u{2588}',
];

fn encode_3x2(rows: &[&[u8]], col: usize) -> char {
    fn pair(row: &[u8], col: usize) -> u8 {
        match row.get(col..) {
            Some([left, right, ..]) => left | (right << 1),
            Some([left]) => *left,
            _ => 0,
        }
    }

    let bits = pair(rows[0], col) | (pair(rows[1], col) << 2) | (pair(rows[2], col) << 4);
    SEXTANT[usize::from(bits & 0b11_1111)]
}

impl_bit_canvas!(Canvas3x2, Dense3x2, 3, 2, 4, push, encode_3x2);

//}}}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use crate::{MAX_BUFFER_BYTES, Renderer};

    fn assert_safe_dimensions<P: Pixel<Image = String>>() {
        let dark = P::default_color(Color::Dark);
        let light = P::default_color(Color::Light);
        for (width, height) in [(65_536, 65_536), (u32::MAX, u32::MAX)] {
            assert_eq!(P::Canvas::validate_dimensions(width, height, &dark, &light), Err(RenderError::OutputTooLarge));
        }
        for (width, height) in [(0, 0), (0, u32::MAX), (u32::MAX, 0)] {
            assert_eq!(P::Canvas::new(width, height, dark, light).into_image(), "");
        }
        let modules = [Color::Dark];
        assert_eq!(
            Renderer::<P>::new(&modules, 1, 0).module_dimensions(65_536, 65_536).try_build(),
            Err(RenderError::OutputTooLarge)
        );
    }

    #[test]
    fn all_unicode_backends_guard_large_and_empty_dimensions() {
        assert_safe_dimensions::<Dense1x2>();
        assert_safe_dimensions::<Dense2x2>();
        assert_safe_dimensions::<Braille>();
        assert_safe_dimensions::<Dense3x2>();
    }

    fn assert_rectangles_match_pixels<P: Pixel<Image = String>>() {
        for inverted in [false, true] {
            let dark = P::default_color(if inverted { Color::Light } else { Color::Dark });
            let light = P::default_color(if inverted { Color::Dark } else { Color::Light });
            for (left, top, width, height) in [(0, 0, 1, 1), (1, 1, 3, 5), (6, 0, 1, 9), (0, 8, 7, 1), (0, 0, 7, 9)] {
                let mut actual = P::Canvas::new(7, 9, dark, light);
                let mut expected = P::Canvas::new(7, 9, dark, light);
                actual.draw_dark_rect(left, top, width, height);
                actual.draw_dark_rect(left, top, width, height);
                for y in top..top + height {
                    for x in left..left + width {
                        expected.draw_dark_pixel(x, y);
                    }
                }
                assert_eq!(actual.into_image(), expected.into_image());
            }
        }
    }

    #[test]
    fn unicode_rectangles_preserve_all_density_layouts_and_inverted_padding() {
        assert_rectangles_match_pixels::<Dense1x2>();
        assert_rectangles_match_pixels::<Dense2x2>();
        assert_rectangles_match_pixels::<Braille>();
        assert_rectangles_match_pixels::<Dense3x2>();
    }

    #[test]
    #[should_panic(expected = "rectangle exceeds canvas dimensions")]
    fn unicode_rectangle_cannot_alias_the_next_row() {
        let mut canvas = Canvas1x2::new(3, 2, Dense1x2::Dark, Dense1x2::Light);
        canvas.draw_dark_rect(3, 0, 2, 1);
    }

    #[test]
    fn unicode_budget_counts_multibyte_output() {
        let width = (MAX_BUFFER_BYTES / 4) as u32;
        assert!(Canvas1x2::validate_dimensions(width, 1, &Dense1x2::Dark, &Dense1x2::Light).is_ok());
        assert_eq!(
            Canvas1x2::validate_dimensions(width + 1, 1, &Dense1x2::Dark, &Dense1x2::Light),
            Err(RenderError::OutputTooLarge)
        );
    }

    #[test]
    fn odd_rows_preserve_padding_and_have_no_trailing_newline() {
        let mut canvas = Canvas1x2::new(3, 3, Dense1x2::Dark, Dense1x2::Light);
        canvas.draw_dark_pixel(0, 2);
        assert_eq!(canvas.into_image(), "   \n▀  ");
        let modules = [Color::Dark; 9];
        let output = Renderer::<Dense3x2>::new(&modules, 3, 0).build();
        assert_eq!(output, "\u{2588}\u{258C}");
    }

    #[test]
    #[should_panic(expected = "rendered output exceeds coordinate or backend resource limits")]
    fn direct_unicode_constructor_rejects_excessive_area() {
        let _ = Canvas1x2::new(65_536, 65_536, Dense1x2::Dark, Dense1x2::Light);
    }
}

#[test]
fn test_render_to_utf8_string() {
    use crate::Renderer;
    let colors = &[Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image: String = Renderer::<Dense1x2>::new(colors, 2, 1).build();

    assert_eq!(&image, " ▄  \n  ▀ ");

    let image2 = Renderer::<Dense1x2>::new(colors, 2, 1).module_dimensions(2, 2).build();

    assert_eq!(&image2, "        \n  ██    \n    ██  \n        ");
}

#[test]
fn integration_render_utf8_1x2() {
    use crate::Renderer;
    use crate::unicode::Dense1x2;

    let colors = [Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image = Renderer::<Dense1x2>::new(&colors, 2, 0).module_dimensions(1, 1).build();
    assert_eq!(image, "▀▄");
}

#[test]
fn integration_render_utf8_1x2_inverted() {
    use crate::Renderer;
    use crate::unicode::Dense1x2;

    let colors = [Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image = Renderer::<Dense1x2>::new(&colors, 2, 0)
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .module_dimensions(1, 1)
        .build();
    assert_eq!(image, "▄▀");
}

#[test]
fn test_dense2x2_basic() {
    use crate::Renderer;
    let colors = &[Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image: String = Renderer::<Dense2x2>::new(colors, 2, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, "\u{259A}");
}

#[test]
fn test_dense2x2_with_quiet_zone() {
    use crate::Renderer;
    let colors = &[Color::Dark, Color::Light, Color::Light, Color::Dark];
    let image: String = Renderer::<Dense2x2>::new(colors, 2, 1).build();
    assert!(image.chars().count() >= 1);
}

#[test]
fn test_dense2x2_all_dark() {
    use crate::Renderer;
    let colors = vec![Color::Dark; 4];
    let image: String = Renderer::<Dense2x2>::new(&colors, 2, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, "\u{2588}");
}

#[test]
fn test_dense2x2_all_light() {
    use crate::Renderer;
    let colors = vec![Color::Light; 4];
    let image: String = Renderer::<Dense2x2>::new(&colors, 2, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, " ");
}

#[test]
fn integration_render_utf8_2x2() {
    use crate::Renderer;
    use crate::unicode::Dense2x2;

    let colors = vec![
        Color::Dark,
        Color::Light,
        Color::Light,
        Color::Dark,
        Color::Light,
        Color::Dark,
        Color::Dark,
        Color::Light,
        Color::Dark,
        Color::Dark,
        Color::Light,
        Color::Light,
        Color::Light,
        Color::Light,
        Color::Dark,
        Color::Dark,
    ];
    let image = Renderer::<Dense2x2>::new(&colors, 4, 0).module_dimensions(1, 1).build();
    assert!(!image.is_empty());
    let dense1x2 = Renderer::<Dense1x2>::new(&colors, 4, 0).module_dimensions(1, 1).build();
    assert!(image.len() < dense1x2.len());
}

#[test]
fn test_braille_all_dark() {
    use crate::Renderer;
    let colors = vec![Color::Dark; 16];
    let image: String = Renderer::<Braille>::new(&colors, 4, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, "\u{28FF}\u{28FF}");
}

#[test]
fn test_braille_all_light() {
    use crate::Renderer;
    let colors = vec![Color::Light; 16];
    let image: String = Renderer::<Braille>::new(&colors, 4, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, "\u{2800}\u{2800}");
}

#[test]
fn test_braille_top_left_dot() {
    use crate::Renderer;
    let mut colors = vec![Color::Light; 16];
    colors[0] = Color::Dark;
    let image: String = Renderer::<Braille>::new(&colors, 4, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, "\u{2801}\u{2800}");
}

#[test]
fn test_braille_density() {
    use crate::Renderer;
    use crate::unicode::{Braille, Dense1x2};

    let colors = (0..64).map(|i| if i % 3 == 0 { Color::Dark } else { Color::Light }).collect::<Vec<_>>();
    let braille = Renderer::<Braille>::new(&colors, 8, 0).module_dimensions(1, 1).build();
    let dense1x2 = Renderer::<Dense1x2>::new(&colors, 8, 0).module_dimensions(1, 1).build();
    assert!(braille.len() < dense1x2.len());
}

#[test]
fn test_dense3x2_all_dark() {
    use crate::Renderer;
    // 6×6 all dark = 2 row groups × 3 columns of full blocks.
    let colors = vec![Color::Dark; 36];
    let image: String = Renderer::<Dense3x2>::new(&colors, 6, 0).module_dimensions(1, 1).build();
    assert_eq!(image, "███\n███");
}

#[test]
fn test_dense3x2_all_light() {
    use crate::Renderer;
    let colors = vec![Color::Light; 36];
    let image: String = Renderer::<Dense3x2>::new(&colors, 6, 0).module_dimensions(1, 1).build();
    assert_eq!(&image, "   \n   ");
}

#[test]
fn test_dense3x2_maps_sextants_and_their_inverses() {
    // Unicode numbers the sextants left to right, then top to bottom.
    for (sextants, glyph, inverse) in [
        (0b000001, "\u{1FB00}", "\u{1FB3B}"),
        (0b000010, "\u{1FB01}", "\u{1FB3A}"),
        (0b000100, "\u{1FB03}", "\u{1FB38}"),
        (0b001000, "\u{1FB07}", "\u{1FB34}"),
        (0b010000, "\u{1FB0F}", "\u{1FB2C}"),
        (0b100000, "\u{1FB1E}", "\u{1FB1D}"),
        (0b010101, "\u{258C}", "\u{2590}"),
        (0b000000, " ", "\u{2588}"),
    ] {
        let mut normal = Canvas3x2::new(2, 3, Dense3x2::Dark, Dense3x2::Light);
        let mut inverted = Canvas3x2::new(2, 3, Dense3x2::Light, Dense3x2::Dark);
        for cell in 0..6 {
            if sextants & (1 << cell) != 0 {
                normal.draw_dark_pixel(cell % 2, cell / 2);
                inverted.draw_dark_pixel(cell % 2, cell / 2);
            }
        }
        assert_eq!(normal.into_image(), glyph);
        assert_eq!(inverted.into_image(), inverse);
    }
}

#[test]
fn test_dense3x2_density() {
    use crate::Renderer;
    use crate::unicode::{Dense1x2, Dense3x2};

    let colors = (0..36).map(|i| if i % 2 == 0 { Color::Dark } else { Color::Light }).collect::<Vec<_>>();
    let sextant = Renderer::<Dense3x2>::new(&colors, 6, 0).module_dimensions(1, 1).build();
    let dense1x2 = Renderer::<Dense1x2>::new(&colors, 6, 0).module_dimensions(1, 1).build();
    // Sextant should be smaller due to higher density (3 rows per char vs 2).
    assert!(sextant.len() < dense1x2.len());
}
