//! 构建期图标生成：复用 `src/branding/draw.rs` 程序化绘制品牌图标。
//! - 导出标题栏 `logo.png`（应用内 `include_bytes!` 引用）。
//! - Windows：生成多尺寸 `.ico` 并用 winresource 嵌入 exe（资源管理器/任务栏图标）。

#[path = "src/branding/draw.rs"]
mod draw;

use std::io::BufWriter;
use std::path::Path;

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let out = Path::new(&out_dir);

    // 标题栏 logo（按显示尺寸 18px 的 2 倍渲染，避免缩放锯齿）。
    write_png(&out.join("logo.png"), 36);

    #[cfg(target_os = "windows")]
    embed_ico(out);

    println!("cargo:rerun-if-changed=src/branding/draw.rs");
    println!("cargo:rerun-if-changed=locales");
    println!("cargo:rerun-if-changed=build.rs");
}

fn write_png(path: &Path, size: u32) {
    let rgba = draw::render_icon_rgba(size);
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(BufWriter::new(file), size, size);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png header")
        .write_image_data(&rgba)
        .expect("png data");
}

#[cfg(target_os = "windows")]
fn embed_ico(out: &Path) {
    let ico_path = out.join("icon.ico");
    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in [16u32, 24, 32, 48, 64, 128, 256] {
        let rgba = draw::render_icon_rgba(size);
        let image = ico::IconImage::from_rgba_data(size, size, rgba);
        dir.add_entry(ico::IconDirEntry::encode(&image).expect("encode ico entry"));
    }
    let file = std::fs::File::create(&ico_path).expect("create ico");
    dir.write(BufWriter::new(file)).expect("write ico");

    // WiX needs the actual .ico file.  Keep a copy beside the release binary
    // so cargo-wix can use it without embedding the whole ParqForge.exe as an
    // Icon stream in the MSI.
    // Cargo may put the package name and hash in separate directories.
    let profile_dir = out
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent)
        .expect("resolve Cargo profile directory");
    std::fs::copy(&ico_path, profile_dir.join("ParqForge.ico"))
        .expect("copy ico to Cargo profile directory");

    // 显式覆盖版本资源字符串：否则 winresource 默认用包名 parqforge-desktop 填
    // ProductName/FileDescription，导致「打开方式」/文件属性/任务管理器显示 parqforge-desktop。
    // GPUI Fast embeds the Windows manifest (Common Controls v6 and PerMonitorV2).
    winresource::WindowsResource::new()
        .set_icon(ico_path.to_str().expect("ico path utf8"))
        .set("ProductName", "ParqForge")
        .set("FileDescription", "ParqForge")
        // Explorer resolves MUIVerb 101. Use neutral sublanguages for all English and Chinese locales.
        .append_rc_content(
            r#"
LANGUAGE 9, 0
STRINGTABLE
BEGIN
    101 "Open with ParqForge"
END
LANGUAGE 4, 0
STRINGTABLE
BEGIN
    101 "使用 ParqForge 打开"
END
"#,
        )
        .compile()
        .expect("embed Windows resources");
}
