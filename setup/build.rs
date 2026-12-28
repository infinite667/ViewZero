// Packs the browser, the uninstaller and the torrent downloader into one block that Windows itself can unpack, then writes the icon and manifest resources.
use std::{env, fs, path::PathBuf};
use windows_sys::Win32::Storage::Compression::*;

fn pack(data: &[u8]) -> Vec<u8> {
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
        assert!(ok != 0, "payload compression failed");
        out.truncate(size);
        out
    }
}
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>"#;

#[path = "../packaging/version.rs"]
mod version;
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for v in ["VZ_APP", "VZ_REMOVER", "VZ_TORRENT"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    let mut block = vec![];
    if env::var_os("CARGO_FEATURE_REMOVER").is_none() {
        // Each entry is a 4-byte length followed by the file.
        for v in ["VZ_APP", "VZ_REMOVER", "VZ_TORRENT"] {
            let file = env::var(v).unwrap_or_else(|_| panic!("{v} must name a file"));
            println!("cargo:rerun-if-changed={file}");
            let data = fs::read(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
            block.extend((data.len() as u32).to_le_bytes());
            block.extend(data);
        }
        let mut notice = fs::read("../NOTICE.txt").unwrap();
        notice.extend(b"\n\n");
        notice.extend(fs::read("../torrent/LICENSES.txt").unwrap());
        println!("cargo:rerun-if-changed=../NOTICE.txt");
        println!("cargo:rerun-if-changed=../torrent/LICENSES.txt");
        block.extend((notice.len() as u32).to_le_bytes());
        block.extend(notice);
        block = pack(&block);
    }
    fs::write(out.join("payload.bin"), block).unwrap();

    println!("cargo:rerun-if-changed=../assets/viewzero.ico");
    println!("cargo:rerun-if-changed=../packaging/version.rs");
    println!("cargo:rerun-if-changed=../assets/dusk-small.jpg");
    let ico = fs::read("../assets/viewzero.ico").unwrap();
    let mut res = version::start();
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut group = ico[..6].to_vec();
    for i in 0..count as usize {
        let entry = &ico[6 + i * 16..22 + i * 16];
        let word = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        let id = i as u16 + 1;
        version::record(&mut res, 3, id, &ico[word(12)..word(12) + word(8)]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    version::record(&mut res, 14, 1, &group);
    let (file, about) = match env::var_os("CARGO_FEATURE_REMOVER") {
        Some(_) => ("Uninstall.exe", "ViewZero uninstaller"),
        None => ("ViewZero-Setup.exe", "ViewZero setup"),
    };
    version::record(&mut res, 16, 1, &version::details(file, about));
    version::record(&mut res, 24, 1, MANIFEST.as_bytes());
    let path = out.join("setup.res");
    fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg={}", path.display());
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    // These bring libraries of their own, which Windows would look for beside the setup first if
    // they were loaded before main() rules that out.
    for name in ["urlmon", "wintrust", "crypt32"] {
        println!("cargo:rustc-link-arg=/DELAYLOAD:{name}.dll");
    }
    println!("cargo:rustc-link-arg=delayimp.lib");
}
