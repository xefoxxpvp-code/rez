//! Draws a [`Crosshair`] into an RGBA image. The same output feeds the overlay window and
//! the UI previews, so what the editor shows is exactly what appears in game.

use std::path::Path;

use tiny_skia::{Color, FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

use super::model::{Crosshair, Lines};
use crate::imaging::{decode_png, encode_png, unpremultiply, RgbaImage};

/// Integer pixel layout of one set of arms, on the panel's pixel grid.
struct Arms {
    gap: i32,
    len_h: i32,
    len_v: i32,
    thick: i32,
}

fn px_round(v: f32) -> i32 {
    v.round() as i32
}

fn arms(lines: &Lines, scale: f32) -> Arms {
    let vertical = lines.vertical_length.unwrap_or(lines.length);
    Arms {
        gap: px_round(lines.gap * scale),
        len_h: px_round(lines.length * scale).max(1),
        len_v: px_round(vertical * scale).max(1),
        thick: px_round(lines.thickness * scale).max(1),
    }
}

/// Rectangles (x, y, w, h) of the arms around center pixel (c, c).
fn arm_rects(a: &Arms, c: i32, t_style: bool) -> Vec<(i32, i32, i32, i32)> {
    let edge = c - a.thick / 2;
    let mut rects = vec![
        (c + a.gap, edge, a.len_h, a.thick),                 // right
        (c - a.gap - a.len_h + 1, edge, a.len_h, a.thick),   // left
        (edge, c + a.gap, a.thick, a.len_v),                 // bottom
    ];
    if !t_style {
        rects.push((edge, c - a.gap - a.len_v + 1, a.thick, a.len_v)); // top
    }
    rects
}

fn paint(r: u8, g: u8, b: u8, opacity: f32, anti_alias: bool) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(r, g, b, (opacity.clamp(0.0, 1.0) * 255.0).round() as u8));
    p.anti_alias = anti_alias;
    p
}

fn fill(pm: &mut Pixmap, (x, y, w, h): (i32, i32, i32, i32), p: &Paint, t: Transform) {
    if let Some(rect) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
        pm.fill_rect(rect, p, t, None);
    }
}

fn grow((x, y, w, h): (i32, i32, i32, i32), o: i32) -> (i32, i32, i32, i32) {
    (x - o, y - o, w + 2 * o, h + 2 * o)
}

fn load_image(c: &Crosshair, image_dir: &Path) -> Option<RgbaImage> {
    let name = c.image.as_deref()?;
    let bytes = std::fs::read(image_dir.join(name)).ok()?;
    decode_png(&bytes).ok()
}

/// Largest canvas side the renderer will ever allocate.
pub const MAX_CANVAS: u32 = 2049;

