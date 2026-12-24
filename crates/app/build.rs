use std::{env, fs, path::PathBuf};

#[path = "src/ico.rs"]
mod ico;
#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=src/ico.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("logo.png"), icon::render(256).encode_png().unwrap()).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = out.join("letterpin.ico");
    fs::write(&ico, ico::file(ico::SIZES)).unwrap();
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().unwrap());
    resource.set("ProductName", "Letterpin");
    resource.set("FileDescription", "Letterpin");
    resource.compile().unwrap();
}
