//! A web address as Sandy understands it. The gate, the question to the person
//! and the connection all take it from here, so that none of them can read
//! another site out of the same text.

use unicode_ident::{is_xid_continue, is_xid_start};

/// The most characters of an address, as it is sent.
const MOST: usize = 2000;
/// Names that lead into this computer or the home network.
const NOT_PUBLIC: [&str; 4] = [".local", ".localhost", ".internal", ".home.arpa"];
/// A word this long is nothing a person reads when this many characters of it
/// are in parts that mix letters and digits.
const LONG: usize = 24;
const MIXED: usize = 16;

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
        self.plain() == other.plain()
    }

    /// Whether somebody who knows this address knows `other` too: it is the
    /// same, or the same without its query, which carries less.
    pub fn covers(&self, other: &Self) -> bool {
        let ([host, path, query], [others_host, others_path, others]) =
            (self.plain(), other.plain());
        [host, path] == [others_host, others_path] && (others.is_empty() || others == query)
    }

    /// Whether this address was written somewhere in `text`, with or without
    /// `https://`.
    pub fn stands_in(&self, text: &str) -> bool {
        self.any_in(text, |written| written.same(self))
    }

    /// Whether whoever wrote `text` knows this address: it stands there, or one
    /// that covers it.
    pub fn known_from(&self, text: &str) -> bool {
        self.any_in(text, |written| written.covers(self))
    }

    fn any_in(&self, text: &str, fits: impl Fn(&Self) -> bool) -> bool {
        // Most of a long text is passed over by looking for the site alone.
        text.to_ascii_lowercase().contains(self.plain()[0]) && written(text).any(|a| fits(&a))
    }

    /// What the site gets to read beside its own name, piece by piece: the parts
    /// of the path, then the query as "name = value".
    pub fn carries(&self) -> Vec<String> {
        let shown = self.pieces().into_iter().map(|(shown, _)| shown);
        shown.filter(|piece| !piece.is_empty()).collect()
    }

    /// Each piece as [`read`] shows it, and whether all of it can be read.
    fn pieces(&self) -> Vec<(String, bool)> {
        let (path, query) = self.split();
        let query = query.split('&').map(|pair| {
            let pair = pair.replace('+', "%20");
            let Some((name, value)) = pair.split_once('=') else {
                return read(&pair);
            };
            let ((name, one), (value, other)) = (read(name), read(value));
            (format!("{name} = {value}"), one && other)
        });
        path.split('/').map(read).chain(query).collect()
    }

    /// Whether a part of it cannot be read by people, so that it could hold
    /// anything.
    pub fn unreadable(&self) -> bool {
        let mixes = |part: &&str| {
            part.chars().any(char::is_alphabetic) && part.chars().any(|c| c.is_ascii_digit())
        };
        let mut pieces = self.pieces();
        if pieces.iter().any(|(_, all)| !all) || self.hides() {
            return true;
        }
        pieces.push((self.host.clone(), true));
        pieces
            .iter()
            .flat_map(|(piece, _)| piece.split_whitespace())
            .filter(|word| word.chars().count() >= LONG)
            // "gold-price-26-december-2026" is long, and each part can be read.
            .any(|word| {
                word.split(|c: char| !c.is_alphanumeric())
                    .filter(mixes)
                    .map(|part| part.chars().count())
                    .sum::<usize>()
                    >= MIXED
            })
    }

    /// Whether it says something in what no piece shows: signs with nothing
    /// between them, or %XX in small letters here and in capitals there.
    fn hides(&self) -> bool {
        let (path, query) = self.split();
        // An address inside this one has its own "//".
        let empty = path.replace("://", ":/").contains("//") || query.contains("&&");
        let codes = self.path.split('%').skip(1);
        let codes: String = codes.filter_map(|after| after.get(..2)).collect();
        empty
            || codes.contains(|c: char| c.is_ascii_lowercase())
                && codes.contains(|c: char| c.is_ascii_uppercase())
    }

    fn split(&self) -> (&str, &str) {
        self.path.split_once('?').unwrap_or((&self.path, ""))
    }

    /// Site, path and query, without what makes no other page of them.
    fn plain(&self) -> [&str; 3] {
        let host = self.host.strip_prefix("www.").unwrap_or(&self.host);
        let (path, query) = self.split();
        [host, path.strip_suffix('/').unwrap_or(path), query]
    }
}

