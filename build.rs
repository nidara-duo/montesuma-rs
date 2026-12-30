//! Значок игры для Windows: красная фишка с кристаллом из ресурсов игры.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    windows_icon();
}

#[cfg(windows)]
fn windows_icon() {
    let src = "assets/Data/Gfx/Caps_d.png";
    println!("cargo:rerun-if-changed={src}");
    let ico = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.ico");
    let made = image::open(src).ok().and_then(|i| {
        let chip = i.crop_imm(160, 0, 78, 78).resize_exact(128, 128, image::imageops::FilterType::CatmullRom);
        chip.to_rgba8().save(&ico).ok()
    });
    if made.is_none() {
        println!("cargo:warning=значок не собран: нет {src}");
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon(ico.to_str().unwrap());
    r.set("ProductName", "Сокровища Монтесумы").set("FileDescription", "Сокровища Монтесумы");
    if let Err(e) = r.compile() {
        println!("cargo:warning=значок не вшит: {e}");
    }
}
