// Modified derivative of rxing 0.9.3; see engine/ORIGIN.md and source-provenance.json.
/*
 * Copyright 2009 ZXing authors
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// package com.google.zxing.common;

// import com.google.zxing.Binarizer;
// import com.google.zxing.LuminanceSource;
// import com.google.zxing.NotFoundException;

use super::{BitMatrix, Result, global_histogram_binarizer::global_matrix};
use crate::engine::LuminanceSource;

// This class uses 5x5 blocks to compute local luminance, where each block is 8x8 pixels.
// So this is the smallest dimension in each axis we can accept.
const BLOCK_SIZE_POWER: usize = 3;
const BLOCK_SIZE: usize = 1 << BLOCK_SIZE_POWER; // ...0100...00
const MINIMUM_DIMENSION: usize = BLOCK_SIZE * 5;
const MIN_DYNAMIC_RANGE: usize = 24;

/// Build one owned matrix per scan. Small frames use a global histogram.
pub fn binarize(source: &impl LuminanceSource) -> Result<BitMatrix> {
    let width = source.get_width();
    let height = source.get_height();

    if width >= MINIMUM_DIMENSION && height >= MINIMUM_DIMENSION {
        let luminances = source.get_matrix();
        let mut new_matrix = BitMatrix::new(width as u32, height as u32)?;
        // In binary frames a mixed block averages below 255, and uniform
        // blocks start at half their minimum. Every resulting threshold
        // therefore selects exactly the zero pixels.
        if new_matrix.try_fill_binary(&luminances) {
            return Ok(new_matrix);
        }
        let sub_width = width.div_ceil(BLOCK_SIZE);
        let sub_height = height.div_ceil(BLOCK_SIZE);
        let black_points =
            calculateBlackPoints(&luminances, sub_width as u32, sub_height as u32, width as u32, height as u32);

        calculateThresholdForBlock(
            &luminances,
            sub_width as u32,
            sub_height as u32,
            width as u32,
            height as u32,
            &black_points,
            &mut new_matrix,
        );
        Ok(new_matrix)
    } else {
        // If the image is too small, fall back to the global histogram approach.
        global_matrix(source)
    }
}

/**
 * For each block in the image, calculate the average black point using a 5x5 grid
 * of the blocks around it. Also handles the corner cases (fractional blocks are computed based
 * on the last pixels in the row/column which are also used in the previous block).
 */
fn calculateThresholdForBlock(
    luminances: &[u8],
    sub_width: u32,
    sub_height: u32,
    width: u32,
    height: u32,
    black_points: &[u8],
    matrix: &mut BitMatrix,
) {
    let maxYOffset = height - BLOCK_SIZE as u32;
    let maxXOffset = width - BLOCK_SIZE as u32;
    for y in 0..sub_height {
        // for (int y = 0; y < subHeight; y++) {
        let yoffset = u32::min(y << BLOCK_SIZE_POWER, maxYOffset);

        let top = u32::clamp(y, 2, sub_height - 3); // Self::cap(y, sub_height - 3);
        for x in 0..sub_width {
            //   for (int x = 0; x < subWidth; x++) {
            let xoffset = u32::min(x << BLOCK_SIZE_POWER, maxXOffset);

            let left = u32::clamp(x, 2, sub_width - 3); //Self::cap(x, sub_width - 3);
            let mut sum = 0u32;
            for row in top - 2..=top + 2 {
                let start = (row * sub_width + left - 2) as usize;
                sum += black_points[start..start + 5].iter().copied().map(u32::from).sum::<u32>();
            }
            let average = sum / 25;
            thresholdBlock(luminances, xoffset, yoffset, average, width, matrix);
        }
    }
}

/**
 * Applies a single threshold to a block of pixels.
 */
