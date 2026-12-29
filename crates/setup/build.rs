//! The icon of the installer is that of the program, and it says who it is. Windows never asks for an administrator, though the
//! name says "setup": the linker's own manifest says `asInvoker`.

use std::{env, fs, path::PathBuf};

#[path = "../app/src/ico.rs"]
mod ico;
#[path = "../app/src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=../app/src/ico.rs");
    println!("cargo:rerun-if-changed=../app/src/icon.rs");
    println!("cargo:rerun-if-changed=../app/icon/sign");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // It is started from the folder with the downloads, where a web page can put a file. The libraries it is linked with
        // come from System32 and from nowhere else (`tests/planted.rs`). For those that come later see `main`.
        println!("cargo:rustc-link-arg-bin=bolttext-setup=/DEPENDENTLOADFLAG:0x800");
    }
    let ico = PathBuf::from(env::var("OUT_DIR").unwrap()).join("bolttext.ico");
    fs::write(&ico, ico::file(ico::SIZES)).unwrap();
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ico.to_str().unwrap());
    resource.set("ProductName", "BoltText");
    resource.set("FileDescription", "BoltText Setup");
    resource.set("OriginalFilename", "bolttext-setup.exe");
    resource.compile_for("bolttext-setup").unwrap();
}
