//! The words of web pages and of the zipped office formats. Pure Rust, so it
//! also works where there is no macOS helper.
//!
//! The check of a made office file is a second line of defence beside the
//! quarantine mark on what is saved, not a guarantee, and no further rounds of
//! closing it are planned.
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, NamespaceResolver, ResolveResult};
use quick_xml::{NsReader, XmlVersion};
use sandy_core::ports::Cancellation;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::Path;
use zip::ZipArchive;

/// The most one part of a document may unpack to, and the most text one document
/// may hold.
const PART: u64 = 30_000_000;
/// The most all parts that are looked at may unpack to together, a part that is
/// listed twice counted twice.
const ALL: u64 = 200_000_000;
const TOO_MUCH: &str = "It holds too much to be read.";
type Archive = ZipArchive<File>;

/// One document being read: what is still allowed of it.
struct Doc<'a> {
    zip: Archive,
    left: u64,
    stop: &'a dyn Cancellation,
    /// Whether each sheet and slide begins with its name. Without, it begins
    /// with a form feed, which no text of an office file may hold.
    names: bool,
}

/// The words found so far. It takes no more than a document may hold.
#[derive(Default)]
struct Words {
    all: String,
    over: bool,
}

impl Words {
    fn push_str(&mut self, text: &str) {
        self.over |= self.all.len() + text.len() > PART as usize;
        if !self.over {
            self.all.push_str(text);
        }
    }
    fn push(&mut self, c: char) {
        self.push_str(c.encode_utf8(&mut [0; 4]));
    }
    fn room(&self) -> Result<(), String> {
        if self.over {
            Err(TOO_MUCH.into())
        } else {
            Ok(())
        }
    }
}

/// The namespaces that make an attribute name a part by its relationship.
const RELATIONAL: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://purl.oclc.org/ooxml/officeDocument/relationships",
];

/// One attribute as written. None is dropped for another of the same name.
struct Attribute {
    /// The name without its prefix, except `r:id`, which is another thing than
    /// `id`.
    name: String,
    value: String,
    /// Its namespace is the one of relationships, or cannot be told.
    relational: bool,
}

#[derive(Default)]
struct Attributes {
    all: Vec<Attribute>,
    /// Two have the same name, so another program could take the other one.
    twice: bool,
    /// One cannot be read, so it cannot be judged.
    broken: bool,
}

impl Attributes {
    fn get(&self, name: &str) -> Option<&String> {
        self.all.iter().find(|a| a.name == name).map(|a| &a.value)
    }
}

fn attributes(element: &BytesStart, spaces: &NamespaceResolver) -> Attributes {
    let mut found = Attributes::default();
    let mut names = HashSet::new();
    for attribute in element.attributes() {
        let Ok(a) = attribute else {
            found.broken = true;
            continue;
        };
        let key = a.key.as_ref();
        // Names of namespaces are no attributes of the element.
        if key == "xmlns" || key.starts_with("xmlns:") {
            continue;
        }
        let relational = key.starts_with("r:")
            || match spaces.resolve_attribute(a.key).0 {
                // A name written with `&` is not compared as written.
                ResolveResult::Bound(Namespace(space)) => {
                    space.contains('&') || RELATIONAL.contains(&space)
                }
                ResolveResult::Unbound => false,
                ResolveResult::Unknown(_) => true,
            };
        let name = if key == "r:id" {
            key
        } else {
            a.key.local_name().into_inner()
        };
        let value = a.normalized_value(XmlVersion::Implicit1_0);
        found.broken |= value.is_err();
        found.twice |= !names.insert(name.to_string());
        found.all.push(Attribute {
            name: name.to_string(),
            value: value.unwrap_or_default().into_owned(),
            relational,
        });
    }
    found
}

enum Node<'a> {
    Start(&'a str, &'a Attributes),
    End(&'a str),
    Text(&'a str),
}

pub(super) fn archive(path: &Path) -> Result<Archive, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    ZipArchive::new(file).map_err(|_| "It is not a readable zip container.".to_string())
}

fn part(doc: &mut Doc, name: &str) -> Result<String, String> {
    let entry = doc
        .zip
        .by_name(name)
        .map_err(|_| format!("The part {name} is missing."))?;
    let mut bytes = Vec::new();
    entry
        .take(PART.min(doc.left) + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| format!("The part {name} cannot be read."))?;
    let size = bytes.len() as u64;
    if size > PART.min(doc.left) {
        return Err(TOO_MUCH.into());
    }
    doc.left -= size;
    String::from_utf8(bytes).map_err(|_| format!("The part {name} cannot be read."))
}