fn thresholdBlock(luminances: &[u8], xoffset: u32, yoffset: u32, threshold: u32, stride: u32, matrix: &mut BitMatrix) {
    let mut offset = yoffset * stride + xoffset;
    for y in 0..BLOCK_SIZE {
        // for (int y = 0, offset = yoffset * stride + xoffset; y < HybridBinarizer::BLOCK_SIZE; y++, offset += stride) {
        for x in 0..BLOCK_SIZE {
            //   for (int x = 0; x < HybridBinarizer::BLOCK_SIZE; x++) {
            // Comparison needs to be <= so that black == 0 pixels are black even if the threshold is 0.
            if luminances[offset as usize + x] as u32 <= threshold {
                matrix.set(xoffset + x as u32, yoffset + y as u32);
            }
        }
        offset += stride;
    }
}

/**
 * Calculates a single black point for each block of pixels and saves it away.
 * See the following thread for a discussion of this algorithm:
 *  http://groups.google.com/group/zxing/browse_thread/thread/d06efa2c35a7ddc0
 */
fn calculateBlackPoints(luminances: &[u8], subWidth: u32, subHeight: u32, width: u32, height: u32) -> Vec<u8> {
    let maxYOffset = height as usize - BLOCK_SIZE;
    let maxXOffset = width as usize - BLOCK_SIZE;
    let mut blackPoints = vec![0; (subHeight * subWidth) as usize];
    let (mut darkest, mut lightest) = (u8::MAX, u8::MIN);
    for y in 0..subHeight {
        // for (int y = 0; y < subHeight; y++) {
        let yoffset = u32::min(y << BLOCK_SIZE_POWER, maxYOffset as u32);

        for x in 0..subWidth {
            //   for (int x = 0; x < subWidth; x++) {
            let xoffset = u32::min(x << BLOCK_SIZE_POWER, maxXOffset as u32);

            let mut sum: u32 = 0;
            let mut min = u8::MAX;
            let mut max = u8::MIN;

            let mut offset = yoffset * width + xoffset;
            let mut yy = 0;
            while yy < BLOCK_SIZE {
                for &pixel in &luminances[offset as usize..offset as usize + BLOCK_SIZE] {
                    sum += pixel as u32;
                    // still looking for good contrast
                    min = min.min(pixel);
                    max = max.max(pixel);
                }
                // short-circuit min/max tests once dynamic range is met
                if (max - min) as usize > MIN_DYNAMIC_RANGE {
                    // finish the rest of the rows quickly
                    offset += width;
                    yy += 1;
                    while yy < BLOCK_SIZE {
                        sum += luminances[offset as usize..offset as usize + BLOCK_SIZE]
                            .iter()
                            .map(|&b| b as u32)
                            .sum::<u32>();
                        yy += 1;
                        offset += width;
                    }
                    break;
                }
                yy += 1;
                offset += width;
            }

            // Short-circuiting above only occurs once this block alone
            // rules out the low-contrast case for the entire frame.
            darkest = darkest.min(min);
            lightest = lightest.max(max);
            // The default estimate is the average of the values in the block.
            // The mean of 64 bytes fits in a byte. Widen before summing neighbors.
            let mut average = (sum >> (BLOCK_SIZE_POWER * 2)) as u8;
            if (max - min) as usize <= MIN_DYNAMIC_RANGE {
                // If variation within the block is low, assume this is a block with only light or only
                // dark pixels. In that case we do not want to use the average, as it would divide this
                // low contrast area into black and white pixels, essentially creating data out of noise.
                //
                // The default assumption is that the block is light/background. Since no estimate for
                // the level of dark pixels exists locally, use half the min for the block.
                average = min / 2;

                if y > 0 && x > 0 {
                    // Correct the "white background" assumption for blocks that have neighbors by comparing
                    // the pixels in this block to the previously calculated black points. This is based on
                    // the fact that dark barcode symbology is always surrounded by some amount of light
                    // background for which reasonable black point estimates were made. The bp estimated at
                    // the boundaries is used for the interior.

                    // The (min < bp) is arbitrary but works better than other heuristics that were tried.
                    let above = ((y - 1) * subWidth + x) as usize;
                    let left = (y * subWidth + x - 1) as usize;
                    let neighbor = (u16::from(blackPoints[above])
                        + 2 * u16::from(blackPoints[left])
                        + u16::from(blackPoints[above - 1]))
                        / 4;
                    if u16::from(min) < neighbor {
                        average = neighbor as u8;
                    }
                }
            }
            blackPoints[(y * subWidth + x) as usize] = average;
        }
    }
    // If every block looks like background, preserve a narrow but meaningful
    // signal with a single threshold. Do not amplify near-uniform noise.
    if (8..=MIN_DYNAMIC_RANGE).contains(&usize::from(lightest - darkest)) {
        blackPoints.fill(darkest.midpoint(lightest));
    }
    blackPoints
}

