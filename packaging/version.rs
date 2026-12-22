// Shared by the three Windows build scripts: resource records, and the details that Windows
// shows under Properties, Details.
pub fn record(file: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(32u32.to_le_bytes());
    for word in [0xffff, kind, 0xffff, id, 0, 0, 0x1030, 0, 0, 0, 0, 0] {
        file.extend(word.to_le_bytes());
    }
    file.extend(data);
    pad(file);
}
// Every resource file starts with this empty record.
pub fn start() -> Vec<u8> {
    let mut res = vec![];
    record(&mut res, 0, 0, &[]);
    res[20] = 0;
    res[21] = 0;
    res
}
fn pad(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}
fn text(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect()
}
fn node(key: &str, value: &[u8], is_text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let size = if is_text { value.len() / 2 } else { value.len() } as u16;
    let mut v = vec![0, 0];
    v.extend(size.to_le_bytes());
    v.extend((is_text as u16).to_le_bytes());
    v.extend(text(key));
    pad(&mut v);
    v.extend(value);
    for c in children {
        pad(&mut v);
        v.extend(c);
    }
    let n = v.len() as u16;
    v[..2].copy_from_slice(&n.to_le_bytes());
    v
}
pub fn details(file: &str, description: &str) -> Vec<u8> {
    println!("cargo:rerun-if-changed=build.rs");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut n = version.split('.').map(|p| p.parse::<u32>().unwrap());
    let (a, b, c) = (n.next().unwrap(), n.next().unwrap(), n.next().unwrap());
    let (high, low) = (a << 16 | b, c << 16);
    let mut fixed = vec![];
    for w in [0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0] {
        fixed.extend(u32::to_le_bytes(w));
    }
    let strings: Vec<_> = [
        ("CompanyName", "Murat Mehmeti"),
        ("FileDescription", description),
        ("FileVersion", &version),
        ("InternalName", file),
        ("LegalCopyright", "Copyright (c) 2026 Murat Mehmeti"),
        ("OriginalFilename", file),
        ("ProductName", "ViewZero"),
        ("ProductVersion", &version),
    ]
    .iter()
    .map(|(k, v)| node(k, &text(v), true, &[]))
    .collect();
    let table = node("StringFileInfo", &[], true, &[node("040904b0", &[], true, &strings)]);
    let language = node("Translation", &[9, 4, 0xb0, 4], false, &[]);
    node("VS_VERSION_INFO", &fixed, false, &[table, node("VarFileInfo", &[], true, &[language])])
}
