// Which part of a host name one owner registers: "shop.co.uk" in "www.shop.co.uk". The ad filter
// asks for this. The list has one entry on each line, in the order of its bytes, so it is searched
// where it is and takes no memory of its own.
use adblock::url_parser::{set_domain_resolver, ResolvesDomain};
const LIST: &str = include_str!("../assets/suffixes.txt");
// The few entries with a sign, "!" or "*.", come first. This is where the plain names begin.
const NAMES: usize = {
    let list = LIST.as_bytes();
    let mut i = 0;
    while matches!(list[i], b'!' | b'*') {
        while list[i] != b'\n' {
            i += 1;
        }
        i += 1;
    }
    i
};

fn listed(sign: &str, name: &str) -> bool {
    let list = LIST.as_bytes();
    let (mut from, mut to) = if sign.is_empty() { (NAMES, list.len()) } else { (0, NAMES - 1) };
    while from < to {
        let middle = (from + to) / 2;
        let start = list[from..middle].iter().rposition(|b| *b == b'\n').map_or(from, |i| from + i + 1);
        let end = list[middle..].iter().position(|b| *b == b'\n').map_or(list.len(), |i| middle + i);
        match list[start..end].iter().cmp(sign.as_bytes().iter().chain(name.as_bytes())) {
            std::cmp::Ordering::Equal => return true,
            std::cmp::Ordering::Less => from = end + 1,
            std::cmp::Ordering::Greater => to = start,
        }
    }
    false
}
// Where the ending begins that many owners share, such as "co.uk".
fn ending(host: &str) -> usize {
    let mut at = 0;
    loop {
        let name = &host[at..];
        let next = name.find('.').map(|i| at + i + 1);
        if let Some(next) = next.filter(|_| listed("!", name)) {
            return next;
        }
        if next.is_none() || listed("", name) || listed("*.", &host[next.unwrap_or(at)..]) {
            return at;
        }
        at = next.unwrap_or(at);
    }
}
pub fn owned(host: &str) -> usize {
    let host = host.strip_suffix('.').unwrap_or(host);
    let whole = host.is_empty() || host.starts_with(['.', '[']) || host.contains("..");
    // The last part of a name is never a number, but that of an address is.
    if whole || host.rsplit('.').next().is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return 0;
    }
    match ending(host) {
        0 => 0,
        at => host[..at - 1].rfind('.').map_or(0, |i| i + 1),
    }
}
struct Suffixes;
impl ResolvesDomain for Suffixes {
    fn get_host_domain(&self, host: &str) -> (usize, usize) {
        (owned(host), host.len())
    }
    fn is_public_suffix(&self, name: &str) -> bool {
        !name.is_empty() && ending(name) == 0
    }
}
// Before the first use of the filter. Another time changes nothing.
pub fn ready() {
    let _ = set_domain_resolver(Box::new(Suffixes));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_owner() {
        let part = |host: &'static str| &host[owned(host)..];
        assert_eq!(part("www.shop.co.uk"), "shop.co.uk");
        assert_eq!(part("a.b.example.com"), "example.com");
        assert_eq!(part("me.github.io"), "me.github.io");
        assert_eq!(part("x.me.github.io"), "me.github.io");
        // Every name below .ck is shared, except for this one.
        assert_eq!(part("a.b.c.ck"), "b.c.ck");
        assert_eq!(part("a.www.ck"), "www.ck");
        assert_eq!(part("a.b.xn--p1ai"), "b.xn--p1ai");
        assert_eq!(part("www.example.com."), "example.com.");
        assert_eq!(part("a.b.unknown-ending"), "b.unknown-ending");
        for whole in ["192.168.1.1", "localhost", "co.uk", "", "[::1]"] {
            assert_eq!(part(whole), whole);
        }
        assert!(Suffixes.is_public_suffix("co.uk") && !Suffixes.is_public_suffix("shop.co.uk"));
    }
    #[test]
    fn list_order() {
        let list: Vec<_> = LIST.lines().collect();
        assert!(list.len() > 9000 && list.windows(2).all(|w| w[0] < w[1]) && LIST.is_ascii());
        assert!(list.iter().all(|l| ["!", "*."].iter().find_map(|s| Some(listed(s, l.strip_prefix(s)?))).unwrap_or_else(|| listed("", l))));
    }
}
