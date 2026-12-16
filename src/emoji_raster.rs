//! Colour emoji rasterisation from the operating system's emoji font.
//!
//! egui draws text through a single-channel (coverage-only) glyph atlas, so it can never show
//! colour glyphs: every emoji comes out as a tinted monochrome outline. This module extracts the
//! embedded colour bitmap (`sbix` on macOS, `CBDT` on Linux) for an emoji cluster so the GUI can
//! draw it as a texture instead.
//!
//! Must only run off the UI thread (it touches a ~180 MB memory-mapped font file and decodes
//! PNG); the GUI reaches it through `WorkerCmd::RasterizeEmoji`.

use std::sync::OnceLock;

use memmap2::Mmap;
use rustybuzz::ttf_parser::{GlyphId, RasterImageFormat};

/// Candidate colour emoji fonts, in priority order. Missing files are skipped.
const EMOJI_FONT_PATHS: [&str; 5] = [
    "C:\\Windows\\Fonts\\seguiemj.ttf",
    "/System/Library/Fonts/Apple Color Emoji.ttc",
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
];

/// Largest bitmap edge we keep; bigger strikes are downscaled to bound texture memory.
const MAX_EDGE: u32 = 160;

/// A decoded, square, straight-alpha RGBA bitmap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiBitmap {
    pub size: u32,
    pub rgba: Vec<u8>,
}

fn emoji_font() -> Option<&'static Mmap> {
    static FONT: OnceLock<Option<Mmap>> = OnceLock::new();
    FONT.get_or_init(|| {
        EMOJI_FONT_PATHS.iter().find_map(|path| {
            let file = std::fs::File::open(path).ok()?;
            // SAFETY: the file is a read-only system font that is not modified while the app
            // runs; the map is never written and lives for the whole process ('static OnceLock).
            unsafe { Mmap::map(&file) }.ok()
        })
    })
    .as_ref()
}

/// Rasterise one emoji cluster (a single emoji, ZWJ sequence, flag or skin-tone variant).
///
/// `pixels_per_em` picks the closest embedded strike at or above that size. Returns `None` when
/// no colour emoji font is installed or the font has no bitmap or COLR/CPAL vector glyph for it.
pub fn rasterize(cluster: &str, pixels_per_em: u16) -> Option<EmojiBitmap> {
    let data = emoji_font()?;
    rasterize_from_font(data, cluster, pixels_per_em)
}

fn rasterize_from_font(font: &[u8], cluster: &str, pixels_per_em: u16) -> Option<EmojiBitmap> {
    if cluster.is_empty() {
        return None;
    }
    let face = rustybuzz::Face::from_slice(font, 0)?;

    // Shaping applies the font's ligature rules (morx/GSUB) so multi-codepoint sequences such
    // as 👨‍👩‍👧, 🇻🇳 or 👍🏽 collapse into their single combined glyph.
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(cluster);
    let shaped = rustybuzz::shape(&face, &[], buffer);
    let gid = shaped
        .glyph_infos()
        .iter()
        .map(|g| g.glyph_id)
        .find(|&id| id != 0)?;
    let gid = GlyphId(u16::try_from(gid).ok()?);

    if let Some(raster) = face.glyph_raster_image(gid, pixels_per_em) {
        if raster.format == RasterImageFormat::PNG {
            let img = image::load_from_memory(raster.data).ok()?.into_rgba8();
            return Some(square_and_bound(img));
        }
    }

    rasterize_colr_glyph(&face, gid, pixels_per_em)
}

/// Flatten glyph contours into line segments for scanline filling.
struct PolyBuilder {
    contours: Vec<Vec<(f32, f32)>>,
    current: Vec<(f32, f32)>,
    last: (f32, f32),
}

impl PolyBuilder {
    fn new() -> Self {
        Self {
            contours: Vec::new(),
            current: Vec::new(),
            last: (0.0, 0.0),
        }
    }
}

impl rustybuzz::ttf_parser::OutlineBuilder for PolyBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        if !self.current.is_empty() {
            self.contours.push(std::mem::take(&mut self.current));
        }
        self.current.push((x, y));
        self.last = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.current.push((x, y));
        self.last = (x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x0, y0) = self.last;
        const STEPS: usize = 8;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let mt = 1.0 - t;
            let px = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x;
            let py = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y;
            self.current.push((px, py));
        }
        self.last = (x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x0, y0) = self.last;
        const STEPS: usize = 10;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let mt = 1.0 - t;
            let px =
                mt * mt * mt * x0 + 3.0 * mt * mt * t * x1 + 3.0 * mt * t * t * x2 + t * t * t * x;
            let py =
                mt * mt * mt * y0 + 3.0 * mt * mt * t * y1 + 3.0 * mt * t * t * y2 + t * t * t * y;
            self.current.push((px, py));
        }
        self.last = (x, y);
    }

    fn close(&mut self) {
        if !self.current.is_empty() {
            self.contours.push(std::mem::take(&mut self.current));
        }
    }
}

