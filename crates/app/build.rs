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
    let ico = PathBuf::from(env::var("OUT_DIR").unwrap()).join("bolttext.ico");
    fs::write(&ico, ico::file(ico::SIZES)).unwrap();
    let mut resource = winresource::WindowsResource::new();
    // Windows takes the icon with the lowest number for that of the program.
    resource.set_icon(ico.to_str().unwrap());
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("icon");
    for line in fs::read_to_string(here.join("files.txt")).unwrap().lines() {
        let mut words = line.split(' ');
        if let (Some(number), Some(name)) = (words.next().filter(|n| n.parse::<u16>().is_ok()), words.next()) {
            resource.set_icon_with_id(here.join(format!("files/{name}.ico")).to_str().unwrap(), number);
        }
    }
    resource.set("ProductName", "BoltText");
    resource.set("FileDescription", "BoltText");
    resource.compile().unwrap();
}
