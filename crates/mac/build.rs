//! Compiles the small Swift bridge and links it in.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=swift/captions.swift");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        other => other,
    }
    .to_string();
    let version = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or("14.0".into());
    let status = Command::new("xcrun")
        .args(["swiftc", "-parse-as-library", "-emit-library", "-static", "-O", "-module-name", "BoncukCaptions"])
        .args(["-target", &format!("{arch}-apple-macosx{version}")])
        .arg("-o")
        .arg(out.join("libboncuk_captions.a"))
        .arg("swift/captions.swift")
        .status()
        .expect("swiftc comes with the Xcode command line tools");
    assert!(status.success(), "the Swift bridge did not compile");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=boncuk_captions");
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    let sdk = Command::new("xcrun").args(["--show-sdk-path"]).output().expect("xcrun runs").stdout;
    println!("cargo:rustc-link-search=native={}/usr/lib/swift", String::from_utf8(sdk).unwrap().trim());
    println!("cargo:rustc-link-lib=framework=Speech");
    println!("cargo:rustc-link-lib=framework=AVFoundation");
}
