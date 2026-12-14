//! The drawing surface. Logical coordinates in, pixels out.
//!
//! tiny-skia works in premultiplied RGBA8888, which is exactly what both a
//! Wayland `wl_shm` buffer and an X11 `ZPixmap` upload expect (X11 needs the
//! usual BGRX shuffle on top), so a frame is drawn once and handed to either
//! backend unchanged.

use fontdue::Font;
use std::collections::HashMap;
use tiny_skia::{
    FillRule, LinearGradient, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Point,
    Rect as SkRect, SpreadMode, Stroke, Transform,
};
use vetro_core::theme::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn center(&self) -> (f32, f32) {
        (self.center_x(), self.center_y())
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn inset(&self, by: f32) -> Rect {
        Rect {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - by * 2.0).max(0.0),
            h: (self.h - by * 2.0).max(0.0),
        }
    }

    pub fn inset_xy(&self, x: f32, y: f32) -> Rect {
        Rect {
            x: self.x + x,
            y: self.y + y,
            w: (self.w - x * 2.0).max(0.0),
            h: (self.h - y * 2.0).max(0.0),
        }
    }

    pub fn with_height(&self, h: f32) -> Rect {
        Rect { h, ..*self }
    }

    pub fn with_width(&self, w: f32) -> Rect {
        Rect { w, ..*self }
    }

    pub fn at(&self, x: f32, y: f32) -> Rect {
        Rect { x, y, ..*self }
    }

    pub fn shifted(&self, dx: f32, dy: f32) -> Rect {
        Rect {
            x: self.x + dx,
            y: self.y + dy,
            ..*self
        }
    }

    /// Remaining space to the right of `width`, with `gap` in between.
    pub fn split_left(&self, width: f32, gap: f32) -> (Rect, Rect) {
        let left = Rect {
            w: width.min(self.w),
            ..*self
        };
        let right = Rect {
            x: left.right() + gap,
            w: (self.w - left.w - gap).max(0.0),
            ..*self
        };
        (left, right)
    }

    pub fn split_right(&self, width: f32, gap: f32) -> (Rect, Rect) {
        let right_w = width.min(self.w);
        let left = Rect {
            w: (self.w - right_w - gap).max(0.0),
            ..*self
        };
        let right = Rect {
            x: self.right() - right_w,
            w: right_w,
            ..*self
        };
        (left, right)
    }

    /// A centred square of side `size`.
    pub fn square_centered(&self, size: f32) -> Option<Rect> {
        if self.w < size || self.h < size {
            return None;
        }
        Some(Rect {
            x: self.center_x() - size / 2.0,
            y: self.center_y() - size / 2.0,
            w: size,
            h: size,
        })
    }
}

struct Glyph {
    width: usize,
    height: usize,
    xmin: i32,
    ymin: i32,
    advance: f32,
    bitmap: Vec<u8>,
}

pub struct Canvas {
    pixmap: Pixmap,
    scale: f32,
    font: Font,
    family: String,
    glyphs: HashMap<(char, u32), Glyph>,
}

impl Canvas {
    /// Create a surface of `width` × `height` logical pixels at `scale`.
    pub fn new(width: f32, height: f32, scale: f32) -> Canvas {
        match Canvas::try_new(width, height, scale, "") {
            Ok(canvas) => canvas,
            Err(err) => panic!("vetro: {err}"),
        }
    }

    pub fn try_new(
        width: f32,
        height: f32,
        scale: f32,
        preferred_font: &str,
    ) -> Result<Canvas, String> {
        let pick = vetro_core::fonts::discover(preferred_font).ok_or_else(|| {
            "no font found; install Inter, Noto Sans or DejaVu Sans (e.g. \
             `sudo apt install fonts-inter fonts-dejavu-core`)"
                .to_string()
        })?;
        let bytes = std::fs::read(&pick.path)
            .map_err(|e| format!("cannot read {}: {e}", pick.path.display()))?;
        let font = Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map_err(|e| format!("{}: {e}", pick.path.display()))?;
        Canvas::with_font(font, pick.family, width, height, scale)
    }

