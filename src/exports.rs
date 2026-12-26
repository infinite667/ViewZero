// Reads the password file that other browsers export.
use zeroize::Zeroize;
pub struct Login {
    pub site: String,
    pub user: String,
    pub pass: String,
}
impl Drop for Login {
    fn drop(&mut self) {
        self.pass.zeroize();
    }
}
// The columns differ between browsers, so their names decide. `site` turns an address into the
// site it belongs to, or refuses it.
pub fn table(text: &str, site: impl Fn(&str) -> Option<String>) -> Vec<Login> {
    let mut rows: Vec<Vec<String>> = vec![vec![String::new()]];
    let (mut quoted, mut chars) = (false, text.trim_start_matches('\u{feff}').chars().peekable());
    while let Some(c) = chars.next() {
        let row = rows.last_mut().unwrap();
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                row.last_mut().unwrap().push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            '\r' if !quoted => {}
            c => row.last_mut().unwrap().push(c),
        }
    }
    let find = |names: &[&str]| rows[0].iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
    let (Some(url), Some(pass)) = (find(&["url", "login_uri", "website", "origin"]), find(&["password", "login_password"])) else {
        return vec![];
    };
    let user = find(&["username", "login_username", "user", "email"]);
    let list = rows[1..]
        .iter()
        .filter_map(|r| {
            let site = site(r.get(url)?)?;
            let pass = r.get(pass).filter(|p| !p.is_empty())?.clone();
            let user = user.and_then(|u| r.get(u)).cloned().unwrap_or_default();
            Some(Login { site, user, pass })
        })
        .collect();
    rows.iter_mut().flatten().for_each(|s| s.zeroize());
    list
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::origin;
    #[test]
    fn reads_exports() {
        let chrome = "\u{feff}name,url,username,password,note\r\nA,https://a.example/login?x,me,\"p,\"\"1\"\"\",\r\nB,android://x,me,q,\r\nC,http://c.example/,me,q,\r\n";
        let l = table(chrome, origin);
        assert_eq!((l.len(), l[0].site.as_str(), l[0].pass.as_str()), (1, "https://a.example", "p,\"1\""));
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://b.example\",\"you\",\"two\nlines\",\"\"";
        let l = table(firefox, origin);
        assert_eq!((l[0].user.as_str(), l[0].pass.as_str()), ("you", "two\nlines"));
        assert!(table("nothing", origin).is_empty() && table("", origin).is_empty());
    }
}
