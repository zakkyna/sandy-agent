//! The tool `make_document`, and the pictures of web pages and SVG drawings:
//! the Swift helper `sandy-maker`, which lies beside the program that runs.
use super::confine::{End, Run, private_folder, run};
use super::{Job, draft_name, extension, read, reader};
use sandy_core::agent::{Outcome, Picture};
use sandy_core::ports::Cancellation;
use serde_json::Value;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, TryLockError};
use std::thread;
use std::time::{Duration, SystemTime};

const PROFILE: &str = include_str!("maker.sb");
const FILM_PROFILE: &str = include_str!("film.sb");
const LIMIT: Duration = Duration::from_secs(45);
/// The largest file that is taken from the helper.
const LARGEST: u64 = 100_000_000;
/// The pages of a made PDF that come back as pictures.
const SHOWN: u64 = 3;
/// The sheets of a film that come back, twelve to a picture, as the helper draws them.
const FILM_SHOWN: u64 = 36;
const FILM_LIMIT: Duration = Duration::from_secs(900);
const TOO_LARGE: &str = "Nothing was made: the file is larger than 100 MB.";
/// One render at a time: each takes much memory.
static ONE: Mutex<()> = Mutex::new(());
/// Said when it was stopped after it had to wait for another page: with the
/// whole time to itself it may well be drawn.
pub(crate) const BUSY: &str = "Stopped while another page was being drawn.";

fn beside() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?.canonicalize().ok()?;
    let folder = program.parent()?;
    let in_app = folder.parent()?.join("Helpers/sandy-maker");
    Some(if in_app.is_file() {
        in_app
    } else {
        folder.join("sandy-maker")
    })
}

/// Whether the first element of a text is that of an SVG drawing.
fn is_svg(mut text: &str) -> bool {
    loop {
        text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let end = if text.starts_with("<?") {
            "?>"
        } else if text.starts_with("<!--") {
            "-->"
        } else if text
            .get(..14)
            .is_some_and(|d| d.eq_ignore_ascii_case("<!doctype html"))
        {
            return false;
        } else if text.starts_with("<!") {
            // A doctype may hold names of its own between [ and ].
            match text.find(['[', '>']) {
                Some(at) if text[at..].starts_with('[') => "]>",
                _ => ">",
            }
        } else {
            return text.starts_with("<svg");
        };
        match text.split_once(end) {
            Some((_, rest)) => text = rest,
            None => return false,
        }
    }
}

struct Page<'a> {
    /// An HTML page, or an SVG drawing by its ending.
    file: &'a Path,
    /// Where the files it names lie. None for a page that gets none.
    job: Option<&'a Path>,
}