    pub fn with_font(
        font: Font,
        family: String,
        width: f32,
        height: f32,
        scale: f32,
    ) -> Result<Canvas, String> {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let w = (width * scale).round().max(1.0) as u32;
        let h = (height * scale).round().max(1.0) as u32;
        let pixmap = Pixmap::new(w, h).ok_or_else(|| format!("cannot allocate {w}x{h} surface"))?;
        Ok(Canvas {
            pixmap,
            scale,
            font,
            family,
            glyphs: HashMap::new(),
        })
    }

    /// Rebuild for a new size (and possibly a new scale).
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) -> Result<(), String> {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        let w = (width * scale).round().max(1.0) as u32;
        let h = (height * scale).round().max(1.0) as u32;
        if w == self.pixmap.width() && h == self.pixmap.height() && scale == self.scale {
            return Ok(());
        }
        self.pixmap = Pixmap::new(w, h).ok_or_else(|| format!("cannot allocate {w}x{h} surface"))?;
        if scale != self.scale {
            // Glyph bitmaps are rasterised at the old scale; a pure size
            // change keeps them valid.
            self.glyphs.clear();
        }
        self.scale = scale;
        Ok(())
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn width(&self) -> f32 {
        self.pixmap.width() as f32 / self.scale
    }

    pub fn height(&self) -> f32 {
        self.pixmap.height() as f32 / self.scale
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width(), self.height())
    }

    pub fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// Raw premultiplied RGBA8888 pixels.
    pub fn data(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn font_family(&self) -> &str {
        &self.family
    }

    fn px(&self, value: f32) -> f32 {
        value * self.scale
    }

    fn sk_rect(&self, rect: Rect) -> Option<SkRect> {
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return None;
        }
        SkRect::from_xywh(
            self.px(rect.x),
            self.px(rect.y),
            self.px(rect.w),
            self.px(rect.h),
        )
    }

    pub fn clear(&mut self, color: Rgba) {
        if color.a == 0 {
            self.pixmap.data_mut().fill(0);
            return;
        }
        self.fill_rect(self.bounds(), color);
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Rgba) {
        let Some(sk) = self.sk_rect(rect) else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = false;
        self.pixmap
            .fill_rect(sk, &paint, Transform::identity(), None);
    }

    pub fn fill_round(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if color.a == 0 {
            return;
        }
        let radius = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
        if radius <= 0.25 {
            self.fill_rect(rect, color);
            return;
        }
        let Some(sk) = self.sk_rect(rect) else { return };
        let path = rounded_path(sk, self.px(radius));
        self.fill_path_px(&path, color);
    }

    pub fn stroke_round(&mut self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let inner = rect.inset(self.px(width) / self.scale / 2.0);
        let Some(sk) = self.sk_rect(inner) else { return };
        let path = rounded_path(sk, self.px(radius.max(0.0)));
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: self.px(width),
            miter_limit: 4.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash: None,
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// Fill a path given in logical coordinates.
    pub fn fill_path(&mut self, path: &Path, color: Rgba) {
        if color.a == 0 {
            return;
        }
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        self.pixmap.fill_path(
            path,
            &paint,
            FillRule::Winding,
            Transform::from_scale(self.scale, self.scale),
            None,
        );
    }

    /// Composite the frame over an opaque background, dropping the alpha
    /// channel. Used on platforms without per-surface transparency (X11).
    pub fn flatten(&mut self, background: Rgba) {
        for pixel in self.pixmap.data_mut().chunks_exact_mut(4) {
            let flattened = flatten_pixel([pixel[0], pixel[1], pixel[2], pixel[3]], background);
            pixel.copy_from_slice(&flattened);
        }
    }

    /// Like [`Canvas::fill_round`], but the bottom corners stay square so the
    /// flyout looks welded to the panel below it, the way Windows does it.
    pub fn fill_round_top(&mut self, rect: Rect, radius: f32, color: Rgba) {
        self.fill_round(rect, radius, color);
        if radius > 0.0 && color.a > 0 {
            // Overdraw the bottom strip with the same colour: its corners are
            // the square ones.
            let strip = Rect::new(rect.x, rect.bottom() - radius, rect.w, radius);
            self.fill_rect(strip, color);
        }
    }

    /// The mica gradient version of [`Canvas::fill_round_top`].
    pub fn gradient_round_top(&mut self, rect: Rect, radius: f32, top: Rgba, bottom: Rgba) {
        self.gradient_round(rect, radius, top, bottom);
        if radius > 0.0 {
            let strip = Rect::new(rect.x, rect.bottom() - radius, rect.w, radius);
            self.fill_rect(strip, bottom);
        }
    }

    /// A hairline border that follows the rounded top and the square bottom.
    pub fn stroke_round_top(&mut self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        self.stroke_round(rect, radius, width, color);
        if radius > 0.0 && color.a > 0 {
            // The rounded stroke draws the bottom corners too; paint them over
            // with the square sides of an attached flyout.
            self.line(rect.x, rect.bottom() - radius, rect.x, rect.bottom(), width, color);
            self.line(
                rect.right(),
                rect.bottom() - radius,
                rect.right(),
                rect.bottom(),
                width,
                color,
            );
            self.line(rect.x, rect.bottom(), rect.right(), rect.bottom(), width, color);
        }
    }

    pub fn load_png(path: &std::path::Path) -> Option<Pixmap> {
        /// Icons are small; anything bigger is not an icon worth decoding.
        const MAX_PNG_BYTES: u64 = 32 * 1024 * 1024;
        const MAX_PNG_SIDE: u32 = 4096;
        const MAX_PNG_PIXELS: u64 = 64 * 1024 * 1024;
        if std::fs::metadata(path).ok()?.len() > MAX_PNG_BYTES {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        if bytes.len() as u64 > MAX_PNG_BYTES {
            return None;
        }
        // Read the dimensions from the IHDR chunk (width/height are the
        // big-endian u32s at bytes 16..24) and reject absurd sizes before
        // handing anything to the decoder.
        if bytes.len() < 24
            || bytes[0..8] != [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
            || &bytes[12..16] != b"IHDR"
        {
            return None;
        }
        let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        if width == 0
            || height == 0
            || width > MAX_PNG_SIDE
            || height > MAX_PNG_SIDE
            || width as u64 * height as u64 > MAX_PNG_PIXELS
        {
            return None;
        }
        Pixmap::decode_png(&bytes).ok()
    }

    /// The black veil used for the "dim" step of the power ladder.
    pub fn dim_layer(level: f32) -> Rgba {
        Rgba::rgba(0, 0, 0, (level.clamp(0.0, 0.95) * 255.0).round() as u8)
    }

    pub fn fill_path_px(&mut self, path: &Path, color: Rgba) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        self.pixmap.fill_path(
            path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    /// Vertical mica-like gradient inside a rounded rectangle.
    pub fn gradient_round(&mut self, rect: Rect, radius: f32, top: Rgba, bottom: Rgba) {
        let Some(sk) = self.sk_rect(rect) else { return };
        let path = rounded_path(sk, self.px(radius.max(0.0)));
        let stops = vec![
            tiny_skia::GradientStop::new(0.0, tiny_skia::Color::from_rgba8(top.r, top.g, top.b, top.a)),
            tiny_skia::GradientStop::new(
                1.0,
                tiny_skia::Color::from_rgba8(bottom.r, bottom.g, bottom.b, bottom.a),
            ),
        ];
        let Some(shader) = LinearGradient::new(
            Point::from_xy(sk.left(), sk.top()),
            Point::from_xy(sk.left(), sk.bottom()),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            self.fill_round(rect, radius, top);
            return;
        };
        let mut paint = Paint::default();
        paint.shader = shader;
        paint.anti_alias = true;
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    /// Soft drop shadow, approximated with a stack of translucent rings.
    pub fn shadow(&mut self, rect: Rect, radius: f32, spread: f32, color: Rgba) {
        if color.a == 0 || spread <= 0.0 {
            return;
        }
        let layers = 6;
        for step in (1..=layers).rev() {
            let grow = spread * step as f32 / layers as f32;
            let alpha = (color.a as f32 * 0.11) as u8;
            self.fill_round(
                rect.inset(-grow),
                radius + grow,
                color.with_alpha(alpha),
            );
        }
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Rgba) {
        let mut builder = PathBuilder::new();
        builder.move_to(self.px(x1), self.px(y1));
        builder.line_to(self.px(x2), self.px(y2));
        let Some(path) = builder.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: self.px(width),
            miter_limit: 4.0,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            dash: None,
        };
        self.pixmap
            .stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        if radius <= 0.0 || color.a == 0 {
            return;
        }
        let rect = Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        self.fill_round(rect, radius, color);
    }

    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32, color: Rgba) {
        if radius <= 0.0 {
            return;
        }
        let rect = Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        self.stroke_round(rect, radius, width, color);
    }

    /// Draw an image scaled into `dest`, clipping it to rounded corners.
    pub fn draw_image(&mut self, source: &Pixmap, dest: Rect, radius: f32) {
        let Some(sk) = self.sk_rect(dest) else { return };
        let dst_w = sk.width().round().max(1.0) as u32;
        let dst_h = sk.height().round().max(1.0) as u32;
        let ox = sk.left().round() as i32;
        let oy = sk.top().round() as i32;
        let src_w = source.width();
        let src_h = source.height();
        if src_w == 0 || src_h == 0 {
            return;
        }
        let canvas_w = self.pixmap.width() as i32;
        let canvas_h = self.pixmap.height() as i32;
        let corner = self.px(radius);
        let src = source.data();
        let Canvas { pixmap, .. } = self;
        let dst = pixmap.data_mut();
        for row in 0..dst_h {
            let y = oy + row as i32;
            if y < 0 || y >= canvas_h {
                continue;
            }
            // Bilinear sample position, clamped to the source.
            let sy = (row as f32 + 0.5) * src_h as f32 / dst_h as f32 - 0.5;
            let y0 = sy.floor().max(0.0) as u32;
            let y1 = (y0 + 1).min(src_h - 1);
            let fy = (sy - y0 as f32).clamp(0.0, 1.0);
            for col in 0..dst_w {
                let x = ox + col as i32;
                if x < 0 || x >= canvas_w {
                    continue;
                }
                let coverage = rounded_coverage(
                    col as f32 + 0.5,
                    row as f32 + 0.5,
                    dst_w as f32,
                    dst_h as f32,
                    corner,
                );
                if coverage <= 0.0 {
                    continue;
                }
                let sx = (col as f32 + 0.5) * src_w as f32 / dst_w as f32 - 0.5;
                let x0 = sx.floor().max(0.0) as u32;
                let x1 = (x0 + 1).min(src_w - 1);
                let fx = (sx - x0 as f32).clamp(0.0, 1.0);
                let at = |px: u32, py: u32| ((py * src_w + px) * 4) as usize;
                let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
                let mut sample = [0f32; 4];
                for channel in 0..4 {
                    let top = src[a + channel] as f32 * (1.0 - fx) + src[b + channel] as f32 * fx;
                    let bottom = src[c + channel] as f32 * (1.0 - fx) + src[d + channel] as f32 * fx;
                    sample[channel] = top * (1.0 - fy) + bottom * fy;
                }
                let alpha = sample[3] / 255.0 * coverage;
                if alpha <= 0.0 {
                    continue;
                }
                let index = ((y as u32 * canvas_w as u32 + x as u32) * 4) as usize;
                let inv = 1.0 - alpha;
                for channel in 0..3 {
                    dst[index + channel] =
                        (sample[channel] * coverage + dst[index + channel] as f32 * inv)
                            .clamp(0.0, 255.0) as u8;
                }
                dst[index + 3] =
                    (sample[3] * coverage + dst[index + 3] as f32 * inv).clamp(0.0, 255.0) as u8;
            }
        }
    }

    pub fn line_height(&self, px_size: f32) -> f32 {
        let px = self.px(px_size);
        self.font
            .horizontal_line_metrics(px)
            .map(|m| m.new_line_size / self.scale)
            .unwrap_or(px_size * 1.32)
    }

    /// Distance from the top of a line box to the baseline.
    pub fn ascent(&self, px_size: f32) -> f32 {
        let px = self.px(px_size);
        self.font
            .horizontal_line_metrics(px)
            .map(|m| m.ascent / self.scale)
            .unwrap_or(px_size * 0.8)
    }

    pub fn text_width(&mut self, text: &str, px_size: f32) -> f32 {
        let mut width = 0.0;
        for c in text.chars() {
            width += self.glyph_advance(c, px_size) / self.scale;
        }
        width
    }

    fn cache_key(c: char, px_size: f32, scale: f32) -> (char, u32) {
        (c, (px_size * scale * 4.0).round().max(1.0) as u32)
    }

    fn ensure_glyph(&mut self, c: char, px_size: f32) {
        let key = Self::cache_key(c, px_size, self.scale);
        if self.glyphs.contains_key(&key) {
            return;
        }
        if self.glyphs.len() > 4096 {
            self.glyphs.clear();
        }
        let px = self.px(px_size);
        let (metrics, bitmap) = self.font.rasterize(c, px);
        self.glyphs.insert(
            key,
            Glyph {
                width: metrics.width,
                height: metrics.height,
                xmin: metrics.xmin,
                ymin: metrics.ymin,
                advance: metrics.advance_width,
                bitmap,
            },
        );
    }

    fn glyph_advance(&mut self, c: char, px_size: f32) -> f32 {
        self.ensure_glyph(c, px_size);
        let key = Self::cache_key(c, px_size, self.scale);
        self.glyphs.get(&key).map(|g| g.advance).unwrap_or(0.0)
    }

    /// Draw text with its baseline at `baseline` (logical units).
    pub fn text(&mut self, x: f32, baseline: f32, text: &str, px_size: f32, color: Rgba) {
        if color.a == 0 || text.is_empty() || !x.is_finite() {
            return;
        }
        for c in text.chars() {
            self.ensure_glyph(c, px_size);
        }
        let scale = self.scale;
        let mut pen = x * scale;
        let baseline_px = baseline * scale;
        let canvas_w = self.pixmap.width() as i32;
        let canvas_h = self.pixmap.height() as i32;
        let Canvas { pixmap, glyphs, .. } = self;
        let data = pixmap.data_mut();
        for c in text.chars() {
            let key = Canvas::cache_key(c, px_size, scale);
            let Some(glyph) = glyphs.get(&key) else {
                continue;
            };
            let gx = (pen + glyph.xmin as f32).round() as i32;
            let gy = (baseline_px - (glyph.height as f32 + glyph.ymin as f32)).round() as i32;
            for row in 0..glyph.height as i32 {
                let y = gy + row;
                if y < 0 || y >= canvas_h {
                    continue;
                }
                for col in 0..glyph.width as i32 {
                    let xx = gx + col;
                    if xx < 0 || xx >= canvas_w {
                        continue;
                    }
                    let coverage = glyph.bitmap[(row as usize) * glyph.width + col as usize];
                    if coverage == 0 {
                        continue;
                    }
                    blend(data, (y as usize * canvas_w as usize + xx as usize) * 4, color, coverage);
                }
            }
            pen += glyph.advance;
        }
    }

    /// Text vertically centred in `rect`, starting at `rect.x`.
    pub fn text_in(&mut self, rect: Rect, text: &str, px_size: f32, color: Rgba) {
        let baseline = rect.center_y() + self.ascent(px_size) / 2.0 - px_size * 0.06;
        self.text(rect.x, baseline, text, px_size, color);
    }

    pub fn text_centered(&mut self, rect: Rect, text: &str, px_size: f32, color: Rgba) {
        let width = self.text_width(text, px_size);
        let x = rect.center_x() - width / 2.0;
        let baseline = rect.center_y() + self.ascent(px_size) / 2.0 - px_size * 0.06;
        self.text(x, baseline, text, px_size, color);
    }

    pub fn text_right(&mut self, rect: Rect, text: &str, px_size: f32, color: Rgba) {
        let width = self.text_width(text, px_size);
        let x = rect.right() - width;
        let baseline = rect.center_y() + self.ascent(px_size) / 2.0 - px_size * 0.06;
        self.text(x, baseline, text, px_size, color);
    }

    /// Truncate with an ellipsis so the text fits `max_width`.
    pub fn ellipsize(&mut self, text: &str, px_size: f32, max_width: f32) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        if self.text_width(text, px_size) <= max_width {
            return text.to_string();
        }
        let ellipsis_width = self.text_width("…", px_size);
        let mut out = String::new();
        let mut width = 0.0;
        for c in text.chars() {
            let advance = self.glyph_advance(c, px_size) / self.scale;
            if width + advance + ellipsis_width > max_width {
                break;
            }
            width += advance;
            out.push(c);
        }
        out.push('…');
        out
    }
}

/// Composite one premultiplied RGBA pixel over an opaque background.
/// The stored channels are already scaled by alpha, so each result channel
/// is the premultiplied value plus the background's share of the remaining
/// transparency; the result is fully opaque.
fn flatten_pixel(pixel: [u8; 4], background: Rgba) -> [u8; 4] {
    let alpha = pixel[3] as u32;
    let inv = 255 - alpha;
    let channel = |premultiplied: u8, under: u8| -> u8 {
        (premultiplied as u32 + under as u32 * inv / 255).min(255) as u8
    };
    [
        channel(pixel[0], background.r),
        channel(pixel[1], background.g),
        channel(pixel[2], background.b),
        255,
    ]
}

fn rounded_path(rect: SkRect, radius: f32) -> Path {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut builder = PathBuilder::new();
    if r <= 0.01 {
        builder.push_rect(rect);
        return builder.finish().expect("vetro: empty rectangle path");
    }
    let (l, t, rt, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    // 0.5523 is the circular-arc magic number for cubic curves.
    let k = r * 0.5523;
    builder.move_to(l + r, t);
    builder.line_to(rt - r, t);
    builder.cubic_to(rt - r + k, t, rt, t + r - k, rt, t + r);
    builder.line_to(rt, b - r);
    builder.cubic_to(rt, b - r + k, rt - r + k, b, rt - r, b);
    builder.line_to(l + r, b);
    builder.cubic_to(l + r - k, b, l, b - r + k, l, b - r);
    builder.line_to(l, t + r);
    builder.cubic_to(l, t + r - k, l + r - k, t, l + r, t);
    builder.close();
    builder.finish().expect("vetro: empty rounded path")
}

/// Signed-distance coverage for a rounded rectangle, 1px of anti-aliasing.
fn rounded_coverage(x: f32, y: f32, w: f32, h: f32, radius: f32) -> f32 {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    let qx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - r);
    let outer = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let distance = outer + qx.max(qy).min(0.0) - r;
    (0.5 - distance).clamp(0.0, 1.0)
}

fn blend(data: &mut [u8], index: usize, color: Rgba, coverage: u8) {
    let alpha = coverage as u32 * color.a as u32 / 255;
    if alpha == 0 {
        return;
    }
    let inv = 255 - alpha;
    for (channel, component) in [color.r, color.g, color.b].into_iter().enumerate() {
        let source = component as u32 * alpha / 255;
        data[index + channel] = (source + data[index + channel] as u32 * inv / 255).min(255) as u8;
    }
    data[index + 3] = (alpha + data[index + 3] as u32 * inv / 255).min(255) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_helpers() {
        let rect = Rect::new(10.0, 10.0, 100.0, 40.0);
        assert_eq!(rect.right(), 110.0);
        assert!(rect.contains(50.0, 20.0));
        assert!(!rect.contains(5.0, 20.0));
        let (left, right) = rect.split_left(30.0, 10.0);
        assert_eq!(left.w, 30.0);
        assert_eq!(right.x, 50.0);
        assert_eq!(right.w, 60.0);
    }

    #[test]
    fn flatten_composites_premultiplied_pixels() {
        // Half-transparent pixel over white: the background contributes
        // 255 * (255 - 128) / 255 = 127 to every channel, on top of the
        // already-premultiplied values.
        let white = Rgba::rgba(255, 255, 255, 255);
        assert_eq!(
            flatten_pixel([64, 32, 0, 128], white),
            [64 + 127, 32 + 127, 127, 255]
        );
        // Fully transparent becomes the background; opaque is unchanged.
        assert_eq!(flatten_pixel([0, 0, 0, 0], white), [255, 255, 255, 255]);
        assert_eq!(
            flatten_pixel([10, 20, 30, 255], white),
            [10, 20, 30, 255]
        );
    }

    #[test]
    fn coverage_is_solid_inside_and_clear_outside() {
        assert!(rounded_coverage(10.0, 10.0, 20.0, 20.0, 4.0) > 0.99);
        assert_eq!(rounded_coverage(0.0, 0.0, 20.0, 20.0, 6.0), 0.0);
        // Corner of a rounded rect is outside the shape.
        assert!(rounded_coverage(0.5, 0.5, 20.0, 20.0, 6.0) < 0.5);
    }
}
