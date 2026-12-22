#[path = "../packaging/version.rs"]
mod version;
fn main() {
    println!("cargo:rerun-if-changed=../packaging/version.rs");
    let mut res = version::start();
    version::record(&mut res, 16, 1, &version::details("ViewZero-Torrent.exe", "ViewZero torrent downloader"));
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("torrent.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
