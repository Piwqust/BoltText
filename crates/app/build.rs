use std::{env, fs, path::PathBuf};

#[path = "src/ico.rs"]
mod ico;
#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=src/ico.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    println!("cargo:rerun-if-changed=icon");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    for (name, dark) in [("logo-light.png", false), ("logo-dark.png", true)] {
        fs::write(out.join(name), icon::render(256, dark).encode_png().unwrap()).unwrap();
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = out.join("bolttext.ico");
    fs::write(&ico, ico::file(ico::SIZES)).unwrap();
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().unwrap());
    resource.set("ProductName", "BoltText");
    resource.set("FileDescription", "BoltText");
    resource.compile().unwrap();
}