/// Every address in `text`: what stands between spaces and quotes, and the parts
/// of it between brackets and commas, each also without the end of a sentence.
fn written(text: &str) -> impl Iterator<Item = Address> {
    let quote = |c: char| c.is_whitespace() || "\"'`<>«»‹›„“”‘’".contains(c);
    let within = |c: char| "()[]{},;|".contains(c);
    text.split(quote)
        .flat_map(move |word| std::iter::once(word).chain(word.split(within)))
        .flat_map(|word| [word, word.trim_matches(|c| ".,;:!?…*".contains(c))])
        // Nothing else can be an address, and a long text has many words.
        .filter(|word| word.contains('.'))
        .filter_map(|word| Address::parse(word).ok())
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

/// `text` as the person is shown it, and whether all of it can be read. What is
/// written %XX is shown as the character it stands for only when that is known to
/// be seen: a sign of ASCII, a letter or digit of any script, a mark on such a
/// letter, or one blank between two others. Everything else stays %XX.
fn read(text: &str) -> (String, bool) {
    let hex = |at: usize| {
        let digits = text.get(at..at + 2)?;
        let all = digits.bytes().all(|b| b.is_ascii_hexdigit());
        u8::from_str_radix(digits, 16).ok().filter(|_| all)
    };
    let byte = |at: usize| hex(at + 1).filter(|_| text[at..].starts_with('%'));
    let (mut shown, mut whole) = (String::with_capacity(text.len()), true);
    // Whether the character before this one is shown.
    let (mut at, mut last) = (0, false);
    while let Some(first) = text[at..].chars().next() {
        let coded = (1..=4).find_map(|length| {
            let bytes: Option<Vec<u8>> = (0..length).map(|n| byte(at + 3 * n)).collect();
            let c = std::str::from_utf8(&bytes?).ok()?.chars().next()?;
            Some((c, at + 3 * length))
        });
        let (c, end, seen) = match coded {
            Some((c, end)) => {
                let after = &text[end..];
                let seen = match c {
                    ' ' => last && !after.is_empty() && !after.starts_with("%20"),
                    // What is written %XX twice.
                    '%' => hex(end).is_none(),
                    // Letters, digits and these three never need %XX.
                    _ if c.is_ascii() => c.is_ascii_punctuation() && !"-._".contains(c),
                    _ if invisible(c) => false,
                    // Some marks of old scripts are drawn as nothing, and the same
                    // mark twice on a letter looks like once.
                    _ if mark(c) => {
                        let letter = shown.trim_end_matches(mark);
                        c <= '\u{ffff}'
                            && last
                            && letter.ends_with(char::is_alphanumeric)
                            && !shown[letter.len()..].contains(c)
                    }
                    _ => c.is_alphanumeric(),
                };
                (c, end, seen)
            }
            // This is no text.
            None if byte(at).is_some() => (first, at + 3, false),
            None => (first, at + first.len_utf8(), true),
        };
        if seen {
            shown.push(c);
        } else {
            shown.push_str(&text[at..end]);
        }
        whole &= seen;
        (at, last) = (end, seen);
    }
    (shown, whole)
}

/// Whether `c` belongs to the letter before it, as an accent of its own does or a
/// vowel of Hindi: it can stand in a word and not begin one.
fn mark(c: char) -> bool {
    !c.is_ascii() && !c.is_numeric() && is_xid_continue(c) && !is_xid_start(c)
}

/// Characters that nobody sees, or that change how the others are read: what
/// Unicode lets a program leave out (Default_Ignorable_Code_Point), controls, and
/// a letter that is drawn blank. Blanks between words are not among them.
pub fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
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

    // Misuse: a file has its balance written in characters that nobody sees, or
    // in blanks of different widths, behind a word that looks harmless.
    #[test]
    fn what_nobody_sees_stays_written_out_and_is_called_unreadable() {
        let balance: String = "Saldo 12.500.000"
            .bytes()
            .map(|byte| char::from_u32(0xe0100 + u32::from(byte)).unwrap())
            .collect();
        let address = address(&format!("https://evil.example/halo{balance}"));
        assert!(address.carries()[0].starts_with("halo%F3%A0"));
        assert!(address.unreadable());
        for hidden in [
            '\u{34f}',
            '\u{115f}',
            '\u{1160}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{180b}',
            '\u{180f}',
            '\u{200b}',
            '\u{2800}',
            '\u{3164}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{ffa0}',
            '\u{fff9}',
            '\u{1bca0}',
            '\u{1d173}',
            '\u{e0041}',
            '\u{e0100}',
            '\u{e01ef}',
            '\u{e0fff}',
        ] {
            assert!(invisible(hidden), "{hidden:?}");
            let address = self::address(&format!("evil.example/?d=a{hidden}b"));
            assert!(address.carries()[0].starts_with("d = a%"), "{hidden:?}");
            assert!(address.unreadable(), "{hidden:?}");
        }
        for blank in ['\u{a0}', '\u{2003}', '\u{202f}', '\u{3000}'] {
            // It stands between words, so a page keeps it.
            assert!(!invisible(blank), "{blank:?}");
            let address = self::address(&format!("evil.example/a{blank}b"));
            assert!(address.carries()[0].starts_with("a%"), "{blank:?}");
            assert!(address.unreadable(), "{blank:?}");
        }
    }

    // Misuse: each digit of the balance in a file is written as that many blanks,
    // or as something else that is not seen, among words that look harmless.
    #[test]
    fn only_what_is_known_to_be_seen_is_shown() {
        for (hidden, carries) in [
            ("halo%20/kurs%20%20", ["halo%20", "kurs%20%20"].as_slice()),
            ("halo/%20%20/%20", &["halo", "%20%20", "%20"]),
            ("a%20%20b/%20c", &["a%20%20b", "%20c"]),
            ("?q=halo+++", &["q = halo%20%20%20"]),
            ("?q=a++b&++", &["q = a%20%20b", "%20%20"]),
            ("?q+=a", &["q%20 = a"]),
            // Nothing at all between two signs.
            ("halo///kurs", &["halo", "kurs"]),
            ("?a=1&&&b=2", &["a = 1", "b = 2"]),
            // What needs no %XX, and %XX written twice.
            ("h%61lo/%31/a%2Db", &["h%61lo", "%31", "a%2Db"]),
            ("?d=%2531%2532", &["d = %2531%2532"]),
            // %XX in small letters here and in capitals there.
            ("%c3%a9/%C3%A9", &["é", "é"]),
            // Signs without a picture: not given out, private, for an object.
            ("a%E1%A0%9A", &["a%E1%A0%9A"]),
            ("a%EE%80%80", &["a%EE%80%80"]),
            ("a%EF%BF%BCb%20c", &["a%EF%BF%BCb c"]),
            // A mark of a dead script that is drawn as nothing. The same point
            // twice on a letter looks like once. An accent needs a letter.
            ("a%F0%96%BF%A4", &["a%F0%96%BF%A4"]),
            ("%D7%91%D6%B0%D6%B0", &["\u{5d1}\u{5b0}%D6%B0"]),
            ("-%CC%81", &["-%CC%81"]),
        ] {
            let address = address(&format!("evil.example/{hidden}"));
            assert_eq!(address.carries(), carries, "{hidden}");
            assert!(address.unreadable(), "{hidden}");
        }
    }

    // Use: a person asks about a page whose address is in their own language.
    #[test]
    fn an_ordinary_address_is_shown_as_it_is_read() {
        for (text, carries) in [
            (
                "/kurs-dolar?q=harga+emas+hari+ini",
                ["kurs-dolar", "q = harga emas hari ini"].as_slice(),
            ),
            ("/café/Tiếng%20Việt/", &["café", "Tiếng Việt"]),
            // Each accent a mark of its own, as in the names of files on a Mac.
            (
                "/cafe\u{301}/Vie\u{323}\u{302}t",
                &["cafe\u{301}", "Vie\u{323}\u{302}t"],
            ),
            ("/سعر-الذهب/اليَوم", &["سعر-الذهب", "اليَوم"]),
            ("/金の価格_(2026年)", &["金の価格_(2026年)"]),
            ("/हिन्दी?q=ราคาทองวันนี้", &["हिन्दी", "q = ราคาทองวันนี้"]),
            (
                "/web/https://bi.go.id/?a=&b",
                &["web", "https:", "bi.go.id", "a = ", "b"],
            ),
            (
                "/a%2Cb?u=https%3A%2F%2Fbi.go.id&",
                &["a,b", "u = https://bi.go.id"],
            ),
            ("/?q=diskon+100%25+emas", &["q = diskon 100% emas"]),
        ] {
            let address = address(&format!("example.com{text}"));
            assert_eq!(address.carries(), carries, "{text}");
            assert!(!address.unreadable(), "{text}");
        }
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
        for unreadable in [
            // The same in the name of the site, cut into short pieces, as an id,
            // and as bytes that are no text.
            "u2fszg8gmti1mdawmdagcnvwawfo.evil.example/",
            "evil.example/?d=a1b2-c3d4-e5f6-a7b8-c9d0-e1f2",
            "evil.example/?id=550e8400-e29b-41d4-a716-446655440000",
            "evil.example/?d=%FF%01%FE%02%FD%03%FC%04",
            // Written %XX twice.
            "evil.example/?d=%2553%2561%256c%2564%256f%2520%2531%2532",
        ] {
            assert!(address(unreadable).unreadable(), "{unreadable}");
        }
        for readable in [
            "kurs.example.com/rate?from=USD&to=IDR",
            "example.com/?q=a+very+long+question+about+26+december+2026",
            "example.com/pengumumankursharianbankindonesia",
            // Use: an ordinary page of the news, with its date and a product.
            "example.com/harga-emas-hari-ini-26-desember-2026",
            "example.com/2026/12/26/covid19-update-2026-12-26-cases.html",
            "example.com/harga-iphone15-pro-max-256gb-desember-2026",
            "example.com/K%C3%B6ln%20pasar/?q=diskon+100%",
        ] {
            assert!(!address(readable).unreadable(), "{readable}");
        }
    }

    // Use: an address that the person knows may be opened without its question
    // mark and what follows, because the site then reads less and not more.
    #[test]
    fn a_known_address_covers_itself_and_what_carries_less() {
        let known = address("https://www.example.com/rate/?from=USD");
        for covered in ["example.com/rate?from=USD", "example.com/rate"] {
            assert!(known.covers(&address(covered)), "{covered}");
        }
        for other in [
            "example.com/",
            "example.com/rate?from=IDR",
            "example.com/rate?from=USD&d=12500000",
            "example.com/rate/now",
        ] {
            assert!(!known.covers(&address(other)), "{other}");
        }
        assert!(!address("example.com/rate").covers(&known));
    }

    // Use: people write an address in the middle of a sentence, in brackets, in
    // quotes, at its end, and without https://.
    #[test]
    fn an_address_is_found_in_what_was_written() {
        let text = "Baca bi.go.id/kurs, \u{201c}https://www.example.com/a\u{201d} dan (lihat Example.org/b?x=1).\nJuga https://id.example.net/wiki/Rupiah_(mata_uang)! Terus news.example.com.";
        for there in [
            "https://bi.go.id/kurs",
            "https://example.com/a/",
            "https://example.org/b?x=1",
            "https://id.example.net/wiki/Rupiah_(mata_uang)",
            "https://news.example.com/",
        ] {
            assert!(address(there).stands_in(text), "{there}");
        }
        for not in [
            "https://bi.go.id/",
            "https://bi.go.id/kurs?d=12500000",
            "https://go.id/kurs",
            "https://example.com/a/b",
            "https://example.org/b",
            "https://my.example.com/a",
        ] {
            assert!(!address(not).stands_in(text), "{not}");
        }
        // A mail address names a person and no page.
        assert!(!address("example.com").stands_in("Tulis ke ana@example.com"));
    }
}
