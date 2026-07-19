//! Generate the project logo used by the README and project documentation.
//!
//! Run from the repository root:
//! `cargo run -p parqforge-desktop --example generate_logo`

#[path = "../src/branding/draw.rs"]
mod draw;

use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

fn main() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("resolve workspace root");
    let output = workspace_root.join("docs/assets/parqforge-logo.png");
    let size = 512;

    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).expect("create output directory");
    }

    let file = File::create(&output).expect("create logo png");
    let mut encoder = png::Encoder::new(BufWriter::new(file), size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("write png header")
        .write_image_data(&draw::render_icon_rgba(size))
        .expect("write png data");

    println!("wrote {}", output.display());
}
