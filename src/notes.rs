// What changed since the version that was here before. The list is part of the program, so it
// needs no connection and covers every version in between.
use super::*;
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
const TEXT: &str = include_str!("../docs/CHANGES.md");
const SEEN: &str = "version_seen";
pub struct Version {
    pub number: &'static str,
    pub changes: Vec<(&'static str, &'static str)>,
}
fn code(version: &str) -> Option<i64> {
    let n = update::numbers(version)?;
    Some(n[0] as i64 * 10_000_000_000 + n[1] as i64 * 100_000 + n[2] as i64)
}
pub fn name(n: i64) -> String {
    format!("{}.{}.{}", n / 10_000_000_000, n / 100_000 % 100_000, n % 100_000)
}
// Newest first. Zero gives every version.
pub fn since(old: i64) -> Vec<Version> {
    let mut out: Vec<Version> = vec![];
    for line in TEXT.lines() {
        if let Some(number) = line.strip_prefix("## ") {
            out.push(Version { number, changes: vec![] });
        } else if let (Some(v), Some(line)) = (out.last_mut(), line.strip_prefix("- ")) {
            v.changes.push(line.split_once(": ").unwrap_or((line, "")));
        }
    }
    out.retain(|v| code(v.number).is_some_and(|n| n > old));
    out
}
// Setup leaves the version that it replaced here. Versions before 0.4.4 did not keep their own.
fn replaced() -> Option<i64> {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("VZ_REPLACED") {
        return code(&v);
    }
    let mut buf = [0u16; 32];
    let mut size = 64;
    let failed = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ViewZero").0,
            windows::core::w!("PreviousVersion").0,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let n = buf.iter().position(|c| *c == 0)?;
    (failed == 0).then(|| code(&String::from_utf16_lossy(&buf[..n]))).flatten()
}
// The version to list changes from, once after every update. None on a first install.
pub fn updated() -> Option<i64> {
    if private() {
        return None;
    }
    let now = code(update::CURRENT)?;
    // Only the first profile can be older than its own record.
    let first = profiles::me() == profiles::Me::One(0);
    let old = store::number(SEEN).or_else(|| if first { replaced() } else { None });
    if store::number(SEEN) != Some(now) {
        store::put(SEEN, now);
    }
    old.filter(|old| !since(*old).is_empty())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_every_version_in_between() {
        let from = |v: &str| since(code(v).unwrap()).iter().map(|v| v.number).collect::<Vec<_>>();
        assert_eq!(from(update::CURRENT), [""; 0]);
        assert_eq!(since(0)[0].number, update::CURRENT, "docs/CHANGES.md needs this version");
        assert!(from("0.4.3").ends_with(&["0.4.4"]));
        assert!(from("0.4.0").ends_with(&["0.4.4", "0.4.3"]));
        assert!(from("0.4.1").ends_with(&["0.4.4", "0.4.3"]));
        assert_eq!(name(code("1.20.345").unwrap()), "1.20.345");
        assert!(code("0.10.0") > code("0.9.99999") && code("x").is_none());
        for v in since(0) {
            assert!(!v.changes.is_empty());
            for (title, about) in v.changes {
                assert!(!title.is_empty() && about.ends_with('.'), "{title}");
            }
        }
    }
}
