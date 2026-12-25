//! The tool `read_file`: any file of the job as text and pictures.
use super::{Job, PICTURES, ZIPPED, extension, office, reader};
use sandy_core::agent::{Outcome, Picture};
use sandy_core::ports::Cancellation;
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::Path;

/// Characters of text in one answer.
const AT_ONCE: usize = 30_000;
/// The most bytes of text and pictures one call holds in memory.
const HELD: usize = 100_000_000;
/// The most bytes of one plain file that are read.
const PLAIN: u64 = 20_000_000;

pub(super) fn read_file(
    job: &Job,
    paths: &[&str],
    look: bool,
    page: u64,
    offset: usize,
    stop: &dyn Cancellation,
) -> Result<Outcome, String> {
    if paths.is_empty() || paths.len() > 20 {
        return Err("paths takes 1 to 20 files.".into());
    }
    let files = paths
        .iter()
        .map(|path| job.file(path).map(|file| (*path, file)))
        .collect::<Result<Vec<_>, _>>()?;
    let (mut text, mut pictures) = (String::new(), Vec::new());
    let mut unread = Vec::new();
    let (mut held, mut left_out) = (0, Vec::new());
    for (path, file) in files {
        if stop.cancelled() {
            return Err("Stopped.".into());
        }
        let before = (text.len(), pictures.len());
        text.push_str(&format!("== {path}"));
        if let Err(why) = one(job, &file, look, page, stop, &mut text, &mut pictures) {
            text.push_str(&format!("\nIt could not be read: {why}"));
            unread.extend(
                file.file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            );
        }
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let more: usize = pictures[before.1..].iter().map(|p| p.bytes.len()).sum();
        if held + text.len() - before.0 + more > HELD {
            text.truncate(before.0);
            pictures.truncate(before.1);
            left_out.push(path);
            unread.extend(
                file.file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            );
        } else {
            held += text.len() - before.0 + more;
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
    // Pictures come once, with the first part of the text.
    if offset > 0 {
        pictures.clear();
    }
    let total = text.chars().count();
    let mut part: String = text.chars().skip(offset).take(AT_ONCE).collect();
    let end = offset.saturating_add(AT_ONCE);
    if end < total {
        part.push_str(&format!(
            "\n[cut at {end} of {total} characters; call read_file again with the same paths and offset={end}]"
        ));
    }
    Ok(Outcome::Done {
        text: part,
        pictures,
        made: Vec::new(),
        unread,
    })
}

fn picture(answer: &Value) -> Result<Picture, String> {
    answer["picture"]
        .as_str()
        .and_then(crate::workspace::decode_base64)
        .map(|bytes| Picture {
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

fn one(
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
        text.push_str(&format!(
            " (picture {} x {}, shown as a viewer shows it)\nText seen in it:\n{}",
            seen["width"],
            seen["height"],
            seen_in(&seen)
        ));
        return Ok(());
    }
    if look && matches!(extension, "pdf" | "docx" | "doc" | "rtf" | "odt") {
        let seen = reader::ask("look", file, Some(page), stop)?;
        pictures.push(picture(&seen)?);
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
        let not_read = |page: &Value| page["skipped"] == true || page["unreadable"] == true;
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
        for (number, page) in pages.iter().enumerate() {
            let seen = if not_read(page) {
                ", not read"
            } else if page["seen"] == true {
                ", a picture of text: this is what was recognised"
            } else {
                ""
            };
            text.push_str(&format!("[page {}{seen}]\n{}\n", number + 1, words(page)));
        }
        return Ok(());
    }
    let found = if ZIPPED.contains(&extension) {
        Some(office::text(file, extension, stop)?)
    } else if matches!(extension, "doc" | "rtf" | "odt") {
        Some(words(&reader::ask("text", file, None, stop)?).to_string())
    } else {
        plain(file)?.map(|found| match extension {
            "html" | "htm" => office::html(&found),
            _ => found,
        })
    };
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
                    text.push_str(&name);
                    text.push('\n');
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