/// Rasterise a COLR/CPAL vector emoji (used by Windows Segoe UI Emoji `seguiemj.ttf`).
fn rasterize_colr_glyph(
    face: &rustybuzz::ttf_parser::Face<'_>,
    gid: GlyphId,
    pixels_per_em: u16,
) -> Option<EmojiBitmap> {
    use rustybuzz::ttf_parser::{colr, RgbaColor};

    struct LayerCollector<'a> {
        face: &'a rustybuzz::ttf_parser::Face<'a>,
        clip_glyph: Option<GlyphId>,
        layers: Vec<(GlyphId, [u8; 4])>,
    }

    impl<'a> colr::Painter<'a> for LayerCollector<'a> {
        fn outline_glyph(&mut self, glyph_id: GlyphId) {
            self.clip_glyph = Some(glyph_id);
        }
        fn paint(&mut self, paint: colr::Paint<'a>) {
            let Some(layer_gid) = self.clip_glyph else {
                return;
            };
            let rgba = match paint {
                colr::Paint::Solid(c) => [c.red, c.green, c.blue, c.alpha],
                colr::Paint::LinearGradient(g) => g
                    .stops(0, self.face.variation_coordinates())
                    .next()
                    .map(|s| [s.color.red, s.color.green, s.color.blue, s.color.alpha])
                    .unwrap_or([255, 255, 255, 255]),
                colr::Paint::RadialGradient(g) => g
                    .stops(0, self.face.variation_coordinates())
                    .next()
                    .map(|s| [s.color.red, s.color.green, s.color.blue, s.color.alpha])
                    .unwrap_or([255, 255, 255, 255]),
                colr::Paint::SweepGradient(g) => g
                    .stops(0, self.face.variation_coordinates())
                    .next()
                    .map(|s| [s.color.red, s.color.green, s.color.blue, s.color.alpha])
                    .unwrap_or([255, 255, 255, 255]),
            };
            self.layers.push((layer_gid, rgba));
        }
        fn push_clip(&mut self) {}
        fn push_clip_box(&mut self, _clipbox: colr::ClipBox) {}
        fn pop_clip(&mut self) {
            self.clip_glyph = None;
        }
        fn push_layer(&mut self, _mode: colr::CompositeMode) {}
        fn pop_layer(&mut self) {}
        fn push_transform(&mut self, _transform: rustybuzz::ttf_parser::Transform) {}
        fn pop_transform(&mut self) {}
    }

    let mut collector = LayerCollector {
        face,
        clip_glyph: None,
        layers: Vec::new(),
    };
    let fg = RgbaColor::new(240, 240, 240, 255);
    face.paint_color_glyph(gid, 0, fg, &mut collector)?;
    if collector.layers.is_empty() {
        return None;
    }

    // Collect outlines and overall bounding box in font units.
    let mut built = Vec::with_capacity(collector.layers.len());
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (layer_gid, color) in collector.layers {
        let mut pb = PolyBuilder::new();
        if face.outline_glyph(layer_gid, &mut pb).is_some() {
            if !pb.current.is_empty() {
                pb.contours.push(std::mem::take(&mut pb.current));
            }
            for contour in &pb.contours {
                for &(x, y) in contour {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
            built.push((pb.contours, color));
        }
    }
    if built.is_empty() || !min_x.is_finite() || max_x <= min_x || max_y <= min_y {
        return None;
    }

    let edge = u32::from(pixels_per_em).clamp(32, MAX_EDGE) as usize;
    let pad = (edge as f32 * 0.06).max(2.0);
    let draw_span = (edge as f32 - 2.0 * pad).max(1.0);
    let span_x = max_x - min_x;
    let span_y = max_y - min_y;
    let scale = draw_span / span_x.max(span_y);
    let off_x = pad + (draw_span - span_x * scale) * 0.5 - min_x * scale;
    let off_y = pad + (draw_span - span_y * scale) * 0.5;

    let mut rgba = vec![0u8; edge * edge * 4];
    let mut crossings = Vec::new();
    for (contours, [sr, sg, sb, sa]) in &built {
        if *sa == 0 {
            continue;
        }
        // 2x2 supersampling per pixel for clean anti-aliased edges.
        for py in 0..edge {
            let mut row_cov = vec![0u8; edge];
            for sy in 0..2 {
                let fy = py as f32 + (sy as f32 + 0.5) * 0.5;
                // Font Y increases upward; image Y increases downward.
                let font_y = max_y - (fy - off_y) / scale;
                crossings.clear();
                for contour in contours {
                    let n = contour.len();
                    if n < 2 {
                        continue;
                    }
                    for i in 0..n {
                        let (x0, y0) = contour[i];
                        let (x1, y1) = contour[(i + 1) % n];
                        let (up, lo, dir) = if y0 <= y1 {
                            ((x1, y1), (x0, y0), 1i32)
                        } else {
                            ((x0, y0), (x1, y1), -1i32)
                        };
                        if font_y >= lo.1 && font_y < up.1 {
                            let t = (font_y - lo.1) / (up.1 - lo.1);
                            let fx = (lo.0 + t * (up.0 - lo.0)) * scale + off_x;
                            crossings.push((fx, dir));
                        }
                    }
                }
                crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut winding = 0i32;
                let mut ci = 0usize;
                for (px, cov) in row_cov.iter_mut().enumerate() {
                    for sx in 0..2 {
                        let sample_x = px as f32 + (sx as f32 + 0.5) * 0.5;
                        while ci < crossings.len() && crossings[ci].0 <= sample_x {
                            winding += crossings[ci].1;
                            ci += 1;
                        }
                        if winding != 0 {
                            *cov = cov.saturating_add(1);
                        }
                    }
                }
            }
            for (px, &cov) in row_cov.iter().enumerate() {
                if cov == 0 {
                    continue;
                }
                let src_a = (*sa as f32 / 255.0) * (cov as f32 / 4.0);
                let idx = (py * edge + px) * 4;
                let dst_a = rgba[idx + 3] as f32 / 255.0;
                let out_a = src_a + dst_a * (1.0 - src_a);
                if out_a > 0.0 {
                    let blend = |s: u8, d: u8| -> u8 {
                        let val = (s as f32 * src_a + d as f32 * dst_a * (1.0 - src_a)) / out_a;
                        val.round().clamp(0.0, 255.0) as u8
                    };
                    rgba[idx] = blend(*sr, rgba[idx]);
                    rgba[idx + 1] = blend(*sg, rgba[idx + 1]);
                    rgba[idx + 2] = blend(*sb, rgba[idx + 2]);
                    rgba[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    Some(EmojiBitmap {
        size: edge as u32,
        rgba,
    })
}

/// Centre the bitmap on a transparent square canvas and cap its edge at `MAX_EDGE`.
fn square_and_bound(img: image::RgbaImage) -> EmojiBitmap {
    let (w, h) = img.dimensions();
    let edge = w.max(h).max(1);
    let mut canvas = image::RgbaImage::new(edge, edge);
    image::imageops::overlay(
        &mut canvas,
        &img,
        i64::from((edge - w) / 2),
        i64::from((edge - h) / 2),
    );
    let canvas = if edge > MAX_EDGE {
        image::imageops::resize(
            &canvas,
            MAX_EDGE,
            MAX_EDGE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        canvas
    };
    EmojiBitmap {
        size: canvas.width(),
        rgba: canvas.into_raw(),
    }
}

/// Stable texture-cache key for an emoji cluster (codepoints in hex).
pub fn texture_key(cluster: &str) -> String {
    let hex: Vec<String> = cluster.chars().map(|c| format!("{:x}", c as u32)).collect();
    format!("emoji_{}", hex.join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_key_is_codepoint_based() {
        assert_eq!(texture_key("🐧"), "emoji_1f427");
        assert_eq!(texture_key("❤️"), "emoji_2764-fe0f");
    }

    #[test]
    fn square_and_bound_pads_and_caps() {
        let bmp = square_and_bound(image::RgbaImage::new(20, 10));
        assert_eq!(bmp.size, 20);
        assert_eq!(bmp.rgba.len(), 20 * 20 * 4);
        let big = square_and_bound(image::RgbaImage::new(400, 400));
        assert_eq!(big.size, MAX_EDGE);
    }

    #[test]
    fn garbage_font_data_yields_none() {
        assert!(rasterize_from_font(b"not a font", "🐧", 96).is_none());
        assert!(rasterize_from_font(b"", "", 96).is_none());
    }

    /// Exercises the real system font; skipped where it is not installed.
    #[test]
    fn rasterizes_single_and_sequence_emoji_when_font_present() {
        if emoji_font().is_none() {
            return;
        }
        for cluster in ["🐧", "💌", "❤️", "👍🏽", "👨‍👩‍👧"] {
            let bmp = rasterize(cluster, 96).unwrap_or_else(|| panic!("no bitmap for {cluster}"));
            assert!(bmp.size >= 32, "{cluster} too small: {}", bmp.size);
            assert!(bmp.rgba.iter().skip(3).step_by(4).any(|&a| a > 0));
        }
        // Shaping must pick the combined glyph, not the first component.
        assert_ne!(rasterize("👨‍👩‍👧", 96), rasterize("👨", 96));
        assert_ne!(rasterize("👍🏽", 96), rasterize("👍", 96));

        // Windows Segoe UI Emoji intentionally omits country flag glyphs.
        #[cfg(not(target_os = "windows"))]
        {
            let bmp = rasterize("🇻🇳", 96).unwrap_or_else(|| panic!("no bitmap for 🇻🇳"));
            assert!(bmp.size >= 32, "🇻🇳 too small: {}", bmp.size);
            assert!(bmp.rgba.iter().skip(3).step_by(4).any(|&a| a > 0));
            assert_ne!(rasterize("🇻🇳", 96), rasterize("🇻", 96));
        }
    }
}
