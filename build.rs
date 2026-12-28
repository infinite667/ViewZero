// Generate the Windows icon group directly, so a build needs no resource compiler.
fn pixel(x: f32, y: f32) -> [u8; 4] {
    let radius = ((x - 50.).abs() - 28.).max(0.).powi(2) + ((y - 50.).abs() - 28.).max(0.).powi(2);
    if radius > 22. * 22. {
        return [0; 4];
    }
    let z = ((x - 79.) / 10.).powi(2) + ((y - 22.) / 13.).powi(2);
    if (0.24..=1.).contains(&z) {
        return [255, 252, 251, 255];
    }
    if (25.0..=82.0).contains(&y) {
        let dy = y - 25.;
        if x >= 10. + dy * 0.364 && x < 28. + dy * 0.365 {
            return [255, 151, 194, 255];
        }
        if x >= 54. - dy * 0.37 && x <= 72. - dy * 0.37 {
            return [255, 80, 145, 255];
        }
    }
    [32, 15, 19, 255]
}
#[path = "packaging/version.rs"]
mod version;
fn main() {
    // Load the recorder's libraries only when a recording starts. Startup stays light, and
    // editions of Windows without media features can still run the browser. The last four bring
    // libraries of their own, which Windows would look for in the folder of the program first
    // if they were loaded before run() rules that out.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for name in ["mfplat", "mfreadwrite", "d3d11", "mmdevapi", "winhttp", "wtsapi32", "comdlg32", "crypt32"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{name}.dll");
        }
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=packaging/version.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    #[cfg(windows)]
    compile_filters();
    #[cfg(windows)]
    compile_scripts();
    let mut res = version::start();
    let sizes = [16u32, 24, 32, 48, 64, 128];
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, n) in sizes.into_iter().enumerate() {
        let mut ico = vec![];
        for value in [40, n, n * 2, 0x200001, 0, 4 * n * n, 0, 0, 0, 0] {
            ico.extend(value.to_le_bytes());
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut sum = [0u32; 4];
                for j in 0..8 {
                    for k in 0..8 {
                        let s = 100. / (n * 8) as f32;
                        let p = pixel(
                            ((x * 8 + j) as f32 + 0.5) * s,
                            ((y * 8 + k) as f32 + 0.5) * s,
                        );
                        for c in 0..4 {
                            sum[c] += p[c] as u32;
                        }
                    }
                }
                ico.extend(sum.map(|v| (v / 64) as u8));
            }
        }
        ico.resize(ico.len() + ((n.div_ceil(32)) * 4 * n) as usize, 0);
        let id = i as u16 + 1;
        version::record(&mut res, 3, id, &ico);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((ico.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    version::record(&mut res, 14, 1, &group);
    version::record(&mut res, 16, 1, &version::details("ViewZero.exe", "ViewZero"));
    let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("viewzero.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg={}", path.display());
}

#[cfg(windows)]
fn compile_filters() {
    use std::io::Read;
    let mut lists = vec![];
    for (name, var) in [("easylist", "EL_VERSION"), ("easyprivacy", "EP_VERSION")] {
        let file = format!("assets/{name}.txt.gz");
        println!("cargo:rerun-if-changed={file}");
        let mut list = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(file).unwrap())
            .read_to_string(&mut list)
            .unwrap();
        let version = list
            .lines()
            .find_map(|line| line.strip_prefix("! Version: "))
            .unwrap();
        println!("cargo:rustc-env={var}={version}");
        lists.push(list);
    }
    // As text they need less than half the room of a finished filter.
    let file = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("filters.lzms");
    std::fs::write(file, pack(lists.join("\0").as_bytes())).unwrap();
}
// The scripts for reading mode and translation are large as text and rarely needed.
#[cfg(windows)]
fn compile_scripts() {
    let mut all = String::new();
    for (i, group) in [
        &["assets/mozilla/Readability-readerable.js", "src/reader.js"][..],
        &["assets/mozilla/Readability.js"],
        &["assets/mozilla/bergamot-translator.js"],
        &["src/translate.js"],
    ].iter().enumerate() {
        if i > 0 {
            all.push('\0');
        }
        for file in *group {
            println!("cargo:rerun-if-changed={file}");
            all += &std::fs::read_to_string(file).unwrap();
            all.push('\n');
        }
    }
    let file = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("scripts.lzms");
    std::fs::write(file, pack(all.as_bytes())).unwrap();
}
#[cfg(windows)]
fn pack(data: &[u8]) -> Vec<u8> {
    use windows_sys::Win32::Storage::Compression::*;
    unsafe {
        let mut h = Default::default();
        assert!(CreateCompressor(COMPRESS_ALGORITHM_LZMS, std::ptr::null(), &mut h) != 0);
        // One block for all of it. The usual size cuts it into pieces that cannot share anything.
        let block = data.len().next_power_of_two().clamp(1 << 20, 1 << 26) as u32;
        assert!(SetCompressorInformation(h, COMPRESS_INFORMATION_CLASS_BLOCK_SIZE, (&raw const block).cast(), 4) != 0);
        let mut out = vec![0u8; data.len() + 65536];
        let mut size = 0;
        let ok = Compress(
            h,
            data.as_ptr().cast(),
            data.len(),
            out.as_mut_ptr().cast(),
            out.len(),
            &mut size,
        );
        CloseCompressor(h);
        assert!(ok != 0, "filter compression failed");
        out.truncate(size);
        out
    }
}
