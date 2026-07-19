//! 渲染图标预览 PNG 到 target/icon_preview/，用于确认设计。
//! 运行：cargo run -p parqforge-desktop --example render_icon

#[path = "../src/branding/draw.rs"]
mod draw;

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

fn write_png(path: &Path, size: u32) {
    let rgba = draw::render_icon_rgba(size);
    let file = File::create(path).unwrap();
    let mut enc = png::Encoder::new(BufWriter::new(file), size, size);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    println!("wrote {}", path.display());
}

fn main() {
    let dir = Path::new("target/icon_preview");
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    for size in [256u32, 128, 64, 32, 16] {
        write_png(&dir.join(format!("icon_{size}.png")), size);
    }
    println!("\nfinal icon under target/icon_preview/");
}
