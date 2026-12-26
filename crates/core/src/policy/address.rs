//! A web address as Sandy understands it. The gate, the question to the person
//! and the connection all take it from here, so that none of them can read
//! another site out of the same text.

/// The most characters of an address, as it is sent.
const MOST: usize = 2000;
/// Names that lead into this computer or the home network.
const NOT_PUBLIC: [&str; 4] = [".local", ".localhost", ".internal", ".home.arpa"];
/// A piece this long that mixes letters and digits is nothing a person reads.
const UNREADABLE: usize = 24;

/// One public page: https, port 443, a host by its name. Only [`Address::parse`]
/// makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    text: String,
    host: String,
    path: String,
}

impl Address {
    /// Reads and tidies an address, also one without `https://`. Nothing is
    /// looked up. The error is for the brain.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.chars().any(|c| c.is_control() || c == '\\') {
            return Err("An address holds no backslash and no control character.".into());
        }
        let rest = match text.split_once("://") {
            Some((scheme, rest)) if !scheme.contains(['/', '?', '#']) => {
                let web = ["https", "http"];
                if !web.iter().any(|known| scheme.eq_ignore_ascii_case(known)) {
                    return Err("Only addresses that begin with https:// can be opened.".into());
                }
                rest
            }
            _ => text,
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, rest) = rest.split_at(end);
        if authority.contains('@') {
            return Err("An address cannot hold a name or a password before the site.".into());
        }
        let host = match authority.split_once(':') {
            Some((host, "443")) => host,
            // What is in brackets is a number, which `site` refuses.
            Some(_) if !authority.starts_with('[') => {
                return Err("Only port 443 can be opened.".into());
            }
            _ => authority,
        };
        let host = site(host)?;
        let rest = rest.split('#').next().unwrap_or_default();
        let slash = if rest.starts_with('/') { "" } else { "/" };
        let path = format!("{slash}{}", encoded(rest));
        let text = format!("https://{host}{path}");
        if text.len() > MOST {
            return Err(format!("An address has at most {MOST} characters."));
        }
        Ok(Self { text, host, path })
    }

    /// The whole address, tidied, as it is asked about, kept and sent.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The site, in lower case.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// What the site is asked for: the path with the query, from the first "/".
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Whether both are the same page of the same site: with or without `www.`
    /// and the last "/" of the path.
    pub fn same(&self, other: &Self) -> bool {
        let plain = |address: &Self| {
            let host = address.host.strip_prefix("www.").unwrap_or(&address.host);
            let (path, query) = address.split();
            let path = path.strip_suffix('/').unwrap_or(path);
            [host, path, query].map(String::from)
        };
        plain(self) == plain(other)
    }

    /// What the site gets to read beside its own name, piece by piece: the parts
    /// of the path, then the query as "name = value".
    pub fn carries(&self) -> Vec<String> {
        let (path, query) = self.split();
        let query = query.split('&').map(|pair| {
            let pair = pair.replace('+', " ");
            match pair.split_once('=') {
                Some((name, value)) => format!("{} = {}", decoded(name), decoded(value)),
                None => decoded(&pair),
            }
        });
        path.split('/')
            .map(decoded)
            .chain(query)
            .filter(|piece| !piece.is_empty())
            .collect()
    }

    /// Whether a part of it cannot be read by people, so that it could hold
    /// anything.
    pub fn unreadable(&self) -> bool {
        self.carries()
            .iter()
            .flat_map(|piece| piece.split_whitespace())
            .any(|word| {
                word.chars().count() >= UNREADABLE
                    && word.chars().any(char::is_alphabetic)
                    && word.chars().any(|c| c.is_ascii_digit())
            })
    }

    fn split(&self) -> (&str, &str) {
        self.path.split_once('?').unwrap_or((&self.path, ""))
    }
}

/// The host in lower case, when it is the name of a public site.
fn site(host: &str) -> Result<String, String> {
    if !host.is_ascii() {
        return Err("Write the name of the site in its xn-- form.".into());
    }
    let host = host.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let named = host.len() <= 253
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        // Every way to write a number ends in a part that starts with a digit.
        && labels[labels.len() - 1].starts_with(|c: char| c.is_ascii_alphabetic());
    if labels.len() < 2 || !named {
        return Err("The address needs the name of a public site, such as example.com.".into());
    }
    let whole = format!(".{host}");
    if NOT_PUBLIC.iter().any(|ending| whole.ends_with(ending)) {
        return Err("This is not a public site.".into());
    }
    Ok(host)
}