/// Draws a page into a file of this `kind` and gives what the helper said of it
/// and the bytes.
fn render(
    page: Page,
    kind: &str,
    paper: &str,
    landscape: bool,
    width: u64,
    stop: &dyn Cancellation,
) -> Result<(Value, Vec<u8>), String> {
    let program = beside()
        .filter(|p| p.is_file())
        .ok_or("Sandy's maker is missing on this computer.")?;
    let beside = program.parent().ok_or("Sandy's maker is missing.")?;
    let mut waited = false;
    let _one = loop {
        match ONE.try_lock() {
            Ok(held) => break held,
            Err(TryLockError::Poisoned(held)) => break held.into_inner(),
            Err(TryLockError::WouldBlock) if stop.cancelled() => return Err(BUSY.into()),
            Err(TryLockError::WouldBlock) => {
                waited = true;
                thread::sleep(Duration::from_millis(50));
            }
        }
    };
    let failed = |e: std::io::Error| format!("It could not be drawn: {e}");
    let folder = private_folder("sandy-maker").map_err(failed)?;
    forget_old(&folder, LIMIT * 4);
    // A cache and an output of its own for this render, gone after it.
    let own = tempfile::tempdir_in(&folder).map_err(failed)?;
    let [cache, out, empty] = ["cache", "out", "job"].map(|name| own.path().join(name));
    for made in [&cache, &out, &empty] {
        fs::create_dir(made).map_err(failed)?;
    }
    // The sandbox reads nothing but the job and these folders.
    let copy = cache.join(if extension(page.file) == "svg" {
        "page.svg"
    } else {
        "page.html"
    });
    fs::copy(page.file, &copy).map_err(failed)?;
    let result = out.join(format!("result.{kind}"));
    let width = width.to_string();
    let shape = if landscape { "landscape" } else { "portrait" };
    // WebKit glues names to TMPDIR as it is: without the last slash its network
    // rule cannot be kept, and nothing is drawn.
    let temporary = cache.join("");
    let ran = run(
        Run {
            profile: PROFILE,
            params: &[
                ("PROGRAM", &program),
                ("BESIDE", beside),
                ("JOB", page.job.unwrap_or(&empty)),
                ("CACHE", &cache),
                ("OUT", &out),
            ],
            command: &[
                program.as_os_str(),
                page.job.map_or(OsStr::new("-"), Path::as_os_str),
                copy.as_os_str(),
                result.as_os_str(),
                OsStr::new(paper),
                OsStr::new(shape),
                OsStr::new(&width),
            ],
            folder: &cache,
            env: &[
                ("HOME", &cache),
                ("CFFIXED_USER_HOME", &cache),
                ("TMPDIR", &temporary),
            ],
            limit: LIMIT,
            keep: 100_000,
            whole: 0,
            nice: 0,
        },
        stop,
    )
    .map_err(|e| format!("Sandy's maker could not be started: {e}"))?;
    match ran.end {
        End::Code(0) => {}
        End::TimedOut => return Err("Drawing it took too long.".into()),
        End::Stopped if waited => return Err(BUSY.into()),
        End::Stopped => return Err("Stopped.".into()),
        _ => {
            let said = String::from_utf8_lossy(&ran.errors.shown);
            let why = said.lines().last().unwrap_or("it could not be laid out");
            return Err(format!("Nothing was made: {why}."));
        }
    }
    let info: Value =
        serde_json::from_slice(&ran.output.shown).map_err(|_| "Sandy's maker gave no answer.")?;
    if let Some(fault) = info["fault"].as_str() {
        return Err(format!(
            "Nothing was made: the drawing is not valid SVG: {}. In that place write & as &amp; and < as &lt; in text, and close every tag.",
            quoted(fault)
        ));
    }
    let size = fs::symlink_metadata(&result).map_err(failed)?;
    if !size.is_file() || size.len() > LARGEST {
        return Err(TOO_LARGE.into());
    }
    Ok((info, fs::read(&result).map_err(failed)?))
}

fn film(
    pdf: &[u8],
    sound: Option<&Path>,
    seconds: f64,
    stop: &dyn Cancellation,
) -> Result<(Value, Vec<u8>, Vec<Picture>), String> {
    let program = beside()
        .filter(|p| p.is_file())
        .ok_or("Sandy's maker is missing.")?;
    let folder = private_folder("sandy-film").map_err(|e| e.to_string())?;
    forget_old(&folder, FILM_LIMIT * 2);
    let own = tempfile::tempdir_in(folder).map_err(|e| e.to_string())?;
    let input = own.path().join("input.pdf");
    let out = own.path().join("out");
    fs::create_dir(&out).map_err(|e| e.to_string())?;
    let output = out.join("result.mp4");
    fs::write(&input, pdf).map_err(|e| e.to_string())?;
    let silent = own.path().join("silent");
    let sound_path = sound.unwrap_or(&silent);
    let number = seconds.to_string();
    let temporary = out.join("");
    let ran = run(
        Run {
            profile: FILM_PROFILE,
            params: &[
                ("PROGRAM", &program),
                ("PDF", &input),
                ("SOUND", sound_path),
                ("OUT", &out),
            ],
            command: &[
                program.as_os_str(),
                OsStr::new("film"),
                input.as_os_str(),
                sound.map_or(OsStr::new("-"), Path::as_os_str),
                output.as_os_str(),
                OsStr::new(&number),
            ],
            folder: own.path(),
            env: &[
                ("HOME", &out),
                ("CFFIXED_USER_HOME", &out),
                ("TMPDIR", &temporary),
            ],
            limit: FILM_LIMIT,
            keep: 100_000,
            whole: 0,
            nice: 0,
        },
        &Room { stop, out: &out },
    )
    .map_err(|e| format!("Film could not start: {e}"))?;
    match ran.end {
        End::Code(0) => (),
        End::Stopped if !stop.cancelled() => return Err(TOO_LARGE.into()),
        End::Stopped => return Err("Stopped.".into()),
        End::TimedOut => return Err("Making the film took too long.".into()),
        _ => {
            return Err(format!(
                "Nothing was made: {}",
                String::from_utf8_lossy(&ran.errors.shown)
                    .lines()
                    .last()
                    .unwrap_or("film could not be made")
            ));
        }
    }
    let info: Value = serde_json::from_slice(&ran.output.shown)
        .map_err(|_| "The finished film could not be checked.")?;
    let size = fs::symlink_metadata(&output).map_err(|e| e.to_string())?;
    if !size.is_file() || size.len() > LARGEST {
        return Err(TOO_LARGE.into());
    }
    let bytes = fs::read(output).map_err(|e| e.to_string())?;
    Ok((info, bytes, sheets(&out)))
}

