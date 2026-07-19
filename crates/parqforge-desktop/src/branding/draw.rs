//! ParqForge 品牌图标：纯 Rust（tiny-skia）程序化矢量绘制。
//!
//! 母题：错缝拼花地板——正俯视、45° 斜铺、逐行半块错位的长木板；皇家深蓝圆角方底 +
//! 冷调多色木板。运行期无此依赖：仅 build.rs（嵌 .ico + 导出 logo.png）与预览示例经
//! `#[path]` 复用本文件。

use tiny_skia::{FillRule, Mask, Paint, PathBuilder, Pixmap, Transform};

type Rgb = (u8, u8, u8);

/// 圆角方底色（皇家深蓝）。
const BG: Rgb = (0x24, 0x36, 0x5C);
/// 木板取色（浅→蓝→靛→青），按位置确定性取用形成多彩错落。
const PLANKS: [Rgb; 5] = [
    (0xDC, 0xE9, 0xFF),
    (0x8F, 0xBE, 0xFF),
    (0x4C, 0x86, 0xE8),
    (0x2F, 0xB3, 0xA8),
    (0x6F, 0xD8, 0xC6),
];

/// 图形四周留白比例（相对整幅尺寸）：图形只占内部 (1-2*MARGIN) 区域，四周透明。
/// 让图标集成到状态栏 / 「打开方式」等小尺寸位置时视觉不至于过大顶满。
const MARGIN: f32 = 0.05;

/// 渲染指定尺寸的图标为直通（straight-alpha）RGBA8。
pub fn render_icon_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut pm = Pixmap::new(size.max(1), size.max(1)).expect("pixmap");

    // 图形内缩留出透明外边距：占据居中的 inner×inner 方形。
    let pad = s * MARGIN;
    let inner = s - 2.0 * pad;
    let (cx, cy) = (s * 0.5, s * 0.5);

    // 圆角方（squircle）：既作底色，也作裁剪蒙版，圆角自然形成。
    let shape = rounded_rect(pad, pad, inner, inner, inner * 0.235);
    fill(&mut pm, &shape, BG, Transform::identity(), None);

    let mut mask = Mask::new(size.max(1), size.max(1)).expect("mask");
    mask.fill_path(&shape, FillRule::Winding, true, Transform::identity());

    // 木板整体绕中心旋转 45°，裁进形状；几何尺度用内部区域 inner。
    let rot = Transform::from_rotate_at(45.0, cx, cy);
    draw_floorboards(&mut pm, inner, cx, cy, rot, &mask);

    to_straight_rgba(&pm)
}

/// 3 排、45° 长板错缝：中间排接缝落在图标中心（2 块对接、两端伸出画面），上下两排半块错位补齐。
/// `s` 为图形内部尺度（含边距时 < 画幅），`(cx,cy)` 为画幅中心。
fn draw_floorboards(pm: &mut Pixmap, s: f32, cx: f32, cy: f32, rot: Transform, mask: &Mask) {
    let h = s * 0.242; // 木板高
    let g = s * 0.095; // 勾缝
    let l = s * 0.77; // 木板长
    let r = h * 0.22;
    let pitch = l + g; // 行内木板间距
    let rpitch = h + g; // 行间距

    for row in -3..=3 {
        let y = cy + row as f32 * rpitch - h * 0.5;
        // 每行半块错位；row=0（中间排）接缝落在图标中心。
        let phase = row as f32 * pitch * 0.5;
        for m in -3..=3 {
            let x = cx - l - g * 0.5 + m as f32 * pitch + phase;
            // 剔除中心明显在图形区外的木板（长板被裁后仍是完整大块，不留碎边角）。
            let (rcx, rcy) = rotate_about(x + l * 0.5, y + h * 0.5, cx, cy, 45.0);
            if rcx < cx - 0.65 * s
                || rcx > cx + 0.65 * s
                || rcy < cy - 0.65 * s
                || rcy > cy + 0.65 * s
            {
                continue;
            }
            let color = PLANKS[(rnd(row, m) * PLANKS.len() as f32) as usize % PLANKS.len()];
            let rect = rounded_rect(x, y, l, h, r);
            fill(pm, &rect, color, rot, Some(mask));
        }
    }
}

/// 绕 (ox,oy) 旋转 angle 度。
fn rotate_about(px: f32, py: f32, ox: f32, oy: f32, angle_deg: f32) -> (f32, f32) {
    let (sin, cos) = angle_deg.to_radians().sin_cos();
    let (dx, dy) = (px - ox, py - oy);
    (ox + dx * cos - dy * sin, oy + dx * sin + dy * cos)
}

/// 确定性伪随机 [0,1)。
fn rnd(a: i32, b: i32) -> f32 {
    let mut h = (a.wrapping_mul(73_856_093) ^ b.wrapping_mul(19_349_663)) as u32;
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h % 100_000) as f32 / 100_000.0
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish().expect("rounded rect path")
}

fn fill(
    pm: &mut Pixmap,
    path: &tiny_skia::Path,
    c: Rgb,
    transform: Transform,
    mask: Option<&Mask>,
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color_rgba8(c.0, c.1, c.2, 255);
    pm.fill_path(path, &paint, FillRule::Winding, transform, mask);
}

/// tiny-skia 的 Pixmap 是预乘 alpha；转成直通 RGBA8 供 png/ico 编码。
fn to_straight_rgba(pm: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pm.data().len());
    for px in pm.pixels() {
        let a = px.alpha();
        let (r, g, b) = if a == 0 {
            (0, 0, 0)
        } else {
            let f = 255.0 / a as f32;
            (
                (px.red() as f32 * f).round().min(255.0) as u8,
                (px.green() as f32 * f).round().min(255.0) as u8,
                (px.blue() as f32 * f).round().min(255.0) as u8,
            )
        };
        out.extend_from_slice(&[r, g, b, a]);
    }
    out
}
