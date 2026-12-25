//! The general tools on files made here. Every refusal is tried against files,
//! a listener and processes that the test made itself.
use sandy_core::agent::{Call, Outcome, Picture, Tools};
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
            } => (text, pictures, made),
            Outcome::Refused(why) => panic!("{tool} was refused: {why}"),
        }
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

fn zipped(path: &Path, parts: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, xml) in [("[Content_Types].xml", "<Types/>")].iter().chain(parts) {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

const RELS: &str =
    r#"<Relationships><Relationship Id="r1" Target="worksheets/sheet1.xml"/></Relationships>"#;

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
                r#"<worksheet><sheetData><row><c r="A1" t="s"><v>0</v></c><c r="C1" s="1"><v>46381</v></c><c r="D1"><f>SUM(A1:B1)</f></c></row></sheetData></worksheet>"#,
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
    assert!(
        job.read("attached/plan.pptx")
            .contains("[slide 1]\nOpening day")
    );
}

// Use: a person sends many files at once, one of them long.
#[test]
fn many_files_are_read_at_once_and_long_text_goes_on() {
    let job = Job::new()
        .with("attached/a.txt", "a".repeat(29_990))
        .with("attached/b.txt", "the end of the second file");
    let paths = json!(["attached/a.txt", "attached/b.txt"]);
    let first = job.done("read_file", json!({"paths": paths})).0;
    assert!(first.contains("offset=30000"), "no way to go on");
    assert!(!first.contains("the end of the second file"));
    let rest = job
        .done("read_file", json!({"paths": paths, "offset": 30_000}))
        .0;
    assert!(rest.ends_with("the end of the second file\n"), "{rest}");
    let many = vec!["attached/b.txt"; 21];
    job.refused("read_file", json!({"paths": many}));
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
    let open = |name: &str| toolbox.open(&job.path(name));
    assert_eq!(open("out/a.csv").unwrap().media_type, "text/csv");
    for name in ["out/a.pdf", "out/a.docx", "out/a.png", "out/cut.docx"] {
        assert!(open(name).is_err(), "{name}");
    }
    // These get no Open button: opening one can run something.
    for name in ["out/a.sh", "out/a.html"] {
        assert_eq!(open(name).unwrap().media_type, "application/octet-stream");
    }
    std::os::unix::fs::symlink(job.path("out/a.csv"), job.path("out/l.csv")).unwrap();
    assert!(open("out/l.csv").is_err());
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
    use sandy_core::policy::gate::Kind;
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
        });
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

    // Use: a person asks for a document, then about a PDF and a photo of it.
    #[test]
    fn a_script_makes_a_pdf_and_it_is_read_back_as_text_and_pictures() {
        reader();
        let job = Job::new();
        let (text, made) = job.script("javascript", DRAW);
        assert_eq!(made, ["bill.pdf"], "{text}");
        let opened = Toolbox::new().open(&job.path("out/bill.pdf")).unwrap();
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
        let opened = Toolbox::new().open(&job.path("out/photo.png"));
        assert!(opened.is_ok(), "{opened:?}");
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
            let opened = Toolbox::new().open(&job.path(&format!("out/{name}")));
            assert!(opened.is_ok(), "{name}: {opened:?}");
        }
        assert!(job.read("out/b.docx").contains("Meeting on Sunday"));
        assert!(job.read("out/a.rtf").contains("Meeting on Saturday"));
        assert!(job.read("out/a.doc").contains("Meeting on Saturday"));
        let (_, pictures, _) =
            job.done("read_file", json!({"paths": ["out/a.docx"], "look": true}));
        assert_eq!(pictures.len(), 1);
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
}