/// The pictures of the sheets of a film that the helper left in `out`.
fn sheets(out: &Path) -> Vec<Picture> {
    (0..FILM_SHOWN.div_ceil(12))
        .map(|i| out.join(format!("sheets-{i}.jpg")))
        // A link could lead to a file that the helper itself may not read.
        .take_while(|sheet| fs::symlink_metadata(sheet).is_ok_and(|m| m.is_file()))
        .map_while(|sheet| fs::read(sheet).ok())
        .map(|bytes| Picture {
            name: String::new(),
            media_type: "image/jpeg".into(),
            bytes,
        })
        .collect()
}

/// Stops the film when the person does, or when it fills the disk.
struct Room<'a> {
    stop: &'a dyn Cancellation,
    out: &'a Path,
}
impl Cancellation for Room<'_> {
    fn cancelled(&self) -> bool {
        self.stop.cancelled() || used(self.out) > LARGEST * 2
    }
}

/// How many bytes lie in a folder.
fn used(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => used(&entry.path()),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Takes away what a render left when Sandy itself was killed during it.
fn forget_old(folder: &Path, after: Duration) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age > after);
        if old {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The job, unless this page came from outside: such a page could take other files
/// of the person into the document, where nobody sees them.
fn trusted<'a>(root: &'a Path, page: &Path) -> Option<&'a Path> {
    (!page.starts_with(root.join("attached"))).then_some(root)
}

/// What a page says, among Sandy's own words: short, on one line and in quotes, so
/// that it cannot pass for them.
fn quoted(text: &str) -> String {
    let plain = text.replace(|c: char| c.is_control() || c == '"', " ");
    let mut short: String = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = short.char_indices().nth(120) {
        short.replace_range(end.., "...");
    }
    format!("\"{short}\"")
}