#[cfg(test)]
mod matrix_tests {
    use super::{BLOCK_SIZE, BitMatrix, binarize, calculateBlackPoints, calculateThresholdForBlock, global_matrix};
    use crate::engine::{Exceptions, Luma8Source};

    #[test]
    fn binary_and_late_gray_pixels_match_adaptive_thresholding() {
        for (width, height) in [(40u32, 40u32), (63, 49), (64, 64), (65, 71), (410, 410)] {
            let cols = width.div_ceil(BLOCK_SIZE as u32);
            let rows = height.div_ceil(BLOCK_SIZE as u32);
            let check = |pixels: &[u8]| {
                let source = Luma8Source::new_with_slice(pixels, width, height).unwrap();
                let points = calculateBlackPoints(pixels, cols, rows, width, height);
                let mut reference = BitMatrix::new(width, height).unwrap();
                calculateThresholdForBlock(pixels, cols, rows, width, height, &points, &mut reference);
                assert_eq!(binarize(&source).unwrap(), reference, "{width}x{height}");
            };
            let mut pixels = vec![0; (width * height) as usize];
            check(&pixels);
            pixels.fill(255);
            check(&pixels);
            for (i, pixel) in pixels.iter_mut().enumerate() {
                let (x, y) = (i as u32 % width, i as u32 / width);
                *pixel = if (x * 37 + y / 5 * 19) % 11 < 5 { 0 } else { 255 };
            }
            check(&pixels);
            for gray in [1, 127, 254] {
                *pixels.last_mut().unwrap() = gray;
                check(&pixels);
            }
        }
    }

    #[test]
    fn either_dimension_below_forty_uses_the_same_global_matrix() {
        for (width, height) in [(39, 40), (40, 39), (3, 7)] {
            let pixels: Vec<u8> =
                (0..height).flat_map(|_| (0..width).map(|x| if x < width / 2 { 0 } else { 255 })).collect();
            let source = Luma8Source::new_with_slice(&pixels, width, height).unwrap();
            let expected = global_matrix(&source).unwrap();
            let actual = binarize(&source).unwrap();
            assert_eq!(actual, expected);
            for y in 0..height {
                for x in 0..width {
                    assert_eq!(actual.get(x, y), x < width / 2);
                }
            }
        }
    }

    #[test]
    fn small_uniform_zero_frames_preserve_the_global_error() {
        for (width, height) in [(1, 1), (1, 40), (40, 1), (39, 40), (40, 39)] {
            let pixels = vec![0; width as usize * height as usize];
            let source = Luma8Source::new_with_slice(&pixels, width, height).unwrap();
            let expected = global_matrix(&source).unwrap_err();
            let actual = binarize(&source).unwrap_err();
            assert!(matches!(actual, Exceptions::NotFoundException(_)));
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn small_uniform_midgray_frames_preserve_the_global_white_matrix() {
        // Width one leaves the sampled histogram empty. These widths have a
        // nonempty sample and preserve the baseline's all-white result.
        for (width, height) in [(40, 1), (39, 40), (40, 39), (3, 7)] {
            let pixels = vec![127; width as usize * height as usize];
            let source = Luma8Source::new_with_slice(&pixels, width, height).unwrap();
            let expected = global_matrix(&source).unwrap();
            let actual = binarize(&source).unwrap();
            assert_eq!(actual, expected);
            for y in 0..height {
                for x in 0..width {
                    assert!(!actual.get(x, y));
                }
            }
        }
    }
}
