#[path = "../packaging/version.rs"]
mod version;
fn main() {
    println!("cargo:rerun-if-changed=../packaging/version.rs");
    // Only Windows programs carry these details.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut res = version::start();
    version::record(&mut res, 16, 1, &version::details("ViewZero-Torrent.exe", "ViewZero torrent downloader"));
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("torrent.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
    // These bring libraries of their own, which Windows would look for beside the program first
    // if they were loaded before main() rules that out.
    for name in ["secur32", "crypt32"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{name}.dll");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
}