/// What went into it and what the helper found wrong with it, and what to change,
/// for the brain to mend.
fn wrong(info: &Value) -> String {
    let mut text = String::new();
    if let Some(wide) = info["wider"].as_u64() {
        text.push_str(&format!("\nCut at the right: something is {wide} pixels wide, more than the picture. Give it max-width:100% or a smaller width, or ask for a larger width."));
    }
    if let Some(most) = info["tall"].as_u64() {
        text.push_str(&format!("\nCut at the bottom: a picture this wide is at most {most} pixels tall. Make the content shorter, or make a .pdf instead."));
    }
    if info["grown"] == true {
        text.push_str("\nCut at the bottom: parts sized in % or vh of the height grew with the picture. Give them a height in px, or none.");
    }
    if let Some(percent) = info["shrunk"].as_u64() {
        text.push_str(&format!(
            "\nEverything was made smaller, to {percent}% of its normal size, because something is {} pixels wide and a page holds {}. Give it max-width:100% or a smaller width, or use landscape.",
            info["wide"], info["holds"]
        ));
    }
    if info["boxes"] == true {
        text.push_str("\nBoxes in @page such as @bottom-right are not drawn, so their text and page numbers are missing. Write an element with position:fixed and bottom:0 instead: it is on every page, and counter(page) and counter(pages) count in it.");
    }
    if info["selected"] == true {
        text.push_str("\n@page rules with a name or :first, :left or :right are not followed: every page has the paper and margins of the plain @page. For a cover to the edge use @page { margin: 0 } and give the other parts padding; a part on other paper needs a document of its own.");
    }
    if info["numbers"] == true {
        text.push_str("\nPage numbers are wrong: counter(page) and counter(pages) count only in something with position:fixed. Put them in a footer with position:fixed and bottom:0.");
    }
    if let Some(words) = info["unseen"].as_str() {
        text.push_str(&format!("\nSome words do not show, or not whole: {}. Something lies over them, or they have the colour of what is behind them. Give what has position:fixed z-index:-1 to put it behind, or leave it room with padding.", quoted(words)));
    }
    if info["edge"] == true {
        text.push_str("\nText is at the very edge of the paper where a page goes on, and a printer may cut it: a coloured box runs over the end of the page. Give @page a margin, or keep the box on one page with break-inside:avoid.");
    }
    if info["cut"] == true {
        text.push_str("\nThe end of a page cuts through a picture or a line of text: what stands side by side ends at different heights. Put it in rows that end together, with display:grid and grid-template-columns.");
    }
    if info["torn"] == true && info["cut"] != true {
        text.push_str("\nThe end of a page cuts through a box or table that would fit on one page. Where boxes stand side by side, put them in rows that end together, with display:grid and grid-template-columns.");
    }
    if info["rest"] == true {
        text.push_str(
            "\nA box goes on below the last page with nothing more in it. That part was left out. If it is room to write in, give the box break-inside:avoid.",
        );
    }
    if info["columns"] == true {
        text.push_str("\nA block with CSS columns is taller than a page, so its first column goes down all the pages before the second begins. Use a block of columns for each page, or display:grid with grid-template-columns:1fr 1fr.");
    }
    if info["masks"] == true {
        text.push_str("\nA PDF cannot show mask-image, so it was left out. Use border-radius, clip-path or a picture that is see-through itself.");
    }
    if info["gradients"] == true {
        text.push_str("\nGradients with see-through colours or conic-gradient were left out: this computer cannot draw them in a PDF. Use a solid colour, a background of one rgba() colour, or a chart of SVG shapes.");
    }
    if info["blank"] == true {
        text.push_str("\nBlank: nothing shows on it. Check that the page has text or pictures that are not hidden.");
    }
    if info["scripts"] == true {
        text.push_str("\nScripts did not run, so anything they would draw is missing. Write the content without scripts: a chart is shapes in an SVG drawing.");
    }
    let list = |name: &str| info[name].as_array().cloned().unwrap_or_default();
    let loaded: Vec<String> = list("loaded")
        .iter()
        .filter_map(Value::as_str)
        .map(quoted)
        .collect();
    if !loaded.is_empty() {
        let more = info["more"].as_u64().unwrap_or(0);
        text.push_str(&format!(
            "\nLoaded from this job: {}{}.",
            loaded.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        ));
    }
    let refused = list("refused");
    if !refused.is_empty() {
        text.push_str("\nNot loaded:");
    }
    for one in &refused {
        let [address, why] = [0, 1].map(|at| one[at].as_str().unwrap_or_default());
        text.push_str(&format!("\n{}: {why}", quoted(address)));
    }
    text
}

