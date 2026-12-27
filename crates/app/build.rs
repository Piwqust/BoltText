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
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // Not needed for a window to come up: Windows loads each when something in it is called for the first time.
        for library in ["gdiplus", "uiautomationcore", "winmm", "icuuc", "userenv", "comctl32", "oleaut32"] {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}.dll");
        }
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    let ico = out.join("bolttext.ico");
    fs::write(&ico, ico::file(ico::SIZES)).unwrap();
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().unwrap());
    resource.set("ProductName", "BoltText");
    resource.set("FileDescription", "BoltText");
    resource.compile().unwrap();
}