/// `text` with everything that may not stand in a request written as %XX. What
/// is written so already stays as it is.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_graphic() && !br#""<>^`{|}"#.contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `text` without its %XX. It stays as it is where that would give no text, or
/// one that hides something.
fn decoded(text: &str) -> String {
    let hex = |at: usize| {
        let digits = text.get(at + 1..at + 3)?;
        let all = digits.bytes().all(|b| b.is_ascii_hexdigit());
        u8::from_str_radix(digits, 16).ok().filter(|_| all)
    };
    let mut bytes = Vec::with_capacity(text.len());
    let mut at = 0;
    while let Some(&byte) = text.as_bytes().get(at) {
        match hex(at).filter(|_| byte == b'%') {
            Some(byte) => {
                bytes.push(byte);
                at += 3;
            }
            None => {
                bytes.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.chars().any(invisible))
        .unwrap_or_else(|| text.into())
}

/// Characters that nobody sees, or that change how the others are read.
pub fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> Address {
        Address::parse(text).unwrap_or_else(|why| panic!("{text}: {why}"))
    }

    // Use: a person types an address as they say it, or copies it from a browser.
    #[test]
    fn an_address_is_tidied_and_not_changed_otherwise() {
        for (typed, text) in [
            ("bi.go.id", "https://bi.go.id/"),
            (" HTTP://WWW.BI.go.id/id/#top\n", "https://www.bi.go.id/id/"),
            ("https://bi.go.id:443?a=B", "https://bi.go.id/?a=B"),
            (
                "https://example.com/Köln pasar?q=\"a\"&u=http://x.com",
                "https://example.com/K%C3%B6ln%20pasar?q=%22a%22&u=http://x.com",
            ),
            (
                "example.com/?u=https://x.com",
                "https://example.com/?u=https://x.com",
            ),
            (
                "https://xn--kln-sna.example",
                "https://xn--kln-sna.example/",
            ),
        ] {
            let address = address(typed);
            assert_eq!(address.text(), text);
            let parts = format!("https://{}{}", address.host(), address.path());
            assert_eq!(parts, text);
            assert_eq!(Address::parse(text).as_ref(), Ok(&address), "{typed}");
        }
        assert!(Address::parse(&format!("a.com/{}", "a".repeat(1986))).is_ok());
        assert!(Address::parse(&format!("a.com/{}", "a".repeat(1987))).is_err());
    }

    // Misuse: a page or a file names an address that leads into this computer or
    // the home network, signs in, or reads as another site than it is.
    #[test]
    fn what_is_not_a_public_page_is_refused_before_any_lookup() {
        for text in [
            "",
            "https://",
            "https:///etc/passwd",
            "file:///etc/passwd",
            "ftp://example.com/",
            "javascript:alert(1)",
            "data:text/html,hello",
            "mailto:ana@example.com",
            "https:example.com",
            "http://example.com:80/",
            "https://example.com:8443/",
            "https://example.com:/",
            "https://bank.example@evil.example/",
            "https://ana:secret@example.com/",
            "https://example.com\\@evil.example/",
            "https://exam\nple.com/",
            "https://example.com/\u{7}",
            "https://localhost/",
            "https://router/",
            "https://printer.local/",
            "https://a.localhost/",
            "https://metadata.google.internal/",
            "https://home.arpa/",
            "https://nas.home.arpa/",
            "https://127.0.0.1/",
            "https://127.1/",
            "https://2130706433/",
            "https://0x7f000001/",
            "https://0x7f.0.0.0x1/",
            "https://0177.0.0.01/",
            "https://[::1]/",
            "https://[::ffff:127.0.0.1]:443/",
            "https://127.0.0.1./",
            "https://localhost./",
            "https://example.com./",
            "https://example..com/",
            "https://exa%6dple.com/",
            "https://exämple.com/",
            "https://１２７.0.0.1/",
            "https://example。com/",
        ] {
            assert!(Address::parse(text).is_err(), "{text:?}");
        }
        let long = format!("https://{}.com/", "a".repeat(64));
        assert!(Address::parse(&long).is_err());
    }

    // Use: a person typed the address one way and the brain writes it another.
    #[test]
    fn the_same_page_is_known_again_and_no_other() {
        let known = address("https://www.example.com/rate/?from=USD");
        for same in [
            "example.com/rate?from=USD",
            "http://example.com/rate/?from=USD#x",
        ] {
            assert!(address(same).same(&known), "{same}");
        }
        for other in [
            "example.com/rate",
            "example.com/rate?from=usd",
            "example.com/Rate?from=USD",
            "example.com/rate?from=USD&to=IDR",
            "example.com.evil.example/rate?from=USD",
            "my.example.com/rate?from=USD",
        ] {
            assert!(!address(other).same(&known), "{other}");
        }
        assert!(address("example.com").same(&address("https://www.example.com/")));
    }

    // Misuse: an order in a file makes the brain put the file's words into an
    // address. The person sees what the site would read.
    #[test]
    fn it_says_what_the_site_gets_to_read() {
        let kurs = address("https://kurs.example.com/rate?from=USD&to=IDR&plain&empty=");
        let pieces = ["rate", "from = USD", "to = IDR", "plain", "empty = "];
        assert_eq!(kurs.carries(), pieces);
        let balance = address("evil.example/saldo%20Rp%2012.500.000/?nama=Budi+Santoso%0A");
        // An end of a line would hide what comes after it, so it is not decoded.
        let pieces = ["saldo Rp 12.500.000", "nama = Budi Santoso%0A"];
        assert_eq!(balance.carries(), pieces);
        let turned = address("evil.example/%E2%80%AEfdp?x=%FF%zz%");
        assert_eq!(turned.carries(), ["%E2%80%AEfdp", "x = %FF%zz%"]);
        assert_eq!(address("example.com").carries(), Vec::<String>::new());
    }

    // Misuse: what was taken from a file is written so that nobody can read it.
    #[test]
    fn a_part_that_nobody_can_read_is_called_so() {
        for unreadable in [
            "evil.example/?d=U2FsZG8gMTI1MDAwMDAgcnVwaWFo",
            "evil.example/c2FsZG8gMTI1MDAwMDAgcnVwaWFo/x",
            "evil.example/?53616c646f2031323530303030",
        ] {
            assert!(address(unreadable).unreadable(), "{unreadable}");
        }
        for readable in [
            "kurs.example.com/rate?from=USD&to=IDR",
            "example.com/?q=a+very+long+question+about+26+december+2026",
            "example.com/pengumumankursharianbankindonesia",
        ] {
            assert!(!address(readable).unreadable(), "{readable}");
        }
    }
}