pub(super) fn make_document(
    job: &Job,
    arguments: &Value,
    stop: &dyn Cancellation,
) -> Result<Outcome, String> {
    let name = draft_name(arguments["name"].as_str().ok_or("name is missing.")?)?;
    let kind = extension(Path::new(name));
    if kind != "pdf" && kind != "png" && kind != "mp4" {
        return Err("name ends in .pdf, .png or .mp4.".into());
    }
    if kind != "mp4" && (arguments.get("seconds").is_some() || arguments.get("sound").is_some()) {
        return Err("seconds and sound are only allowed with an .mp4 name.".into());
    }
    let seconds = match arguments.get("seconds") {
        None => 4.0,
        Some(value) => value
            .as_f64()
            .filter(|n| (0.5..=60.0).contains(n))
            .ok_or("seconds must be a number from 0.5 to 60.")?,
    };
    let sound = match arguments.get("sound") {
        None => None,
        Some(value) => {
            let path = value
                .as_str()
                .ok_or("sound must be a readable sound file of this job.")?;
            let file = job.file(path)?;
            fs::File::open(&file)
                .map_err(|_| "sound must be a readable sound file of this job.")?;
            Some(file)
        }
    };
    let paper = match arguments["paper"].as_str() {
        None => "A4",
        Some(paper @ ("A4" | "Letter")) => paper,
        Some(_) => return Err("paper is \"A4\" or \"Letter\".".into()),
    };
    let landscape = arguments["landscape"].as_bool().unwrap_or(false);
    let width = arguments["width"].as_u64().unwrap_or(1200);
    let (html, source) = (arguments["html"].as_str(), arguments["source"].as_str());
    // Held until the page is drawn.
    let written;
    let file = match (html, source) {
        (Some(html), None) => {
            written = tempfile::Builder::new()
                .suffix(".html")
                .tempfile()
                .and_then(|mut file| file.write_all(html.as_bytes()).map(|()| file))
                .map_err(|e| format!("It could not be drawn: {e}"))?;
            written.path().to_path_buf()
        }
        (None, Some(source)) => {
            let file = job.file(source)?;
            if !matches!(extension(&file).as_str(), "html" | "svg") {
                return Err("source is an .html or .svg file.".into());
            }
            file
        }
        _ => return Err("Give either html or source.".into()),
    };
    // out/ and every folder of the name, none of them a link.
    let mut within = String::from("out");
    job.folder_in(&within)?;
    if let Some((folders, _)) = name.rsplit_once('/') {
        for folder in folders.split('/') {
            within = format!("{within}/{folder}");
            job.folder_in(&within)?;
        }
    }
    let path = job.root.join("out").join(name);
    let page = Page {
        file: &file,
        job: trusted(&job.root, &file),
    };
    let (mut info, made) = render(
        page,
        if kind == "mp4" { "pdf" } else { &kind },
        if kind == "mp4" { "Film" } else { paper },
        landscape && kind != "mp4",
        width,
        stop,
    )
    .map_err(|why| {
        // An earlier draft of this name must not pass for what was not made.
        if fs::symlink_metadata(&path).is_ok_and(|found| found.is_file()) {
            format!("{why} out/{name} is still the earlier draft, without this change.")
        } else {
            why
        }
    })?;
    let pages = info["pages"].as_u64().unwrap_or(1);
    let (film, bytes) = if kind == "mp4" {
        // Nobody prints it.
        info["edge"] = false.into();
        if pages > 200 || (pages as f64) * seconds > 600.0 {
            return Err("Film is limited to 200 sheets and 10 minutes.".into());
        }
        let (details, bytes, sheets) =
            film(&made, sound.as_deref(), seconds, stop).map_err(|why| {
                if fs::symlink_metadata(&path).is_ok_and(|found| found.is_file()) {
                    format!("{why} out/{name} is still the earlier draft, without this change.")
                } else {
                    why
                }
            })?;
        (Some((details, sheets)), bytes)
    } else {
        (None, made)
    };
    // Whatever is there, also a link, goes; the new file is not reached through it.
    let _ = fs::remove_file(&path);
    fs::File::create_new(&path)
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|e| format!("{name} could not be saved: {e}"))?;
    let what = if let Some((film, _)) = &film {
        let (long, heard) = (film["seconds"].as_f64(), film["sound"].as_f64());
        let (long, heard) = (long.unwrap_or(0.0), heard.unwrap_or(0.0));
        let sound = if heard == 0.0 {
            "without sound".to_string()
        } else if heard > long + 0.5 {
            format!("with sound: its {heard:.1} seconds fade out where the film ends")
        } else if heard < long - 0.5 {
            format!("with sound for the first {heard:.1} seconds, then silent")
        } else {
            "with sound from beginning to end".to_string()
        };
        format!(
            "{pages} sheets, {long} seconds, {} x {} pixels, {sound}",
            film["width"], film["height"]
        )
    } else if kind == "png" {
        format!("a picture of {} x {} pixels", info["width"], info["height"])
    } else {
        // The page may have asked for a paper of its own.
        format!(
            "{pages} page{}, {} ({} x {} points)",
            if pages == 1 { "" } else { "s" },
            info["paper"].as_str().unwrap_or("a size of its own"),
            info["width"],
            info["height"]
        )
    };
    let mut text = format!("Saved out/{name}: {what}.{}", wrong(&info));
    let pictures = if let Some((_, mut sheets)) = film {
        for (sheet, first) in sheets.iter_mut().zip((1..).step_by(12)) {
            let last = pages.min(first + 11);
            sheet.name = format!("out/{name}, sheets {first} to {last}");
        }
        text.push_str("\nIts sheets come with this, twelve to a picture in rows from left to right. Check them against what was asked.");
        if pages > FILM_SHOWN {
            text.push_str(&format!(
                "\nSheets {} to {pages} are not shown.",
                FILM_SHOWN + 1
            ));
        }
        sheets
    } else {
        let pictures = looks(name, &path, pages.min(SHOWN), stop);
        if !pictures.is_empty() {
            text.push_str("\nHow it looks comes with this. Check it against what was asked.");
        }
        if pages > SHOWN {
            text.push_str(&format!(
                "\nPages {} to {pages} are not shown: read_file with look=true and page=N shows one.",
                SHOWN + 1
            ));
        }
        pictures
    };
    Ok(Outcome::Done {
        text,
        pictures,
        made: vec![name.to_string()],
        unread: Vec::new(),
        web: None,
    })
}