/// Visits every element and text. Element names lose their prefix.
fn walk(xml: &str, stop: &dyn Cancellation, mut visit: impl FnMut(Node)) -> Result<(), String> {
    let mut reader = NsReader::from_str(xml);
    let bad = |_| "Its XML is damaged.".to_string();
    let mut open = 0usize;
    let element = |e: &BytesStart, spaces: &NamespaceResolver, visit: &mut dyn FnMut(Node)| {
        visit(Node::Start(
            e.local_name().into_inner(),
            &attributes(e, spaces),
        ));
    };
    for number in 0u64.. {
        if number.is_multiple_of(10_000) && stop.cancelled() {
            return Err("Stopped.".into());
        }
        match reader.read_event().map_err(bad)? {
            Event::Start(e) => {
                open += 1;
                element(&e, reader.resolver(), &mut visit);
            }
            Event::Empty(e) => {
                element(&e, reader.resolver(), &mut visit);
                visit(Node::End(e.local_name().into_inner()));
            }
            Event::End(e) => {
                open = open.saturating_sub(1);
                visit(Node::End(e.local_name().into_inner()));
            }
            Event::Text(t) => visit(Node::Text(&t.xml_content(XmlVersion::Implicit1_0))),
            Event::CData(t) => visit(Node::Text(&t.xml_content(XmlVersion::Implicit1_0))),
            Event::GeneralRef(r) => {
                let name = r.xml_content(XmlVersion::Implicit1_0);
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    visit(Node::Text(&c.to_string()));
                } else if let Some(text) = quick_xml::escape::resolve_predefined_entity(&name) {
                    visit(Node::Text(text));
                }
            }
            Event::Eof if open == 0 => return Ok(()),
            Event::Eof => return Err("Its XML is cut off.".into()),
            // Office files have neither: with them the text read here would not
            // be the text another program reads.
            Event::DocType(_) => return Err("Its XML declares a document type.".into()),
            Event::Decl(d) => {
                if let Some(Ok(encoding)) = d.encoding()
                    && !["utf-8", "us-ascii", "ascii"]
                        .iter()
                        .any(|known| encoding.eq_ignore_ascii_case(known))
                {
                    return Err("Its XML is not written in UTF-8.".into());
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Text of a Word file or of one slide. `t` holds the words in both.
fn flowing(xml: &str, stop: &dyn Cancellation, out: &mut Words) -> Result<(), String> {
    let (mut inside, mut cells, mut again) = (false, 0, 0);
    walk(xml, stop, |node| match node {
        // A text box is saved a second time, for older programs.
        Node::Start("Fallback", _) => again += 1,
        Node::End("Fallback") => again -= 1,
        _ if again > 0 => {}
        Node::Start("t", _) => inside = true,
        Node::Start("tab", _) => out.push('\t'),
        Node::Start("br", _) => out.push('\n'),
        Node::Start("tc", _) => cells += 1,
        Node::End("t") => inside = false,
        // A paragraph inside a table cell must not break the row.
        Node::End("p") => out.push(if cells > 0 { ' ' } else { '\n' }),
        Node::End("tc") => {
            cells -= 1;
            out.push('\t');
        }
        Node::End("tr") => out.push('\n'),
        Node::Text(text) if inside => out.push_str(text),
        _ => {}
    })?;
    out.room()
}

fn word(doc: &mut Doc) -> Result<String, String> {
    let mut names: Vec<String> = doc
        .zip
        .file_names()
        .flatten()
        .filter(|n| n.starts_with("word/header") || n.starts_with("word/footer"))
        .filter(|n| n.ends_with(".xml"))
        .map(String::from)
        .collect();
    names.sort_by_key(|n| (n.starts_with("word/footer"), n.clone()));
    let body = names.partition_point(|n| n.starts_with("word/header"));
    names.insert(body, "word/document.xml".into());
    let mut out = Words::default();
    for name in names {
        flowing(&part(doc, &name)?, doc.stop, &mut out)?;
    }
    Ok(out.all)
}

/// The sheets or slides in the order the main part lists them, with their names.
fn listed(doc: &mut Doc, main: &str, element: &str) -> Result<Vec<(String, String)>, String> {
    let (folder, file) = main.split_once('/').unwrap_or_default();
    let mut targets = HashMap::new();
    walk(
        &part(doc, &format!("{folder}/_rels/{file}.rels"))?,
        doc.stop,
        |node| {
            if let Node::Start("Relationship", a) = node
                && let (Some(id), Some(target)) = (a.get("Id"), a.get("Target"))
            {
                let target = match target.strip_prefix('/') {
                    Some(whole) => whole.to_string(),
                    None => format!("{folder}/{target}"),
                };
                targets.insert(id.clone(), target);
            }
        },
    )?;
    let mut parts = Vec::new();
    walk(&part(doc, main)?, doc.stop, |node| {
        if let Node::Start(found, a) = node
            && found == element
            && let Some(target) = a.get("r:id").and_then(|id| targets.get(id))
        {
            parts.push((a.get("name").cloned().unwrap_or_default(), target.clone()));
        }
    })?;
    Ok(parts)
}

fn slides(doc: &mut Doc) -> Result<String, String> {
    let mut out = Words::default();
    for (number, (_, name)) in listed(doc, "ppt/presentation.xml", "sldId")?
        .into_iter()
        .enumerate()
    {
        out.push_str(&match doc.names {
            true => format!("[slide {}]\n", number + 1),
            false => "\u{c}\n".into(),
        });
        flowing(&part(doc, &name)?, doc.stop, &mut out)?;
    }
    Ok(out.all)
}

/// Which cell styles show a number as a date.
fn date_styles(doc: &mut Doc) -> Vec<bool> {
    let Ok(xml) = part(doc, "xl/styles.xml") else {
        return Vec::new();
    };
    let mut codes: HashMap<u32, bool> = (14..=22).chain(45..=47).map(|i| (i, true)).collect();
    let (mut styles, mut cells) = (Vec::new(), false);
    let _ = walk(&xml, doc.stop, |node| match node {
        Node::Start("numFmt", a) => {
            let code = a.get("formatCode").map_or("", |c| c);
            // Letters in quotes or brackets are words and colours, not a date.
            let mut quoted = false;
            let date = code.chars().any(|c| {
                if matches!(c, '"' | '[' | ']') {
                    quoted = c == '[' || (c == '"' && !quoted);
                    return false;
                }
                !quoted && matches!(c.to_ascii_lowercase(), 'y' | 'd' | 'm')
            });
            if let Some(id) = a.get("numFmtId").and_then(|v| v.parse().ok()) {
                codes.insert(id, date);
            }
        }
        Node::Start("cellXfs", _) => cells = true,
        Node::End("cellXfs") => cells = false,
        Node::Start("xf", a) if cells => {
            let id = a.get("numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0);
            styles.push(codes.get(&id).copied().unwrap_or(false));
        }
        _ => {}
    });
    styles
}

/// The day a spreadsheet counts as `serial`, as YYYY-MM-DD with the time if any.
fn date(serial: f64) -> Option<String> {
    if !(1.0..2_958_466.0).contains(&serial) {
        return None;
    }
    // Days since 1970-01-01, then the civil calendar from the day number.
    let z = serial.floor() as i64 - 25_569 + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year + era * 400 + i64::from(month <= 2);
    let minutes = (serial.fract() * 1440.0).round() as u32;
    Some(match minutes {
        0 => format!("{year:04}-{month:02}-{day:02}"),
        m => format!("{year:04}-{month:02}-{day:02} {:02}:{:02}", m / 60, m % 60),
    })
}

fn column(reference: &str) -> usize {
    reference
        .bytes()
        .take_while(u8::is_ascii_uppercase)
        .fold(0, |n, b| n * 26 + usize::from(b - b'A' + 1))
        .min(16_384)
}

fn sheets(doc: &mut Doc) -> Result<String, String> {
    let mut shared: Vec<String> = Vec::new();
    if doc.zip.index_for_name("xl/sharedStrings.xml").is_some() {
        let xml = part(doc, "xl/sharedStrings.xml")?;
        let (mut inside, mut item) = (false, String::new());
        walk(&xml, doc.stop, |node| match node {
            Node::Start("t", _) => inside = true,
            Node::End("t") => inside = false,
            Node::End("si") => shared.push(std::mem::take(&mut item)),
            Node::Text(text) if inside => item.push_str(text),
            _ => {}
        })?;
    }
    let dates = date_styles(doc);
    let mut out = Words::default();
    for (title, name) in listed(doc, "xl/workbook.xml", "sheet")? {
        out.push_str(&match doc.names {
            true => format!("[sheet {title}]\n"),
            false => "\u{c}\n".into(),
        });
        let (mut at, mut next, mut kind, mut dated) = (0, 1, String::new(), false);
        let (mut value, mut formula, mut inside) = (String::new(), String::new(), "");
        walk(&part(doc, &name)?, doc.stop, |node| match node {
            Node::Start("row", _) => (at, next) = (1, 1),
            Node::Start("c", a) => {
                // Without a place of its own a cell follows the one before it.
                let here = a.get("r").map_or(next, |r| column(r));
                next = here + 1;
                while at < here && !out.over {
                    out.push('\t');
                    at += 1;
                }
                kind = a.get("t").cloned().unwrap_or_default();
                let style = a.get("s").and_then(|s| s.parse::<usize>().ok());
                dated = style.and_then(|s| dates.get(s).copied()).unwrap_or(false);
                value.clear();
                formula.clear();
            }
            Node::Start("v" | "t", _) => inside = "v",
            Node::Start("f", _) => inside = "f",
            Node::End("v" | "t" | "f") => inside = "",
            Node::Text(text) if inside == "v" => value.push_str(text),
            Node::Text(text) if inside == "f" => formula.push_str(text),
            Node::End("c") => {
                let shown = match kind.as_str() {
                    "s" => value
                        .parse()
                        .ok()
                        .and_then(|i: usize| shared.get(i))
                        .map(|text| Cow::Borrowed(text.as_str())),
                    "" | "n" if dated => value.parse().ok().and_then(date).map(Cow::Owned),
                    _ => None,
                };
                match shown {
                    Some(text) => out.push_str(&text),
                    // Never calculated: the formula is all there is.
                    None if value.is_empty() && !formula.is_empty() => {
                        out.push('=');
                        out.push_str(&formula);
                    }
                    None => out.push_str(&value),
                }
            }
            Node::End("row") => {
                out.push('\n');
                at = 0;
            }
            _ => {}
        })?;
        out.room()?;
    }
    Ok(out.all)
}

fn doc<'a>(path: &Path, names: bool, stop: &'a dyn Cancellation) -> Result<Doc<'a>, String> {
    Ok(Doc {
        zip: archive(path)?,
        left: ALL,
        stop,
        names,
    })
}

fn read(doc: &mut Doc, extension: &str) -> Result<String, String> {
    match extension {
        "docx" => word(doc),
        "xlsx" => sheets(doc),
        _ => slides(doc),
    }
}

/// The words of a `docx`, `xlsx` or `pptx` file, with the `names` of its sheets
/// and slides or with a form feed for each.
pub(super) fn text(
    path: &Path,
    extension: &str,
    names: bool,
    stop: &dyn Cancellation,
) -> Result<String, String> {
    read(&mut doc(path, names, stop)?, extension)
}

/// Whether an office file may be handed over: its parts are there and well
/// formed, and opening it loads nothing from elsewhere.
pub(super) fn opens(path: &Path, extension: &str, stop: &dyn Cancellation) -> Result<(), String> {
    let mut doc = doc(path, true, stop)?;
    doc.zip
        .by_name("[Content_Types].xml")
        .map_err(|_| "It has no [Content_Types].xml.".to_string())?;
    read(&mut doc, extension)?;
    // A part listed twice is read once here, and another program may take the
    // other copy.
    if entries(path, doc.zip.central_directory_start())? != doc.zip.len() {
        return Err(UNUSUAL.into());
    }
    doc.left = ALL;
    only_what_is_known(&mut doc, extension)
}

/// How many entries the directory of the zip file at `path` holds, which starts
/// at `at`.
fn entries(path: &Path, at: u64) -> Result<usize, String> {
    let bad = |e: std::io::Error| e.to_string();
    let mut file = std::io::BufReader::new(File::open(path).map_err(bad)?);
    file.seek(SeekFrom::Start(at)).map_err(bad)?;
    let mut count = 0;
    let mut head = [0; 46];
    while file.read_exact(&mut head).is_ok() && head.starts_with(b"PK\x01\x02") {
        // The lengths of the name, the extra field and the comment.
        let rest: i64 = [28, 30, 32]
            .iter()
            .map(|&i| i64::from(u16::from_le_bytes([head[i], head[i + 1]])))
            .sum();
        file.seek_relative(rest).map_err(bad)?;
        count += 1;
    }
    Ok(count)
}

const OUTSIDE: &str = "Opening it would load something from elsewhere. Put pictures and other content inside the file; only links that the person presses may point outside it.";
const FIELD: &str = "It holds a field that could load or run something. Only page numbers, dates, tables of contents, references, hyperlinks and form fields may be fields; write everything else as plain text.";
const DATA: &str = "It has a data connection or a link to another workbook. Put the values themselves into the sheets instead.";
const FETCH: &str = "A formula in it loads from the internet when the file is opened. Put the values themselves into the cells instead of WEBSERVICE, IMAGE or FILTERXML.";
const UNKNOWN: &str = "It holds something that cannot be checked before it is handed over. Make it with only text, tables, pictures (PNG or JPEG), charts, comments and links, or make a PDF instead.";
const UNUSUAL: &str = "It is not put together like an ordinary Word, Excel or PowerPoint file. Make it again with an ordinary program or library, without macros, or make a PDF instead.";
const RICH: &str = "Its rich text holds a field, an object, a template or raw binary data, which could load from elsewhere. Write rich text without them, with addresses as ordinary text, or make a .docx.";

/// The kinds of relationship that may be in a made file: the last word of their
/// type. An embedded package, which holds the numbers of a chart, is allowed to
/// a chart only.
const RELATIONS: [&str; 71] = [
    "officeDocument",
    "core-properties",
    "extended-properties",
    "custom-properties",
    "thumbnail",
    "classificationlabels",
    "customXml",
    "customXmlProps",
    "customProperty",
    "printerSettings",
    "theme",
    "themeOverride",
    "styles",
    "stylesWithEffects",
    "settings",
    "webSettings",
    "fontTable",
    "font",
    "numbering",
    "header",
    "footer",
    "footnotes",
    "endnotes",
    "glossaryDocument",
    "comments",
    "commentsExtended",
    "commentsIds",
    "commentsExtensible",
    "commentAuthors",
    "authors",
    "people",
    "person",
    "threadedComment",
    "image",
    "hdphoto",
    "drawing",
    "vmlDrawing",
    "chart",
    "chartEx",
    "chartStyle",
    "chartColorStyle",
    "chartUserShapes",
    "diagramData",
    "diagramLayout",
    "diagramQuickStyle",
    "diagramColors",
    "diagramDrawing",
    "worksheet",
    "chartsheet",
    "sharedStrings",
    "calcChain",
    "sheetMetadata",
    "table",
    "pivotTable",
    "pivotCacheDefinition",
    "pivotCacheRecords",
    "slide",
    "slideLayout",
    "slideMaster",
    "notesSlide",
    "notesMaster",
    "handoutMaster",
    "presProps",
    "viewProps",
    "tableStyles",
    "slicer",
    "slicerCache",
    "tags",
    "revisionInfo",
    "changesInfo",
    "hyperlink",
];

/// The fields of a Word file that may be handed over.
const FIELDS: [&str; 19] = [
    "PAGE",
    "NUMPAGES",
    "SECTION",
    "SECTIONPAGES",
    "DATE",
    "TIME",
    "CREATEDATE",
    "SAVEDATE",
    "PRINTDATE",
    "TOC",
    "TC",
    "SEQ",
    "REF",
    "PAGEREF",
    "NOTEREF",
    "HYPERLINK",
    "FORMTEXT",
    "FORMCHECKBOX",
    "FORMDROPDOWN",
];

fn allowed(instruction: &str) -> bool {
    let name = instruction
        .trim_start()
        .split(|c: char| c.is_whitespace() || c == '\\' || c == '"')
        .next()
        .unwrap_or_default();
    FIELDS.iter().any(|field| name.eq_ignore_ascii_case(field))
}

/// The elements that stand for a link the person presses.
const PRESSED: [&str; 4] = ["hyperlink", "hlinkClick", "hlinkHover", "hlinkMouseOver"];

/// The part whose relationships a part named as `name` holds.
fn owner(name: &str) -> Option<String> {
    let (folder, file) = name.strip_suffix(".rels")?.rsplit_once("_rels/")?;
    Some(format!("{folder}{file}"))
}

/// Whether an address inside the file leads out of it.
fn leads_out(address: &str) -> bool {
    address.contains(':') || address.starts_with("//") || address.starts_with('\\')
}

/// Whether a formula names a function that loads from the internet on opening,
/// called or handed by name to another function. What stands in a text, a quoted
/// sheet name or a column name is words and not a function.
fn fetches(formula: &str) -> bool {
    let (mut quote, mut brackets, mut escaped) = (None, 0usize, false);
    let mut bare = String::new();
    for c in formula.chars() {
        if let Some(open) = quote {
            // A quotation mark written twice closes and opens again.
            if c == open {
                quote = None;
            }
        } else if brackets > 0 {
            // In a column name only the apostrophe has a meaning of its own.
            match c {
                _ if escaped => escaped = false,
                '\'' => escaped = true,
                '[' => brackets += 1,
                ']' => brackets -= 1,
                _ => {}
            }
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '[' => brackets = 1,
                _ => bare.push(c),
            }
            continue;
        }
        bare.push(' ');
    }
    // What does not close cannot be told apart, so all of it counts.
    if quote.is_some() || brackets > 0 {
        bare = formula.to_owned();
    }
    bare.make_ascii_uppercase();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    // What follows each place where `name` stands as a word of its own.
    let after = |name: &'static str| {
        bare.match_indices(name)
            .filter(|(at, _)| !bare[..*at].ends_with(word))
            .map(|(at, _)| &bare[at + name.len()..])
    };
    // Before a "!" the word names a sheet.
    let named =
        |name| after(name).any(|rest| !rest.starts_with(|c| word(c) || c == '.' || c == '!'));
    named("WEBSERVICE")
        || named("IMAGE")
        || (after("FILTERXML").any(|rest| rest.trim_start().starts_with('('))
            && formula.contains("://"))
}

/// What `[Content_Types].xml` says the parts are. Names and endings do not
/// depend on capitals.
#[derive(Default)]
struct Types {
    parts: HashMap<String, String>,
    endings: HashMap<String, String>,
}

impl Types {
    fn of(&self, name: &str) -> &str {
        let name = name.to_ascii_lowercase();
        let ending = name.rsplit('.').next().unwrap_or_default();
        self.parts
            .get(&name)
            .or_else(|| self.endings.get(ending))
            .map_or("", String::as_str)
    }
}

fn types(doc: &mut Doc) -> Result<Types, String> {
    let mut types = Types::default();
    let mut unsure = false;
    walk(&part(doc, "[Content_Types].xml")?, doc.stop, |node| {
        let Node::Start(element @ ("Default" | "Override"), a) = node else {
            return;
        };
        let (map, key) = match element {
            "Default" => (&mut types.endings, a.get("Extension")),
            _ => (&mut types.parts, a.get("PartName")),
        };
        let key = key.map_or("", |key| key).trim_start_matches('/');
        let kind = a.get("ContentType").cloned().unwrap_or_default();
        unsure |= a.twice || a.broken || map.insert(key.to_ascii_lowercase(), kind).is_some();
    })?;
    if unsure {
        return Err(UNUSUAL.into());
    }
    Ok(types)
}

/// The program that opens the file finds the main part where the reader here
/// did, and takes it for the same kind of document.
fn ordinary_main(doc: &mut Doc, types: &Types, extension: &str) -> Result<(), String> {
    let (main, kind) = match extension {
        "docx" => ("word/document.xml", "wordprocessingml.document"),
        "xlsx" => ("xl/workbook.xml", "spreadsheetml.sheet"),
        _ => ("ppt/presentation.xml", "presentationml.presentation"),
    };
    let mut found = Vec::new();
    walk(&part(doc, "_rels/.rels")?, doc.stop, |node| {
        if let Node::Start("Relationship", a) = node
            && a.get("Type")
                .is_some_and(|kind| kind.ends_with("/officeDocument"))
        {
            found.push(
                a.get("Target")
                    .map(|t| t.trim_start_matches('/').to_string()),
            );
        }
    })?;
    let kind = format!("application/vnd.openxmlformats-officedocument.{kind}.main+xml");
    if found != [Some(main.to_string())] || types.of(main) != kind {
        return Err(UNUSUAL.into());
    }
    Ok(())
}

/// Whether a part that is not said to be XML starts like XML all the same.
fn starts_like_xml(doc: &mut Doc, name: &str) -> Result<bool, String> {
    let cannot = |_| format!("The part {name} cannot be read.");
    let entry = doc
        .zip
        .by_name(name)
        .map_err(|_| format!("The part {name} is missing."))?;
    let mut bytes = std::io::BufReader::new(entry.take(PART));
    let start = bytes.fill_buf().map_err(cannot)?;
    // UTF-16, which is then refused for not being UTF-8.
    if start.starts_with(b"\xff\xfe") || start.starts_with(b"\xfe\xff") {
        return Ok(true);
    }
    if start.starts_with(b"\xef\xbb\xbf") {
        bytes.consume(3);
    }
    loop {
        let piece = bytes.fill_buf().map_err(cannot)?;
        match piece
            .iter()
            .position(|b| !b.is_ascii_whitespace() && *b != 0)
        {
            Some(at) => return Ok(piece[at] == b'<'),
            None if piece.is_empty() => return Ok(false),
            None => {
                let blank = piece.len();
                doc.left = doc.left.checked_sub(blank as u64).ok_or(TOO_MUCH)?;
                bytes.consume(blank);
            }
        }
    }
}

/// Every part that is or may be XML holds only what is known to load nothing.
/// What is not known is refused.
fn only_what_is_known(doc: &mut Doc, extension: &str) -> Result<(), String> {
    let types = types(doc)?;
    ordinary_main(doc, &types, extension)?;
    let mut names: Vec<String> = doc.zip.file_names().flatten().map(String::from).collect();
    // A part whose name cannot be read cannot be checked.
    if names.len() != doc.zip.len() {
        return Err(UNKNOWN.into());
    }
    // What the parts are to each other first: it says best what is wrong.
    names.sort_by_key(|name| (!name.to_ascii_lowercase().ends_with(".rels"), name.clone()));
    // The relationships of each part that lead out of the file.
    let mut away: HashMap<String, HashSet<String>> = HashMap::new();
    for name in names {
        if name.ends_with('/') {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let declared = types.of(&name);
        // A drawing may name pictures and styles anywhere.
        if declared.starts_with("image/svg") || lower.ends_with(".svg") {
            return Err(UNKNOWN.into());
        }
        let xml = declared.ends_with("xml")
            || [".xml", ".rels", ".vml"]
                .iter()
                .any(|ending| lower.ends_with(ending));
        if xml || starts_like_xml(doc, &name)? {
            let text = part(doc, &name)?;
            let leading = known_part(&text, &lower, away.get(&lower), doc.stop)?;
            if let Some(owner) = owner(&lower) {
                away.entry(owner).or_default().extend(leading);
            }
        }
    }
    Ok(())
}

/// Gives the relationships in this part that lead out of the file. `away` are
/// those of the part itself, which only a link to press may use.
fn known_part(
    xml: &str,
    name: &str,
    away: Option<&HashSet<String>>,
    stop: &dyn Cancellation,
) -> Result<Vec<String>, String> {
    if xml.contains('\0') {
        return Err(UNKNOWN.into());
    }
    let relations = name.ends_with(".rels");
    let chart = name.contains("/charts/_rels/");
    let mut why = None;
    let mut leading = Vec::new();
    // The instructions of the fields that are still open, and of those done.
    let (mut open, mut fields) = (Vec::<String>::new(), Vec::<String>::new());
    let (mut inside, mut formula) = (false, None::<String>);
    let mut root = true;
    walk(xml, stop, |node| match node {
        Node::Start(element, a) => {
            if root && element == "svg" {
                why = Some(UNKNOWN);
            }
            root = false;
            let read = matches!(element, "Relationship" | "fldSimple" | "fldChar");
            if a.broken || (read && a.twice) {
                why = Some(UNKNOWN);
            }
            let used_outside = !PRESSED.contains(&element)
                && away.is_some_and(|away| a.all.iter().any(|a| away.contains(&a.value)));
            let addressed = a
                .all
                .iter()
                .any(|a| matches!(a.name.as_str(), "src" | "href") && leads_out(&a.value));
            // What a picture is linked to, not put into the file.
            let linked = a.all.iter().any(|a| a.relational && a.name == "link");
            if used_outside || addressed || linked {
                why = Some(OUTSIDE);
            }
            match element {
                "Relationship" if relations => {
                    let kind = a.get("Type").map_or("", |kind| kind);
                    let kind = kind.rsplit('/').next().unwrap_or_default();
                    let external = a
                        .get("TargetMode")
                        .is_some_and(|mode| mode.eq_ignore_ascii_case("external"));
                    let known = RELATIONS.contains(&kind) || (chart && kind == "package");
                    if matches!(kind, "connections" | "externalLink" | "queryTable") {
                        why = Some(DATA);
                    } else if external || a.get("Target").is_some_and(|t| leads_out(t)) {
                        if kind != "hyperlink" {
                            why = Some(OUTSIDE);
                        }
                        leading.extend(a.get("Id").cloned());
                    } else if !known {
                        why = Some(UNKNOWN);
                    }
                }
                // A part of another kind, such as a web page, taken into the text.
                "altChunk" => why = Some(UNKNOWN),
                "fldSimple" => fields.extend(a.get("instr").cloned()),
                "fldChar" => match a.get("fldCharType").map(String::as_str) {
                    Some("begin") => {
                        // A field inside another may not write the outer one's name.
                        if open.last().is_some_and(|outer| outer.trim().is_empty()) {
                            why = Some(FIELD);
                        }
                        open.push(String::new());
                    }
                    Some("end") => fields.extend(open.pop()),
                    _ => {}
                },
                "instrText" | "delInstrText" => inside = true,
                "f"
                | "definedName"
                | "formula"
                | "formula1"
                | "formula2"
                | "calculatedColumnFormula"
                | "totalsRowFormula" => formula = Some(String::new()),
                _ => {}
            }
        }
        Node::End("instrText" | "delInstrText") => inside = false,
        Node::End(
            "f"
            | "definedName"
            | "formula"
            | "formula1"
            | "formula2"
            | "calculatedColumnFormula"
            | "totalsRowFormula",
        ) => {
            if formula.take().is_some_and(|formula| fetches(&formula)) {
                why = Some(FETCH);
            }
        }
        Node::End(_) => {}
        Node::Text(text) => {
            if let Some(formula) = &mut formula {
                formula.push_str(text);
            }
            if inside {
                if open.is_empty() {
                    open.push(String::new());
                }
                if let Some(field) = open.last_mut() {
                    field.push_str(text);
                }
            }
        }
    })?;
    if let Some(why) = why {
        return Err(why.into());
    }
    if !fields.iter().chain(&open).all(|field| allowed(field)) {
        return Err(FIELD.into());
    }
    Ok(leading)
}

/// A rich text file with no field, object or template. Control words cannot be
/// written in another way, so what they hold need not be read.
pub(super) fn rtf_opens(bytes: &[u8]) -> Result<(), String> {
    let mut at = 0;
    while let Some(found) = bytes[at..].iter().position(|b| *b == b'\\') {
        at += found;
        let (word, after) = control(bytes, at);
        at = after;
        // Raw bytes after `bin` could hide the control word that follows them.
        if matches!(word, b"field" | b"object" | b"template" | b"bin") {
            return Err(RICH.into());
        }
    }
    Ok(())
}

/// The control word or symbol that starts with the backslash at `at`, and where
/// it ends.
fn control(bytes: &[u8], at: usize) -> (&[u8], usize) {
    let start = at + 1;
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
        end += 1;
    }
    if end == start {
        return (
            &bytes[start.min(bytes.len())..(start + 1).min(bytes.len())],
            (start + 1).min(bytes.len()),
        );
    }
    let word = &bytes[start..end];
    // A number and one space belong to it.
    while bytes
        .get(end)
        .is_some_and(|b| b.is_ascii_digit() || *b == b'-')
    {
        end += 1;
    }
    if bytes.get(end) == Some(&b' ') {
        end += 1;
    }
    (word, end)
}

/// A web page as text: rows stay rows, scripts and styles are left out.
pub(super) fn html(page: &str) -> String {
    let lower = page.to_ascii_lowercase();
    let mut out = String::new();
    let mut at = 0;
    while at < page.len() {
        let Some(open) = page[at..].find('<').map(|i| at + i) else {
            entities(&page[at..], &mut out);
            break;
        };
        entities(&page[at..open], &mut out);
        let comment = page[open..].starts_with("<!--");
        let end = if comment { "-->" } else { ">" };
        let Some(close) = page[open..].find(end).map(|i| open + i + end.len()) else {
            break;
        };
        let tag = &lower[open + 1..close];
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        at = close;
        match name.as_str() {
            "script" | "style" if !tag.starts_with('/') => {
                let closing = format!("</{name}");
                at = lower[close..]
                    .find(&closing)
                    .map_or(page.len(), |i| close + i);
            }
            "td" | "th" if !tag.starts_with('/') => out.push('\t'),
            "br" | "p" | "div" | "tr" | "li" | "table" | "h1" | "h2" | "h3" | "h4" | "title" => {
                out.push('\n');
            }
            _ => {}
        }
    }
    let lines: Vec<&str> = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

/// Adds a piece of page text: white space runs together, entities are resolved.
fn entities(piece: &str, out: &mut String) {
    let mut space = false;
    let mut words = String::new();
    for c in piece.chars() {
        if c.is_ascii_whitespace() {
            space = true;
        } else {
            if space {
                words.push(' ');
                space = false;
            }
            words.push(c);
        }
    }
    if space {
        words.push(' ');
    }
    let mut rest = words.as_str();
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        // Only as far as the longest name: the rest of the page is not searched.
        let semicolon = rest.bytes().take(11).position(|b| b == b';');
        let resolved = semicolon.and_then(|end| {
            let name = &rest[1..end];
            let number = name.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16));
            let number = number.or_else(|| name.strip_prefix('#').map(str::parse));
            let c = match number {
                Some(n) => char::from_u32(n.ok()?),
                None if name == "nbsp" => Some(' '),
                None => quick_xml::escape::resolve_predefined_entity(name)?
                    .chars()
                    .next(),
            };
            Some((c?, end))
        });
        match resolved {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}
