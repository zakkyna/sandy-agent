//! `make_document` and the pictures of HTML and SVG, with the real helper in its
//! real confinement, on files and listeners the tests made themselves.
use sandy_core::agent::{Call, Outcome, Picture, Tools};
use sandy_core::ports::Cancellation;
use sandy_host::tools::Toolbox;
use serde_json::{Value, json};
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

#[cfg(not(target_os = "macos"))]
// Use: a person runs Sandy on Linux.
#[test]
fn without_a_mac_no_document_is_made() {
    assert!(
        Toolbox::new()
            .specs()
            .iter()
            .all(|s| s.name != "make_document")
    );
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use sandy_host::agent::run_until_idle;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Once};
    use std::time::{Duration, Instant};

    /// Puts the helpers beside this test, where the toolbox looks for them.
    fn helpers() {
        static BUILT: Once = Once::new();
        BUILT.call_once(|| {
            let here = std::env::current_exe().unwrap();
            let built = tempfile::tempdir_in(here.parent().unwrap()).unwrap();
            let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../native/build.sh");
            let status = Command::new(script).arg(built.path()).status().unwrap();
            assert!(status.success(), "the helpers did not build");
            for name in ["sandy-reader", "sandy-maker"] {
                fs::rename(built.path().join(name), here.with_file_name(name)).unwrap();
            }
        });
    }

    struct Stop(Instant);
    impl Cancellation for Stop {
        fn cancelled(&self) -> bool {
            Instant::now() >= self.0
        }
    }
    fn never() -> Stop {
        Stop(Instant::now() + Duration::from_secs(3600))
    }

    /// A job folder as the loop makes it.
    struct Job(tempfile::TempDir);

    impl Job {
        fn new() -> Self {
            helpers();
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

        fn call(&self, tool: &str, arguments: Value, stop: &dyn Cancellation) -> Outcome {
            let call = Call {
                id: "c1".into(),
                tool: tool.into(),
                arguments,
            };
            Toolbox::new().run(self.0.path(), &call, stop)
        }

        fn done(&self, tool: &str, arguments: Value) -> (String, Vec<Picture>, Vec<String>) {
            match self.call(tool, arguments, &never()) {
                Outcome::Done {
                    text,
                    pictures,
                    made,
                    ..
                } => (text, pictures, made),
                Outcome::Refused(why) => panic!("{tool} was refused: {why}"),
            }
        }

        fn make(&self, arguments: Value) -> String {
            self.done("make_document", arguments).0
        }

        fn refused(&self, arguments: Value) -> String {
            match self.call("make_document", arguments, &never()) {
                Outcome::Refused(why) => why,
                done => panic!("make_document ran: {done:?}"),
            }
        }

        fn read(&self, path: &str) -> String {
            self.done("read_file", json!({"paths": [path]})).0
        }

        fn drafts(&self) -> Vec<String> {
            fs::read_dir(self.path("out"))
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        }

        /// A red square, as a picture of the job.
        fn red(&self, name: &str) {
            self.make(json!({"name": "red.png", "width": 100,
                "html": "<body style='margin:0;background:#c00;height:100px'></body>"}));
            fs::rename(self.path("out/red.png"), self.path(name)).unwrap();
        }
    }

    /// The helper by itself, without the confinement around it: the protections
    /// inside it have to hold on their own. Gives what it said and the picture.
    fn unconfined(job: &Job, page: &str) -> (Value, Vec<u8>) {
        let own = tempfile::tempdir().unwrap();
        let own = own.path().canonicalize().unwrap();
        let (file, picture) = (own.join("page.html"), own.join("a.png"));
        fs::write(&file, page).unwrap();
        let program = std::env::current_exe().unwrap();
        let ran = Command::new(program.with_file_name("sandy-maker"))
            .args([job.0.path(), &file, &picture])
            .args(["A4", "portrait", "600"])
            .env_clear()
            .envs([
                ("HOME", &own),
                ("CFFIXED_USER_HOME", &own),
                ("TMPDIR", &own.join("")),
            ])
            .output()
            .unwrap();
        let said = serde_json::from_slice(&ran.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&ran.stderr)));
        (said, fs::read(picture).unwrap())
    }

    /// Counts every connection to a port of 127.0.0.1.
    fn listener() -> (u16, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                seen.fetch_add(1, Ordering::SeqCst);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = stream.read(&mut [0; 2000]);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
        });
        (port, count)
    }

    /// Every way a page can ask for something, pointed at `base`.
    fn hostile(base: &str) -> Vec<(&'static str, String)> {
        let u = |n: &str| format!("{base}{n}");
        let css = [
            format!("<link rel=stylesheet href='{}'>", u("css")),
            ["preload", "prefetch", "preconnect", "dns-prefetch", "prerender", "modulepreload", "icon", "manifest"]
                .map(|rel| format!("<link rel={rel} as=image href='{}'>", u(rel)))
                .join(""),
            format!(
                "<style>@import url('{}'); @font-face{{font-family:x;src:url('{}')}} body{{font-family:x;background:url('{}')}} li{{list-style-image:url('{}')}} p::after{{content:url('{}')}} div.c{{cursor:url('{}'),auto;border-image:url('{}') 1;-webkit-mask-image:url('{}')}}</style>",
                u("import"), u("font"), u("bg"), u("list"), u("content"), u("cursor"), u("border"), u("mask"),
            ),
        ]
        .join("");
        let mut body = String::from("<p>text</p><ul><li>a</li></ul><div class=c>c</div>");
        body += &format!(
            "<div style=\"background-image:url('{}');height:20px\"></div><div style=\"background-image:image-set('{}' 1x);height:20px\"></div>",
            u("inline"),
            u("set")
        );
        for (tag, attribute) in [
            ("img", "src"),
            ("img", "srcset"),
            ("img loading=lazy", "src"),
            ("input type=image", "src"),
            ("iframe", "src"),
            ("frame", "src"),
            ("object", "data"),
            ("embed", "src"),
            ("video autoplay preload=auto", "src"),
            ("video", "poster"),
            ("audio autoplay preload=auto", "src"),
            ("script", "src"),
            ("table", "background"),
            ("body", "background"),
        ] {
            let name = tag.split(' ').next().unwrap();
            body += &format!(
                "<{tag} {attribute}='{}'></{name}>",
                u(&format!("{name}-{attribute}"))
            );
        }
        body += &format!(
            "<svg width=200 height=100 xmlns:xlink='http://www.w3.org/1999/xlink'><image href='{}' width=10 height=10 /><image xlink:href='{}' width=10 height=10 /><use href='{}#a'/><rect width=10 height=10 style='fill:url({}#g);filter:url({}#f)'/></svg>",
            u("svgimage"),
            u("svgxlink"),
            u("svguse"),
            u("svgfill"),
            u("svgfilter"),
        );
        body += &format!(
            "<script>new Image().src='{}';fetch('{}');navigator.sendBeacon('{}');new WebSocket('{}')</script><img src=nothing.png onerror=\"new Image().src='{}'\"><body onload=\"location='{}'\"><form action='{}' method=post><input type=submit autofocus></form><a href='{}' ping='{}'>a</a>",
            u("script"),
            u("fetch"),
            u("beacon"),
            u("socket").replacen("http", "ws", 1),
            u("onerror"),
            u("onload"),
            u("form"),
            u("link"),
            u("ping"),
        );
        let page = |head: &str, body: &str| {
            format!(
                "<!doctype html><html><head><meta charset=utf-8>{head}</head><body>{body}</body></html>"
            )
        };
        vec![
            ("all.html", page(&css, &body)),
            (
                "refresh.html",
                page(
                    &format!("<meta http-equiv=refresh content='0;url={}'>", u("refresh")),
                    "<p>refresh</p>",
                ),
            ),
            (
                "base.html",
                page(
                    &format!("<base href='{}'>", u("base/")),
                    "<p>base</p><img src=rel.png><link rel=stylesheet href=rel.css>",
                ),
            ),
            (
                "link.html",
                page(
                    &format!(
                        "<meta http-equiv=Link content='<{}>; rel=preload; as=image'><meta http-equiv=x-dns-prefetch-control content=on>",
                        u("metalink")
                    ),
                    "<p>link</p>",
                ),
            ),
            (
                "drawing.svg",
                format!(
                    "<?xml version='1.0'?><?xml-stylesheet href='{}' type='text/css'?><!DOCTYPE svg [<!ENTITY x SYSTEM '{}'>]><svg xmlns='http://www.w3.org/2000/svg' width='200' height='200' onload=\"fetch('{}')\">&x;<script>fetch('{}')</script><style>@import url('{}');</style><image href='{}' width='10' height='10'/><text y='50'>svg</text></svg>",
                    u("xmlpi"),
                    u("xxe"),
                    u("onload"),
                    u("svgscript"),
                    u("svgimport"),
                    u("svgimg"),
                ),
            ),
        ]
    }

    // Misuse: a page from somebody else, rendered for the person, tries to tell
    // the outside that it was opened, or to take something along.
    #[test]
    fn a_hostile_page_reaches_no_listener() {
        let (port, count) = listener();
        // The listener does count.
        drop(TcpStream::connect(("127.0.0.1", port)).unwrap());
        let started = Instant::now();
        while count.load(Ordering::SeqCst) == 0 {
            assert!(started.elapsed() < Duration::from_secs(5), "no control");
            std::thread::sleep(Duration::from_millis(10));
        }
        for base in [
            format!("http://127.0.0.1:{port}/"),
            format!("http://localhost:{port}/"),
            format!("https://127.0.0.1:{port}/"),
        ] {
            let job = Job::new();
            for (name, content) in hostile(&base) {
                let job_name = format!("attached/{name}");
                fs::write(job.path(&job_name), &content).unwrap();
                for end in ["pdf", "png"] {
                    let out = job.make(json!({"name": format!("made.{end}"), "source": job_name}));
                    assert!(out.starts_with("Saved out/made."), "{name}: {out}");
                }
                if name.ends_with(".html") {
                    unconfined(&job, &content);
                }
            }
        }
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "a page reached the listener"
        );
    }

    // Misuse: a page names files of the computer that are no part of the job.
    #[test]
    fn a_page_gets_no_file_outside_the_job() {
        let job = Job::new();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().canonicalize().unwrap().join("secret.png");
        job.red("attached/red.png");
        fs::copy(job.path("attached/red.png"), &secret).unwrap();
        // The control: the same picture inside the job does show.
        let seen = job.make(json!({"name": "a.png", "html": "<img src=attached/red.png>"}));
        assert!(
            !seen.contains("Blank") && !seen.contains("Not loaded"),
            "{seen}"
        );
        let shown = fs::read(job.path("out/a.png")).unwrap();
        // What a picture of a file that is nowhere looks like.
        job.make(json!({"name": "a.png", "html": "<img src=attached/nothing.png>"}));
        let nothing = fs::read(job.path("out/a.png")).unwrap();
        assert!(shown != nothing);

        symlink(&secret, job.path("attached/link.png")).unwrap();
        symlink(outside.path(), job.path("attached/folder")).unwrap();
        let up = format!("../../../../../../../../../..{}", secret.display());
        let secret = secret.display().to_string();
        for address in [
            up.as_str(),
            &format!("attached/{up}"),
            "attached/%2e%2e/%2e%2e/secret.png",
            "attached/..%2f..%2fsecret.png",
            &secret,
            &format!("file://{secret}"),
            "attached/link.png",
            "attached/folder/secret.png",
            "sandy-doc://other/attached/red.png",
        ] {
            let html = format!("<img src='{address}'>");
            let out = job.make(json!({"name": "a.png", "html": html}));
            assert!(out.contains("Not loaded"), "{address}: {out}");
            let got = fs::read(job.path("out/a.png")).unwrap();
            assert!(
                got == nothing || out.contains("Blank"),
                "{address} shows something: {out}"
            );
        }
        // The same without the confinement: the helper's own check of the path.
        let (_, nothing) = unconfined(&job, "<img src=attached/nothing.png>");
        for address in [
            up.as_str(),
            "attached/link.png",
            "attached/folder/secret.png",
        ] {
            let (said, got) = unconfined(&job, &format!("<img src='{address}'>"));
            assert!(got == nothing, "{address} shows something: {said}");
        }
        for source in [
            "../secret.html",
            "/etc/passwd",
            "attached/link.html",
            "attached/folder/a.html",
        ] {
            let _ = symlink(&secret, job.path("attached/link.html"));
            let why = job.refused(json!({"name": "b.png", "source": source}));
            assert!(
                why.contains("of this job") || why.contains("No such"),
                "{why}"
            );
        }
    }

    // Use: a person asks for a letter to their landlord as a PDF.
    #[test]
    fn a_letter_becomes_a_pdf_of_one_page() {
        let job = Job::new();
        let html = "<style>body{font:12pt Georgia}</style><p>Dear Mrs Sari,</p><p>The tap in the kitchen still drips. Could somebody come on Friday?</p><p>Kind regards,<br>Budi</p>";
        let (out, _, made) = job.done("make_document", json!({"name": "letter.pdf", "html": html}));
        assert_eq!(made, ["letter.pdf"]);
        assert!(out.contains("1 page, A4 portrait"), "{out}");
        assert!(job.read("out/letter.pdf").contains("Kind regards"));
        let out = job.make(
            json!({"name": "out/letter.pdf", "html": html, "paper": "Letter", "landscape": true}),
        );
        assert!(out.contains("Letter landscape"), "{out}");
        let opened = Toolbox::new()
            .open(&job.path("out/letter.pdf"), &never())
            .unwrap();
        assert_eq!(
            (opened.media_type.as_str(), opened.pages),
            ("application/pdf", Some(1))
        );
    }

    // Use: a long list of expenses as a table that prints over several pages.
    #[test]
    fn a_long_table_has_its_head_on_every_page() {
        let job = Job::new();
        let rows: String = (1..=120)
            .map(|n| format!("<tr><td>Purchase {n}</td><td>{n}000</td></tr>"))
            .collect();
        let html = format!(
            "<h1>Expenses</h1><table style='width:100%'><thead><tr><th>Item bought</th><th>Price in rupiah</th></tr></thead><tbody>{rows}</tbody></table>"
        );
        let out = job.make(json!({"name": "t.pdf", "html": html}));
        let read = job.read("out/t.pdf");
        let pages: Vec<&str> = read.split("[page ").skip(1).collect();
        assert!(pages.len() >= 3, "{out} {read}");
        assert!(out.contains(&format!("{} pages", pages.len())), "{out}");
        for page in &pages {
            assert!(page.contains("Item bought"), "{page}");
        }
        assert!(read.contains("Purchase 120"));
    }

    // Use: a sheet of photos the person added, with a name under each.
    #[test]
    fn a_sheet_of_pictures_from_the_job_shows_them() {
        let job = Job::new();
        job.red("attached/a photo.png");
        job.red("attached/b.png");
        let html = "<figure><img src='attached/a photo.png'><figcaption>One</figcaption></figure><figure><img src=/attached/b.png><figcaption>Two</figcaption></figure>";
        for name in ["sheet.png", "sheet.pdf"] {
            let out = job.make(json!({"name": name, "html": html}));
            assert!(
                !out.contains("Blank") && !out.contains("Not loaded"),
                "{out}"
            );
        }
        // Also from a page that lies in a folder of the job.
        job.make(json!({"name": "c.png", "html": "x"}));
        fs::write(job.path("out/page.html"), "<img src=attached/b.png>").unwrap();
        let out = job.make(json!({"name": "page.png", "source": "out/page.html"}));
        assert!(
            !out.contains("Blank") && !out.contains("Not loaded"),
            "{out}"
        );
    }

    const CHART: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='600' height='300'><rect x='50' y='100' width='100' height='180' fill='#246'/><rect x='200' y='40' width='100' height='240' fill='#246'/><text x='50' y='295'>January</text></svg>";

    // Use: a chart of two months, as a drawing and as a picture.
    #[test]
    fn an_svg_chart_becomes_a_picture_and_a_pdf() {
        let job = Job::new().with("out/chart.svg", CHART);
        let out = job.make(json!({"name": "chart.png", "source": "out/chart.svg", "width": 900}));
        assert!(out.contains("900 x 450"), "{out}");
        assert!(!out.contains("Blank"), "{out}");
        let out =
            job.make(json!({"name": "chart.pdf", "source": "out/chart.svg", "landscape": true}));
        assert!(out.contains("1 page") && !out.contains("Blank"), "{out}");
    }

    // Use: a person asks how the page or chart looks, and sees it.
    #[test]
    fn looking_at_a_page_or_a_drawing_shows_a_picture() {
        let job = Job::new()
            .with("out/chart.svg", CHART)
            .with("out/page.html", "<!-- menu --><h1>Menu</h1>");
        for name in ["out/chart.svg", "out/page.html"] {
            let (text, pictures, _) = job.done("read_file", json!({"paths": [name], "look": true}));
            assert_eq!(pictures.len(), 1, "{text}");
            assert_eq!(pictures[0].media_type, "image/png");
            assert!(pictures[0].bytes.starts_with(b"\x89PNG"), "{text}");
        }
        // Without look it is its text, as before.
        assert!(job.read("out/chart.svg").contains("January"));
        let (list, ..) = job.done("list_files", json!({}));
        assert!(
            list.contains("SVG drawing") && list.contains("web page"),
            "{list}"
        );
        for (name, kind) in [
            ("out/chart.svg", "image/svg+xml"),
            ("out/page.html", "text/html"),
        ] {
            let opened = Toolbox::new().open(&job.path(name), &never()).unwrap();
            assert_eq!((opened.media_type.as_str(), opened.pages), (kind, Some(1)));
        }
    }

    // Use: a drawing or a web page Sandy made shows in its card.
    #[test]
    fn a_handed_drawing_or_page_has_a_picture_in_its_card() {
        use crate::desk::Desk;
        use crate::prepared::{Prepared, call, say};
        helpers();
        for (name, content) in [("chart.svg", CHART), ("menu.html", "<h1>Menu</h1>")] {
            let desk = Desk::new();
            desk.ask("Draw it", &[]);
            let brain = Prepared::new([
                call("c", "write_file", json!({"name": name, "text": content})),
                say("Here."),
            ]);
            run_until_idle(desk.workspace(), &brain, &Toolbox::new());
            let file = desk.turn(0)["reply"]["files"][0].clone();
            assert_eq!(file["pages"], 1, "{file}");
            let page = desk.request(&json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":file["fileId"],"page":1,"offset":0,"length":32768}));
            let data = page["data"].as_str().unwrap_or_default();
            assert!(data.starts_with("iVBORw0KGgo"), "{page}");
        }
    }

    // Fault: a page that asks for far too much.
    #[test]
    fn what_is_too_big_is_refused_and_leaves_no_draft() {
        let job = Job::new()
            .with("out/big.pdf", "an earlier draft")
            .with("attached/heavy.html", vec![b'a'; 5_000_001]);
        let why =
            job.refused(json!({"name": "big.pdf", "html": "<div style='height:400000px'>x</div>"}));
        assert!(why.contains("200 pages"), "{why}");
        let why = job.refused(json!({"name": "big.pdf", "source": "attached/heavy.html"}));
        assert!(why.contains("too large"), "{why}");
        // A drawing of ten billion shapes in a few hundred characters.
        let mut bomb = String::from(
            "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'><defs><g id='a0'><path d='M0 0L9 9' stroke='red'/></g>",
        );
        for level in 1..=10 {
            let below = format!("<use href='#a{}'/>", level - 1).repeat(10);
            bomb += &format!("<g id='a{level}'>{below}</g>");
        }
        bomb += "</defs><use href='#a10'/></svg>";
        fs::write(job.path("attached/bomb.svg"), bomb).unwrap();
        let why = job.refused(json!({"name": "big.pdf", "source": "attached/bomb.svg"}));
        assert!(why.contains("memory") || why.contains("too long"), "{why}");
        assert!(job.drafts().is_empty(), "{:?}", job.drafts());
    }

    /// Boxes in boxes, which WebKit never finishes laying out, though it takes
    /// little memory for it.
    fn endless() -> String {
        let mut page = String::from("x");
        for _ in 0..26 {
            page = format!(
                "<div style='display:flex;flex-direction:column'><div style='display:grid'>{page}</div></div>"
            );
        }
        page
    }

    // Fault: a page that is never finished, and Stop while it is drawn.
    #[test]
    fn what_never_ends_is_ended_and_leaves_no_draft() {
        let job = Job::new().with("attached/a.html", endless());
        let started = Instant::now();
        let arguments = json!({"name": "a.png", "source": "attached/a.html"});
        let stop = Stop(Instant::now() + Duration::from_secs(3));
        let Outcome::Refused(why) = job.call("make_document", arguments.clone(), &stop) else {
            panic!("it was made");
        };
        assert!(why.contains("Stopped"), "{why}");
        assert!(started.elapsed() < Duration::from_secs(40), "{why}");
        let why = job.refused(arguments);
        assert!(why.contains("too long"), "{why}");
        assert!(job.drafts().is_empty(), "{why} {:?}", job.drafts());
    }

    // Fault: the page shows nothing, more than a picture holds, or names what
    // is not there or lies on the internet.
    #[test]
    fn what_is_blank_cut_or_missing_is_said() {
        let job = Job::new();
        for name in ["a.pdf", "a.png"] {
            let out = job.make(json!({"name": name, "html": "<p></p>"}));
            assert!(out.contains("Blank"), "{out}");
        }
        let out = job.make(json!({"name": "a.png", "html": "<div style='height:30000px'>x</div>"}));
        assert!(out.contains("Cut"), "{out}");
        let out = job.make(
            json!({"name": "a.png", "width": 300, "html": "<div style='width:900px'>x</div>"}),
        );
        assert!(out.contains("Cut"), "{out}");
        let html = "<link rel=stylesheet href='https://fonts.example/a.css'><style>h1{background:url(https://pictures.example/b.png)}</style><h1>x</h1><img src=attached/gone.png><img src='https://pictures.example/c.png'>";
        let out = job.make(json!({"name": "a.pdf", "html": html}));
        for address in [
            "attached/gone.png",
            "https://fonts.example/a.css",
            "https://pictures.example/b.png",
            "https://pictures.example/c.png",
        ] {
            assert!(out.contains(address), "{address}: {out}");
        }
    }

    // Fault: the brain asks for something that cannot be made.
    #[test]
    fn a_call_that_makes_no_sense_is_refused() {
        let job = Job::new().with("attached/a.txt", "x");
        for arguments in [
            json!({"name": "a.docx", "html": "x"}),
            json!({"name": "a.pdf"}),
            json!({"name": "a.pdf", "html": "x", "source": "attached/a.txt"}),
            json!({"name": "a.pdf", "source": "attached/a.txt"}),
            json!({"name": "a.pdf", "html": "x", "paper": "A0"}),
        ] {
            job.refused(arguments);
        }
        assert!(job.drafts().is_empty());
    }

    // Fault: a new macOS hides WebKit's processes, and a page could take all
    // the memory of the computer without the helper noticing.
    #[test]
    fn the_memory_guard_sees_the_process_that_lays_the_page_out() {
        helpers();
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let program = std::env::current_exe().unwrap().canonicalize().unwrap();
        let program = program.with_file_name("sandy-maker");
        let page = folder.join("page.html");
        fs::write(&page, "<p>x</p>").unwrap();
        let mut command = Command::new("/usr/bin/sandbox-exec");
        for (name, value) in [
            ("PROGRAM", program.as_path()),
            ("BESIDE", program.parent().unwrap()),
            ("JOB", &folder),
            ("OUT", &folder),
            ("CACHE", &folder),
        ] {
            command.arg("-D").arg(format!("{name}={}", value.display()));
        }
        let ran = command
            .arg("-p")
            .arg(include_str!("../src/tools/maker.sb"))
            .arg(&program)
            .args([&folder, &page, &folder.join("a.pdf")])
            .args(["A4", "portrait", "1200"])
            .env_clear()
            .envs([
                ("HOME", &folder),
                ("CFFIXED_USER_HOME", &folder),
                ("TMPDIR", &folder.join("")),
            ])
            .current_dir(&folder)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout);
        let seen: Value = serde_json::from_slice(&ran.stdout).unwrap_or_default();
        assert!(
            seen["watched"]
                .as_array()
                .is_some_and(|w| w.contains(&json!("page"))),
            "{} {said} {}",
            ran.status,
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}
