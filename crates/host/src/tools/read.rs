//! The tool `read_file`: any file of the job as text and pictures.
use super::{Job, PICTURES, ZIPPED, extension, office, reader};
use sandy_core::agent::{Outcome, Picture, Transcripts};
use sandy_core::ports::Cancellation;
use sandy_core::protocol::{MAX_INPUT_BYTES, voice_note};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::Path;

/// Characters of text in one answer.
const AT_ONCE: usize = 100_000;
/// The most files of one call.
const MOST_FILES: usize = 20;
/// The most bytes of text and pictures one call holds in memory.
const HELD: usize = 100_000_000;
/// The most bytes of one plain file that are read.
const PLAIN: u64 = 20_000_000;
/// What some program or model takes for the end of a line.
const LINE_ENDS: [char; 7] = [
    '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
];

pub(super) fn read_file(
    job: &Job,
    paths: &[&str],
    look: bool,
    page: u64,
    offset: usize,
    stop: &dyn Cancellation,
    transcripts: &Transcripts<'_>,
) -> Result<Outcome, String> {
    if paths.is_empty() || paths.len() > MOST_FILES {
        return Err("paths takes 1 to 20 files.".into());
    }
    let files = paths
        .iter()
        .map(|path| job.file(path).map(|file| (*path, file)))
        .collect::<Result<Vec<_>, _>>()?;
    let (mut text, mut pictures) = (String::new(), Vec::new());
    let mut unread = Vec::new();
    let (mut held, mut left_out) = (0, Vec::new());
    // Each file with the length of its part of the text.
    let mut lengths = Vec::new();
    for (path, file) in files {
        if stop.cancelled() {
            return Err("Stopped.".into());
        }
        let before = (text.len(), pictures.len());
        text.push_str(&format!("== {path}"));
        let read = if voice_note(path) {
            transcript(job, &file, transcripts, &mut text)
        } else {
            one(job, &file, look, page, stop, &mut text, &mut pictures)
        };
        if let Err(why) = read {
            text.push_str(&format!("\nIt could not be read: {why}"));
            unread.extend(
                file.file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            );
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        // Each picture is named by its file, and by its page when it is one.
        for picture in &mut pictures[before.1..] {
            picture
                .name
                .insert_str(0, path.strip_prefix("./").unwrap_or(path));
        }
        let more: usize = pictures[before.1..].iter().map(|p| p.bytes.len()).sum();
        if held + text.len() - before.0 + more > HELD {
            text.truncate(before.0);
            pictures.truncate(before.1);
            left_out.push(path);
            lengths.push(format!("{path} (not read)"));
            unread.extend(
                file.file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            );
        } else {
            held += text.len() - before.0 + more;
            let length = text[before.0..].chars().count();
            lengths.push(format!("{path} ({length} characters)"));
        }
    }
    // Said first, so that a cut answer still holds it.
    if !left_out.is_empty() {
        let names = left_out.join(", ");
        text.insert_str(
            0,
            &format!("Not read, because one call holds at most 100 MB: {names}. Read them in another call.\n"),
        );
    }
    // Before everything, so that a long first file hides none of the others.
    if !look {
        text.insert_str(0, &format!("Files: {}.\n", lengths.join(", ")));
    }
    // Pictures come once, with the first part of the text.
    if offset > 0 {
        pictures.clear();
    }
    let total = text.chars().count();
    let mut part: String = text.chars().skip(offset).take(AT_ONCE).collect();
    let end = offset.saturating_add(AT_ONCE);
    if end < total {
        part.push_str(&cut_note(end, total));
    }
    Ok(Outcome::Done {
        text: part,
        pictures,
        made: Vec::new(),
        unread,
        web: None,
    })
}

/// Never start a recognizer from a tool call. Only the person can add a
/// transcript to the message. Verify the chosen copy again when it is read.
fn transcript(
    job: &Job,
    file: &Path,
    transcripts: &Transcripts<'_>,
    text: &mut String,
) -> Result<(), String> {
    let note = file
        .strip_prefix(&job.root)
        .ok()
        .and_then(Path::to_str)
        .and_then(|path| transcripts.get(path))
        .ok_or(
            "No transcript was supplied with this message. This tool cannot transcribe audio.",
        )?;
    let mut bytes = Vec::new();
    fs::File::open(file)
        .and_then(|f| f.take(MAX_INPUT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "The audio copy could not be checked.")?;
    if bytes.len() as u64 > MAX_INPUT_BYTES
        || note
            .digest
            .strip_prefix("sha256:")
            .is_none_or(|digest| crate::files::artifacts::digest(&bytes) != digest)
    {
        return Err("The transcript does not match this copy of the voice note.".into());
    }
    text.push_str(&format!(
        " (supplied transcript in {}, possibly edited; the audio was not independently verified)\n{}",
        note.language, serde_json::Value::String(note.text.clone())
    ));
    Ok(())
}

/// What stands at the end of a text that was cut at `end`.
pub(crate) fn cut_note(end: usize, total: usize) -> String {
    format!(
        "\n[cut at {end} of {total} characters; call read_file again with the same paths and offset={end}]"
    )
}

/// Of the files a message brings, those read before the first question: what
/// read_file can read, and a picture only when it is all there is.
pub(super) fn first(job: &Job, files: &[String]) -> Vec<String> {
    let alone = files.len() == 1;
    files
        .iter()
        .filter(|path| job.file(path).is_ok_and(|file| readable(&file, alone)))
        .take(MOST_FILES)
        .cloned()
        .collect()
}

fn readable(file: &Path, alone: bool) -> bool {
    if file.to_str().is_some_and(voice_note) {
        // Report a missing transcript instead of guessing at the sound.
        return true;
    }
    // What only the reader of macOS reads.
    let reader = cfg!(target_os = "macos");
    let extension = extension(file);
    let extension = extension.as_str();
    if PICTURES.contains(&extension) {
        return reader && alone;
    }
    match extension {
        "pdf" | "doc" | "rtf" | "odt" => reader,
        _ => ZIPPED.contains(&extension) || matches!(plain(file), Ok(Some(_))),
    }
}

fn picture(answer: &Value) -> Result<Picture, String> {
    answer["picture"]
        .as_str()
        .and_then(crate::workspace::decode_base64)
        .map(|bytes| Picture {
            name: String::new(),
            media_type: "image/jpeg".into(),
            bytes,
        })
        .ok_or_else(|| "No picture came of it.".into())
}

fn words(answer: &Value) -> &str {
    answer["text"].as_str().unwrap_or_default()
}

/// What is said of the text in a picture.
fn seen_in(answer: &Value) -> &str {
    match words(answer) {
        _ if answer["unreadable"] == true => "(the text in it could not be read)",
        "" => "(none)",
        found => found,
    }
}

/// The text of a file with no layout, or None when it is not text.
fn plain(file: &Path) -> Result<Option<String>, String> {
    let mut bytes = Vec::new();
    fs::File::open(file)
        .and_then(|f| f.take(PLAIN).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if let [0xff, 0xfe, rest @ ..] | [0xfe, 0xff, rest @ ..] = bytes.as_slice() {
        let big = bytes[0] == 0xfe;
        let units = rest.as_chunks::<2>().0.iter().map(|&pair| {
            if big {
                u16::from_be_bytes(pair)
            } else {
                u16::from_le_bytes(pair)
            }
        });
        return Ok(Some(
            char::decode_utf16(units)
                .map(|c| c.unwrap_or('\u{fffd}'))
                .collect(),
        ));
    }
    if bytes.contains(&0) {
        return Ok(None);
    }
    // An old export in another encoding is still mostly readable.
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The text of a file that has no pages, or None when it is not text. With
/// `names`, each sheet and slide begins with its name.
fn text_of(
    file: &Path,
    extension: &str,
    names: bool,
    stop: &dyn Cancellation,
) -> Result<Option<String>, String> {
    Ok(if ZIPPED.contains(&extension) {
        Some(office::text(file, extension, names, stop)?)
    } else if matches!(extension, "doc" | "rtf" | "odt") {
        Some(words(&reader::ask("text", file, None, stop)?).to_string())
    } else {
        plain(file)?.map(|found| match extension {
            "html" | "htm" => office::html(&found),
            _ => found,
        })
    })
}

/// Whether a page of a PDF was left out or could not be recognised.
fn not_read(page: &Value) -> bool {
    page["skipped"] == true || page["unreadable"] == true
}

/// The text of a file line by line, for comparing: what read_file gives, without
/// what it says about the file. An empty line stands where a sheet or a slide
/// begins, and nowhere else. None for what has no lines of the person, which are
/// pictures, drawings and the pages of a PDF, for what is no text and for what
/// was not read whole.
pub(super) fn lines(file: &Path, stop: &dyn Cancellation) -> Option<Vec<String>> {
    if file.to_str().is_some_and(voice_note) {
        return None;
    }
    let extension = extension(file);
    let extension = extension.as_str();
    if PICTURES.contains(&extension)
        || matches!(extension, "pdf" | "svg")
        || !ZIPPED.contains(&extension) && fs::metadata(file).ok()?.len() > PLAIN
    {
        return None;
    }
    let text = text_of(file, extension, false, stop).ok()??;
    let mut lines = Vec::new();
    // Some programs put a mark in front that nobody sees.
    for line in text.trim_start_matches('\u{feff}').split('\n') {
        if line == "\u{c}" {
            lines.push(String::new());
            continue;
        }
        // Whatever else ends a line for somebody ends it here.
        let parts = line.split(LINE_ENDS).map(str::trim_end);
        lines.extend(parts.filter(|part| !part.is_empty()).map(String::from));
    }
    Some(lines)
}

pub(super) fn one(
    job: &Job,
    file: &Path,
    look: bool,
    page: u64,
    stop: &dyn Cancellation,
    text: &mut String,
    pictures: &mut Vec<Picture>,
) -> Result<(), String> {
    let extension = extension(file);
    let extension = extension.as_str();
    if PICTURES.contains(&extension) {
        let seen = reader::ask("picture", file, None, stop)?;
        pictures.push(picture(&seen)?);
        // Programs such as sips give the size from before a viewer turns it.
        let stored = match seen["stored"].as_str() {
            None | Some("") => String::new(),
            Some(size) => format!("; stored as {size} with an orientation tag"),
        };
        text.push_str(&format!(
            " (picture {} x {}, shown as a viewer shows it{stored})\nText seen in it:\n{}",
            seen["width"],
            seen["height"],
            seen_in(&seen)
        ));
        return Ok(());
    }
    if look && matches!(extension, "pdf" | "docx" | "doc" | "rtf" | "odt") {
        let seen = reader::ask("look", file, Some(page), stop)?;
        pictures.push(Picture {
            name: format!(", page {}", seen["page"]),
            ..picture(&seen)?
        });
        let rough = if extension == "pdf" {
            "as it looks"
        } else {
            "roughly as it looks"
        };
        text.push_str(&format!(
            " (page {} of {}, {rough}: see the picture)",
            seen["page"], seen["pages"]
        ));
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if look && matches!(extension, "svg" | "html" | "htm") {
        let (bytes, wrong) = super::maker::picture(file, Some(&job.root), stop)?;
        pictures.push(Picture {
            name: String::new(),
            media_type: "image/png".into(),
            bytes,
        });
        text.push_str(&format!(" (as it looks: see the picture){wrong}"));
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    let _ = job;
    if look {
        text.push_str(" (there is no picture of this kind of file; this is its text)");
    }
    if extension == "pdf" {
        let read = reader::ask("pdf", file, None, stop)?;
        let pages = read["pages"].as_array().cloned().unwrap_or_default();
        text.push_str(&format!(
            " (PDF, {} pages, {} x {} points)\n",
            pages.len(),
            read["width"],
            read["height"]
        ));
        // Said first, so that a cut answer still holds it.
        let skipped: Vec<String> = (1..)
            .zip(&pages)
            .filter(|(_, page)| not_read(page))
            .map(|(number, _): (u32, _)| number.to_string())
            .collect();
        if !skipped.is_empty() {
            text.push_str(&format!(
                "Pages {} are pictures of text and were not read; use look=true with page=N.\n",
                skipped.join(", ")
            ));
        }
        if pages.iter().any(|page| page["columns"] == true) {
            text.push_str("The text of a page marked \"in columns\" comes one column after the other. If that is a table, what belongs to one row stands apart here: look=true with page=N shows the page.\n");
        }
        for (number, page) in pages.iter().enumerate() {
            let seen = if not_read(page) {
                ", not read"
            } else if page["columns"] == true {
                ", in columns"
            } else if page["seen"] == true {
                ", a picture of text: this is what was recognised"
            } else {
                ""
            };
            text.push_str(&format!("[page {}{seen}]\n{}\n", number + 1, words(page)));
        }
        return Ok(());
    }
    let found = text_of(file, extension, true, stop)?;
    text.push('\n');
    match found {
        Some(found) if found.trim().is_empty() => text.push_str("(no text)"),
        Some(found) => text.push_str(&found),
        None => {
            let size = fs::metadata(file).map_err(|e| e.to_string())?.len();
            text.push_str(&format!("(not text, {size} bytes)"));
            if let Ok(zip) = office::archive(file) {
                text.push_str("\nA zip container with these entries:\n");
                for name in zip.file_names().flatten().take(200) {
                    text.push_str(&format!("- {}\n", name.replace(LINE_ENDS, " ")));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::seen_in;
    use serde_json::json;

    // Fault: a receipt whose text macOS could not recognise.
    #[test]
    fn a_picture_that_was_not_recognised_is_not_said_to_hold_no_text() {
        let failed = json!({"text":"","unreadable":true});
        assert_eq!(seen_in(&failed), "(the text in it could not be read)");
        assert_eq!(seen_in(&json!({"text":""})), "(none)");
        assert_eq!(seen_in(&json!({"text":"TOTAL 125.000"})), "TOTAL 125.000");
    }
}