/// Renders the crosshair centered on an odd, square canvas. Pixels are premultiplied RGBA;
/// the center pixel is (width / 2, height / 2).
///
/// Shapes are laid out on whole pixels of the panel, then squeezed horizontally by `x_factor`
/// with anti-aliasing. Rounding each squeezed size to whole pixels instead would make the
/// arms uneven once the GPU stretches 4:3 back to the panel (2 px arms becoming 2.67 px).
pub fn render(c: &Crosshair, scale: f32, x_factor: f32, image_dir: &Path) -> RgbaImage {
    let c = &c.sanitized();
    let scale = if scale.is_finite() { (scale * c.scale).clamp(0.1, 8.0) } else { c.scale };
    let x_factor = if x_factor.is_finite() { x_factor.clamp(0.1, 4.0) } else { 1.0 };
    let squeezed = (x_factor - 1.0).abs() > 1e-4;
    let o = if c.outline.enabled { px_round(c.outline.thickness * scale).max(1) } else { 0 };
    let image = load_image(c, image_dir);
    let line_sets: Vec<(&Lines, Arms)> = [&c.inner, &c.outer]
        .into_iter()
        .filter(|l| l.enabled && image.is_none())
        .map(|l| (l, arms(l, scale)))
        .collect();

    // Half-size of the drawing, in pixels.
    let mut extent = 0i32;
    for (_, a) in &line_sets {
        // A negative gap puts the arms on the other side of the center: size by magnitude.
        extent = extent.max(a.gap.abs() + a.len_h).max(a.gap.abs() + a.len_v);
    }
    let dot = px_round(c.dot.size * scale).max(1);
    if c.dot.enabled && image.is_none() {
        extent = extent.max(dot / 2 + 1);
    }
    let ring_r = c.circle.radius * scale;
    let ring_w = (c.circle.thickness * scale).max(1.0);
    if c.circle.enabled && image.is_none() {
        extent = extent.max((ring_r + ring_w).ceil() as i32);
    }
    let img_scale = c.image_scale.max(0.01) * scale;
    if let Some(img) = &image {
        extent = extent.max(((img.width.max(img.height)) as f32 * img_scale / 2.0).ceil() as i32);
    }
    extent += o + 2;
    // A widening factor (> 1) needs room on the sides too.
    extent = (extent as f32 * x_factor.max(1.0)).ceil() as i32;
    extent = extent.min((MAX_CANVAS as i32 - 1) / 2);
    let size = (2 * extent + 1) as u32;
    let center = extent;
    let mut pm = Pixmap::new(size, size).expect("non-zero canvas");
    let (r, g, b) = c.rgb();
    let cx = center as f32 + 0.5;

    if let Some(img) = image {
        if let Some(src) = premultiplied_pixmap(&img) {
            let (w, h) = (img.width as f32 * img_scale * x_factor, img.height as f32 * img_scale);
            let tx = cx - w / 2.0;
            let ty = cx - h / 2.0;
            let pp = PixmapPaint { opacity: c.image_opacity.clamp(0.0, 1.0), quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
            let t = Transform::from_scale(img_scale * x_factor, img_scale).post_translate(tx, ty);
            pm.draw_pixmap(0, 0, src.as_ref(), &pp, t, None);
        }
        return finish(pm);
    }

    // Horizontal squeeze around the center pixel's middle.
    let t = Transform::from_row(x_factor, 0.0, 0.0, 1.0, cx * (1.0 - x_factor), 0.0);
    let outline = paint(0, 0, 0, c.outline.opacity, squeezed);
    let ring = |pm: &mut Pixmap, width: f32, p: &Paint| {
        let rect = Rect::from_xywh(cx - ring_r, cx - ring_r, 2.0 * ring_r, 2.0 * ring_r);
        if let Some(path) = rect.and_then(PathBuilder::from_oval) {
            let stroke = Stroke { width, ..Stroke::default() };
            pm.stroke_path(&path, p, &stroke, t, None);
        }
    };
    let dot_rect = (center - dot / 2, center - dot / 2, dot, dot);

    // Outlines first, under every shape.
    if o > 0 {
        for (_, a) in &line_sets {
            for rect in arm_rects(a, center, c.t_style) {
                fill(&mut pm, grow(rect, o), &outline, t);
            }
        }
        if c.dot.enabled {
            fill(&mut pm, grow(dot_rect, o), &outline, t);
        }
        if c.circle.enabled {
            ring(&mut pm, ring_w + 2.0 * o as f32, &paint(0, 0, 0, c.outline.opacity, true));
        }
    }
    for (lines, a) in &line_sets {
        let p = paint(r, g, b, lines.opacity, squeezed);
        for rect in arm_rects(a, center, c.t_style) {
            fill(&mut pm, rect, &p, t);
        }
    }
    if c.circle.enabled {
        ring(&mut pm, ring_w, &paint(r, g, b, c.circle.opacity, true));
    }
    if c.dot.enabled {
        fill(&mut pm, dot_rect, &paint(r, g, b, c.dot.opacity, squeezed), t);
    }
    finish(pm)
}

fn premultiplied_pixmap(img: &RgbaImage) -> Option<Pixmap> {
    let mut data = img.pixels.clone();
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        for ch in &mut p[..3] {
            *ch = ((*ch as u32 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(img.width, img.height)?)
}

fn finish(pm: Pixmap) -> RgbaImage {
    RgbaImage { width: pm.width(), height: pm.height(), pixels: pm.take() }
}

/// PNG preview (straight alpha) for the UI.
pub fn render_png(c: &Crosshair, scale: f32, image_dir: &Path) -> Vec<u8> {
    let mut img = render(c, scale, 1.0, image_dir);
    unpremultiply(&mut img.pixels);
    encode_png(&img.pixels, img.width, img.height).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::crosshair::model::{Circle, Dot, Lines};

    /// Fixed shapes for geometry tests (independent of the shipped presets).
    fn preset(name: &str) -> Crosshair {
        let base = |color: &str| Crosshair { color: color.into(), ..Default::default() };
        match name {
            "Classique" => Crosshair { inner: Lines { length: 6.0, thickness: 2.0, gap: 3.0, ..Lines::default() }, ..base("#00FF00") },
            "T" => Crosshair { inner: Lines { length: 7.0, thickness: 2.0, gap: 4.0, ..Lines::default() }, t_style: true, ..base("#00FFFF") },
            "Point" => Crosshair {
                inner: Lines { enabled: false, ..Lines::default() },
                dot: Dot { enabled: true, size: 4.0, opacity: 1.0 },
                ..base("#FFFFFF")
            },
            "Cercle" => Crosshair {
                inner: Lines { enabled: false, ..Lines::default() },
                dot: Dot { enabled: true, size: 3.0, opacity: 1.0 },
                circle: Circle { enabled: true, radius: 14.0, thickness: 2.0, opacity: 1.0 },
                ..base("#FF4FD8")
            },
            _ => panic!("unknown fixture {name}"),
        }
    }

    /// Straight-alpha RGBA of pixel (x, y).
    fn px(img: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        let p = &img.pixels[i..i + 4];
        [p[0], p[1], p[2], p[3]]
    }

    fn center(img: &RgbaImage) -> (u32, u32) {
        (img.width / 2, img.height / 2)
    }

    fn none() -> &'static Path {
        Path::new("")
    }

    #[test]
    fn canvas_is_odd_and_centered() {
        let img = render(&preset("Classique"), 1.0, 1.0, none());
        assert_eq!(img.width % 2, 1);
        assert_eq!(img.width, img.height);
        assert_eq!(img.pixels.len(), (img.width * img.height * 4) as usize);
    }

    #[test]
    fn center_is_transparent_with_gap() {
        let img = render(&preset("Classique"), 1.0, 1.0, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx, cy)[3], 0);
    }

    #[test]
    fn right_arm_pixel_is_green() {
        let img = render(&preset("Classique"), 1.0, 1.0, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx + 4, cy), [0, 255, 0, 255]);
    }

    #[test]
    fn outline_pixel_is_black() {
        let img = render(&preset("Classique"), 1.0, 1.0, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx + 3 + 6, cy), [0, 0, 0, 255]);
    }

    #[test]
    fn t_style_has_no_top_arm() {
        let img = render(&preset("T"), 1.0, 1.0, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx, cy - 6)[3], 0, "top arm must be absent");
        assert_eq!(px(&img, cx, cy + 6), [0, 255, 255, 255], "bottom arm present");
    }

    #[test]
    fn dot_center_is_white() {
        let img = render(&preset("Point"), 1.0, 1.0, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx, cy), [255, 255, 255, 255]);
    }

    #[test]
    fn x_factor_shrinks_horizontal_extent() {
        let img = render(&preset("Classique"), 1.0, 0.5, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx + 6, cy)[3], 0, "right arm shortened");
        assert_eq!(px(&img, cx, cy + 6)[3], 255, "vertical arm keeps its height");
    }

    /// Summed coverage (0..1 per pixel) along row `y` between columns `x0..x1`.
    fn coverage(img: &RgbaImage, y: u32, x0: u32, x1: u32) -> f32 {
        (x0..x1).map(|x| px(img, x, y)[3] as f32 / 255.0).sum()
    }

    #[test]
    fn squeeze_keeps_arm_weight_exact() {
        // 4:3 stretched on 16:9: a 2 px arm must cover 1.5 desktop px (2 px once stretched),
        // not be rounded to 2 desktop px (2.67 px once stretched).
        let mut c = preset("Classique");
        c.outline.enabled = false;
        let img = render(&c, 1.0, 0.75, none());
        let (cx, cy) = center(&img);
        let w = coverage(&img, cy + 6, 0, img.width);
        assert!((w - 1.5).abs() < 0.1, "vertical arm width {w}");
        let right = coverage(&img, cy, cx + 1, img.width);
        let left = coverage(&img, cy, 0, cx);
        assert!((right - 4.5).abs() < 0.1 && (left - 4.5).abs() < 0.1, "arms {left} / {right}");
    }

    #[test]
    fn scale_doubles_distances() {
        let img = render(&preset("Classique"), 2.0, 1.0, none());
        let (cx, cy) = center(&img);
        assert_eq!(px(&img, cx + 8, cy), [0, 255, 0, 255]);
        assert_eq!(px(&img, cx + 3, cy)[3], 0, "inside the doubled gap (outline starts at +4)");
    }

    #[test]
    fn crosshair_scale_multiplies_the_render_scale() {
        let mut big = preset("Classique");
        big.scale = 2.0;
        let a = render(&big, 1.0, 1.0, none());
        let b = render(&preset("Classique"), 2.0, 1.0, none());
        assert_eq!((a.width, a.pixels), (b.width, b.pixels));
    }

    #[test]
    fn circle_ring_is_drawn() {
        let img = render(&preset("Cercle"), 1.0, 1.0, none());
        let (cx, cy) = center(&img);
        let ring = px(&img, cx + 14, cy);
        assert!(ring[3] > 0, "ring pixel should be painted, got {ring:?}");
        assert_eq!(px(&img, cx + 8, cy)[3], 0, "inside the ring is empty");
    }

    #[test]
    fn negative_gap_keeps_arms_inside_the_canvas() {
        let mut c = preset("Classique");
        c.outline.enabled = false;
        c.inner.gap = -5.0;
        c.inner.length = 2.0;
        let img = render(&c, 1.0, 1.0, none());
        let painted = img.pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
        assert!(painted > 0, "arms must stay visible with a negative gap");
    }

    #[test]
    fn hostile_crosshair_renders_a_bounded_canvas() {
        let mut c = preset("Classique");
        c.inner.length = 1e30;
        c.circle.enabled = true;
        c.circle.radius = f32::INFINITY;
        let img = render(&c, 4.0, 1.0, none());
        assert!(img.width <= MAX_CANVAS && img.height <= MAX_CANVAS);
    }

    #[test]
    fn render_png_is_a_png() {
        let png = render_png(&preset("Classique"), 2.0, none());
        assert_eq!(&png[..4], &[0x89, b'P', b'N', b'G']);
    }
}