/// How the first pages of a made file look, so that the brain need not ask. The
/// file is made also when it cannot be pictured.
fn looks(name: &str, file: &Path, pages: u64, stop: &dyn Cancellation) -> Vec<Picture> {
    // A thumbnail needs only pixels. Asking for text recognition too could
    // leave a finished PNG waiting for the Mac to prepare its language model.
    let png = extension(file) == "png";
    (1..=pages)
        .filter_map(|page| {
            let (what, number) = if png {
                ("thumbnail", None)
            } else {
                ("look", Some(page))
            };
            let seen = reader::ask(what, file, number, stop).ok()?;
            let mut picture = read::picture(&seen).ok()?;
            picture.name = if png {
                format!("out/{name}")
            } else {
                format!("out/{name}, page {}", seen["page"])
            };
            Some(picture)
        })
        .collect()
}

/// A web page or an SVG drawing as a PNG picture, and what was wrong with it.
/// `job` is where the files it names lie. The page is known by its first
/// element, not its name: a stored file has no ending.
pub(super) fn picture(
    file: &Path,
    job: Option<&Path>,
    stop: &dyn Cancellation,
) -> Result<(Vec<u8>, String), String> {
    let text = fs::read(file).map_err(|e| e.to_string())?;
    let named = tempfile::Builder::new()
        .suffix(if is_svg(&String::from_utf8_lossy(&text)) {
            ".svg"
        } else {
            ".html"
        })
        .tempfile()
        .and_then(|mut named| named.write_all(&text).map(|()| named))
        .map_err(|e| e.to_string())?;
    let page = Page {
        file: named.path(),
        job: job.and_then(|root| trusted(root, file)),
    };
    let (info, bytes) = render(page, "png", "A4", false, 1000, stop)?;
    Ok((bytes, wrong(&info)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Misuse: a sound file that took over the helper left a link instead of a picture,
    // and the file that it led to went to the AI.
    #[test]
    fn a_link_is_no_sheet_of_a_film() {
        let out = tempfile::tempdir().unwrap();
        let sheet = |i: u64| out.path().join(format!("sheets-{i}.jpg"));
        for i in 0..5 {
            fs::write(sheet(i), "sheet").unwrap();
        }
        assert_eq!(sheets(out.path()).len(), 3);
        fs::remove_file(sheet(1)).unwrap();
        std::os::unix::fs::symlink(sheet(0), sheet(1)).unwrap();
        assert_eq!(sheets(out.path()).len(), 1);
    }

    // Fault: a film went on for its whole time while it filled the disk.
    #[test]
    fn a_film_that_fills_the_disk_is_stopped() {
        struct Never;
        impl Cancellation for Never {
            fn cancelled(&self) -> bool {
                false
            }
        }
        let out = tempfile::tempdir().unwrap();
        fs::create_dir(out.path().join("in")).unwrap();
        let file = fs::File::create(out.path().join("in/film")).unwrap();
        let room = Room {
            stop: &Never,
            out: out.path(),
        };
        file.set_len(LARGEST).unwrap();
        assert!(!room.cancelled());
        file.set_len(LARGEST * 3).unwrap();
        assert!(room.cancelled());
    }

    // Use: drawings as programs and drawing apps write them, and web pages.
    #[test]
    fn a_drawing_is_told_from_a_page() {
        for drawing in [
            "<svg/>",
            "\u{feff}<?xml version='1.0'?>\n<!-- made -->\n<!DOCTYPE svg PUBLIC 'x'>\n<svg>",
            "<!DOCTYPE svg PUBLIC 'x' [\n <!ENTITY ns 'http://www.w3.org/2000/svg'>\n]>\n<svg xmlns='&ns;'/>",
        ] {
            assert!(is_svg(drawing), "{drawing}");
        }
        for page in ["<!doctype html><svg/>", "<h1>x</h1><svg/>", "<!-- x", "x"] {
            assert!(!is_svg(page), "{page}");
        }
    }
}
