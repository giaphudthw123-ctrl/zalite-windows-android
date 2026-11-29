//! Allocation-free GIF grammar and animation-work preflight before a platform decoder.
use crate::{gif_dimensions, GifDimensions, MAX_GIF_BYTES};

/// Maximum image descriptors accepted in a personal GIF.
pub const MAX_GIF_FRAMES: u32 = 300;
/// Conservative full-canvas pixels across all frames, before preview downscaling.
pub const MAX_GIF_RENDER_PIXELS: u64 = 64_000_000;
const MAX_BLOCKS: usize = 4096;
const MAX_SUB_BLOCKS: usize = 65_536;

/// Structural metadata; not proof that the LZW image stream decodes correctly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GifAnimationInfo {
    /// Validated logical canvas size.
    pub dimensions: GifDimensions,
    /// Number of table-based image descriptors.
    pub frames: u32,
    /// Full-canvas pixel work charged once per frame, including partial rectangles.
    pub render_pixels: u64,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
    sub_blocks: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(length)?;
        let value = self.bytes.get(self.offset..end)?;
        self.offset = end;
        Some(value)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn color_table(&mut self, packed: u8) -> Option<bool> {
        if packed & 0x80 == 0 {
            return Some(false);
        }
        self.take(3 * (1usize << ((packed & 7) + 1)))?;
        Some(true)
    }
    fn data(&mut self) -> Option<usize> {
        let mut total = 0;
        loop {
            self.sub_blocks += 1;
            if self.sub_blocks > MAX_SUB_BLOCKS {
                return None;
            }
            let size = self.byte()? as usize;
            if size == 0 {
                return Some(total);
            }
            self.take(size)?;
            total += size;
        }
    }
}

/// Validate a bounded GIF stream before any decoder or upload preparation.
///
/// Accepts image blocks, graphic controls, comments and application extensions. Rejects
/// plain-text rendering and unknown extensions, truncated/trailing data, invalid rectangles,
/// missing palettes, excessive frame/canvas work and excessive block counts. A platform
/// decoder must still validate compressed LZW data. This scan never allocates or expands it.
pub fn gif_animation_info(bytes: &[u8]) -> Option<GifAnimationInfo> {
    if bytes.len() as u64 > MAX_GIF_BYTES {
        return None;
    }
    let dimensions = gif_dimensions(bytes)?;
    let canvas = u64::from(dimensions.width) * u64::from(dimensions.height);
    let mut cursor = Cursor {
        bytes,
        offset: 10,
        sub_blocks: 0,
    };
    let screen = cursor.take(3)?;
    let global_palette = cursor.color_table(screen[0])?;
    let mut info = GifAnimationInfo {
        dimensions,
        frames: 0,
        render_pixels: 0,
    };
    let mut pending_control = false;
    for _ in 0..MAX_BLOCKS {
        match cursor.byte()? {
            0x3b => {
                return (cursor.offset == bytes.len() && info.frames > 0 && !pending_control)
                    .then_some(info)
            }
            0x2c => {
                let image = cursor.take(9)?;
                let field =
                    |offset| u32::from(u16::from_le_bytes([image[offset], image[offset + 1]]));
                let (left, top, width, height) = (field(0), field(2), field(4), field(6));
                if width == 0
                    || height == 0
                    || left + width > dimensions.width
                    || top + height > dimensions.height
                    || image[8] & 0x18 != 0
                {
                    return None;
                }
                let local_palette = cursor.color_table(image[8])?;
                if !(global_palette || local_palette) || !(2..=8).contains(&cursor.byte()?) {
                    return None;
                }
                info.frames += 1;
                info.render_pixels += canvas;
                if info.frames > MAX_GIF_FRAMES || info.render_pixels > MAX_GIF_RENDER_PIXELS {
                    return None;
                }
                if cursor.data()? == 0 {
                    return None;
                }
                pending_control = false;
            }
            0x21 => match cursor.byte()? {
                0xf9 => {
                    if pending_control || cursor.byte()? != 4 {
                        return None;
                    }
                    let control = cursor.take(4)?;
                    if control[0] & 0xe0 != 0 || (control[0] >> 2) & 7 > 3 || cursor.byte()? != 0 {
                        return None;
                    }
                    pending_control = true;
                }
                0xfe => {
                    cursor.data()?;
                }
                0xff => {
                    if cursor.byte()? != 11 {
                        return None;
                    }
                    cursor.take(11)?;
                    cursor.data()?;
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    None
}
