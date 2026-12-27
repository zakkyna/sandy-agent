//! The program as the app starts it, with the real tools and the real brain
//! adapter, against a pretend maker. Programs run on a Mac only.
#![cfg(target_os = "macos")]
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[path = "common/maker.rs"]
mod maker;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
#[path = "common/process.rs"]
mod process;
#[path = "common/upload.rs"]
mod upload;

use maker::Maker;
use prepared::{call, say};

const BILL: &[u8] = b"item,price\nrent,4815\n";

/// One host process on a workspace, killed outright when it goes.
struct Host {
    child: Child,
    socket: String,
}
impl Host {
    fn start(workspace: &Path, runtime: &Path, brain: &str) -> Self {
        Self::run(&std::env::current_exe().unwrap(), workspace, runtime, brain)
    }
    fn run(program: &Path, workspace: &Path, runtime: &Path, brain: &str) -> Self {
        Self::run_with(program, workspace, runtime, brain, &std::env::temp_dir())
    }
    /// `temp` is where the program keeps what it can make again.
    fn run_with(
        program: &Path,
        workspace: &Path,
        runtime: &Path,
        brain: &str,
        temp: &Path,
    ) -> Self {
        let (child, socket) = process::start(
            Command::new(program).env("TMPDIR", temp),
            workspace,
            runtime,
            sandy_host::brains::Simulation::Local,
            brain,
        );
        Self { child, socket }
    }
    fn send(&self, request: &Value) -> Value {
        let mut stream = UnixStream::connect(&self.socket).unwrap();
        writeln!(stream, "{request}").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn turns(&self) -> Vec<Value> {
        let chat = self.send(
            &json!({"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}),
        );
        chat["chat"]["turns"].as_array().unwrap().clone()
    }
    /// Sends a message with a file.
    fn ask(&self) {
        let put = self.send(&upload::put("bill", BILL, 0, BILL.len()));
        assert_eq!(put["input"]["state"], "available", "{put}");
        let sent = self.send(&upload::message("cmd1", "Total it", Some(("bill", BILL))));
        assert_eq!(sent["status"], "ok", "{sent}");
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until<T>(what: &str, found: impl FnMut() -> Option<T>) -> T {
    // Longer than the reader's own limit: the first text recognition on a busy
    // Mac can be slow.
    until_within(Duration::from_secs(150), what, found)
}

fn until_within<T>(limit: Duration, what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + limit;
    loop {
        if let Some(found) = found() {
            return found;
        }
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The number the running script wrote down: that of its sleeping child.
fn sleeper(workspace: &Path) -> u32 {
    until("the program runs", || {
        let jobs = std::fs::read_dir(workspace.join("jobs")).ok()?;
        jobs.flatten().find_map(|job| {
            let text = std::fs::read_to_string(job.path().join("work/pid")).ok()?;
            text.strip_suffix('\n')?.parse().ok()
        })
    })
}

fn alive(pid: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// Sleeps the first time it runs; the next time it makes the answer file. Both
/// times it tries to change what the person gave.
const SCRIPT: &str = "echo changed >> attached/bill.csv
if [ -e work/ran ]; then
  echo 4815 > out/total.txt
else
  : > work/ran
  /bin/sleep 60 &
  echo $! > work/pid
  wait
fi";

fn folders() -> (tempfile::TempDir, PathBuf, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    // A socket path has to be short.
    let runtime = tempfile::tempdir_in("/tmp").unwrap();
    std::fs::set_permissions(runtime.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    (temp, workspace, runtime)
}

fn program() -> Maker {
    Maker::start([
        call(
            "c1",
            "run_program",
            json!({"language":"shell","code":SCRIPT}),
        ),
        say("The total is 4815."),
    ])
}

// Fault: the program is killed while a script of the brain runs, and is started
// again.
#[test]
fn a_host_killed_while_a_program_runs_ends_with_one_answer_and_one_file() {
    let maker = program();
    let (_temp, workspace, runtime) = folders();
    let first = Host::start(&workspace, runtime.path(), &maker.url);
    first.ask();
    let asleep = sleeper(&workspace);
    drop(first);
    assert!(alive(asleep), "the script outlives the killed host");
    let second = Host::start(&workspace, runtime.path(), &maker.url);
    let turns = until("the answer", || {
        let turns = second.turns();
        (turns[0]["work"]["state"] == "finished").then_some(turns)
    });
    assert_eq!(turns.len(), 1);
    assert_eq!(turns[0]["reply"]["text"], "The total is 4815.");
    let files = turns[0]["reply"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(
        (&files[0]["name"], &files[0]["version"]),
        (&json!("total.txt"), &json!(1))
    );
    let stored = workspace.join("files/objects").join(upload::hex(BILL));
    assert_eq!(std::fs::read(stored).unwrap(), BILL);
    assert_eq!(maker.requests().len(), 2);
    assert!(!alive(asleep), "what the killed host left running ended");
}

// Use: the person presses Stop while a script runs.
#[test]
fn stop_ends_a_running_program() {
    let maker = program();
    let (_temp, workspace, runtime) = folders();
    let host = Host::start(&workspace, runtime.path(), &maker.url);
    host.ask();
    let asleep = sleeper(&workspace);
    let work = host.turns()[0]["work"].clone();
    let stopped = host.send(&json!({"protocol":{"major":1,"minor":0},"operation":"ControlWork","commandId":"stop","authorityGeneration":"1","workId":work["workId"],"expectedRevision":work["revision"],"control":"stop"}));
    assert_eq!(stopped["status"], "ok", "{stopped}");
    until("the program ends", || (!alive(asleep)).then_some(()));
    assert_eq!(host.turns()[0]["work"]["state"], "stopped");
    assert_eq!(maker.requests().len(), 1);
}

// Fault: the program is killed while a script runs, and the person has stopped
// the job by the time it goes on. What was left running ends all the same.
#[test]
fn what_a_killed_host_left_running_ends_also_when_the_job_is_over() {
    let maker = program();
    let (_temp, workspace, runtime) = folders();
    let first = Host::start(&workspace, runtime.path(), &maker.url);
    first.ask();
    let asleep = sleeper(&workspace);
    drop(first);
    assert!(alive(asleep), "the script outlives the killed host");
    rusqlite::Connection::open(workspace.join("state/workspace.db"))
        .unwrap()
        .execute("UPDATE work SET state='stopped'", [])
        .unwrap();
    let _second = Host::start(&workspace, runtime.path(), &maker.url);
    until("the leftover ends", || (!alive(asleep)).then_some(()));
    assert_eq!(maker.requests().len(), 1);
}

/// A one page PDF that says "Invoice total 4815 euro".
fn invoice() -> Vec<u8> {
    let words = "BT /F1 36 Tf 60 700 Td (Invoice total 4815 euro) Tj ET";
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>".into(),
        format!("<</Length {}>>stream\n{words}\nendstream", words.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
    ];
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

fn ran(command: &mut Command) {
    let output = command.output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
}

// Use: the installed app, whose program and reader lie inside it, reads a PDF
// and a picture for a workspace below a folder with a space in its name.
#[test]
fn the_pair_inside_an_app_reads_a_pdf_and_a_picture() {
    let (temp, _, runtime) = folders();
    let inside = temp.path().join("Sandy.app/Contents/MacOS");
    let helpers = temp.path().join("Sandy.app/Contents/Helpers");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir(&helpers).unwrap();
    let program = inside.join("sandy-host");
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    ran(Command::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../native/build.sh"
    ))
    .arg(&helpers));
    let pdf = temp.path().join("bill.pdf");
    let png = temp.path().join("photo.png");
    std::fs::write(&pdf, invoice()).unwrap();
    ran(Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(&pdf)
        .arg("--out")
        .arg(&png));
    let maker = Maker::start([
        call(
            "c1",
            "read_file",
            json!({"paths":["attached/bill.pdf","attached/photo.png"]}),
        ),
        say("Read."),
    ]);
    let workspace = temp.path().join("Application Support/workspace");
    std::fs::create_dir(workspace.parent().unwrap()).unwrap();
    let host = Host::run(&program, &workspace, runtime.path(), &maker.url);
    let mut request = upload::message("cmd1", "Read both", None);
    for (item, name, bytes) in [
        ("i1", "bill.pdf", invoice()),
        ("i2", "photo.png", std::fs::read(&png).unwrap()),
    ] {
        for offset in (0..bytes.len()).step_by(32768) {
            let end = bytes.len().min(offset + 32768);
            let mut put = upload::put(item, &bytes, offset, end);
            put["name"] = name.into();
            assert_eq!(host.send(&put)["status"], "ok");
        }
        let mut part = upload::attachment(item, &bytes);
        part["name"] = name.into();
        request["parts"].as_array_mut().unwrap().push(part);
    }
    assert_eq!(host.send(&request)["status"], "ok");
    until("the answer", || {
        (host.turns()[0]["work"]["state"] == "finished").then_some(())
    });
    let asked = maker.requests()[1].json();
    let read = asked["input"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["type"] == "function_call_output" && item["call_id"] == "c1")
        .unwrap()["output"]
        .to_string();
    let (of_pdf, of_picture) = read.split_once("== attached/photo.png").unwrap();
    assert!(of_pdf.contains("Invoice total 4815 euro"), "{read}");
    assert!(of_picture.contains("Invoice total 4815 euro"), "{read}");
}

// Use: a person gets a made PDF and sees its first page on the card.
#[test]
fn the_card_of_a_made_pdf_gets_a_picture_of_its_page() {
    let (temp, workspace, runtime) = folders();
    // The reader lies beside the program, as in a build.
    let program = temp.path().join("sandy-host");
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    ran(Command::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../native/build.sh"
    ))
    .arg(temp.path()));
    let maker = Maker::start([
        call(
            "c1",
            "run_program",
            json!({"language":"shell","code":"cp attached/bill.pdf out/copy.pdf"}),
        ),
        say("Made."),
    ]);
    let host = Host::run(&program, &workspace, runtime.path(), &maker.url);
    let bytes = invoice();
    let mut put = upload::put("i1", &bytes, 0, bytes.len());
    put["name"] = "bill.pdf".into();
    assert_eq!(host.send(&put)["status"], "ok");
    let mut part = upload::attachment("i1", &bytes);
    part["name"] = "bill.pdf".into();
    let mut request = upload::message("cmd1", "Copy it", None);
    request["parts"].as_array_mut().unwrap().push(part);
    assert_eq!(host.send(&request)["status"], "ok");
    let file = until("the answer", || {
        let turn = host.turns().remove(0);
        (turn["work"]["state"] == "finished").then(|| turn["reply"]["files"][0].clone())
    });
    assert_eq!(file["pages"], 1, "{file}");
    let page = host.send(&json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile","fileId":file["fileId"],"page":1,"offset":0,"length":32768}));
    // The start of a PNG, as base64.
    let data = page["data"].as_str().unwrap_or_default();
    assert!(data.starts_with("iVBORw0KGgo"), "{page}");
}

/// Whether a reader is at work on the picture the program reads for itself.
fn warming(temp: &Path) -> bool {
    Command::new("/usr/bin/pgrep")
        .arg("-f")
        .arg(temp.join("sandy-reader/warm.png"))
        .stdout(Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// A fresh installation with the app open. Like SocketHost, the app keeps its
/// connection between requests. Without it the idle host quits after a minute,
/// sometimes in the middle of the first reading or its retry.
fn installed(temp: &Path, runtime: &Path, brain: &str) -> (Host, UnixStream) {
    // The test executable lives in a different directory from the host
    // built by Cargo. Keep its reader beside it, just as in the app.
    let beside = temp.join("program");
    let program = beside.join("sandy-host");
    if !program.exists() {
        std::fs::create_dir(&beside).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
        let reader = Path::new(env!("CARGO_BIN_EXE_sandy-host")).with_file_name("sandy-reader");
        std::fs::copy(reader, beside.join("sandy-reader")).unwrap();
    }
    let host = Host::run_with(&program, &temp.join("workspace"), runtime, brain, temp);
    let app = UnixStream::connect(&host.socket).unwrap();
    (host, app)
}

fn wait_for_warm_reading(path: &Path) {
    // Warming can retry after 30 s. The usual 150 s stopped the test while a
    // retry was still running. Budget five observed cold starts of up to 130 s,
    // the initial delay and four pauses, with a minute to spare on a busy Mac.
    let budget = Duration::from_secs(5 * 130 + 3 + 4 * 30 + 60);
    until_within(budget, "it has read its own picture", || {
        // The file is there a moment before what it says.
        std::fs::read(path).ok().filter(|said| !said.is_empty())
    });
}

// Use: the first photo of a person after an installation waited for macOS to
// build its model of text recognition, 6 to 130 s on this Mac, and the reader is
// stopped at 120 s. The program reads a small picture of its own soon after it
// starts, once for each version.
#[test]
fn a_new_installation_reads_a_picture_of_its_own_once() {
    let (temp, _, runtime) = folders();
    let temp = temp.path().canonicalize().unwrap();
    let maker = Maker::start([]);
    let (host, app) = installed(&temp, runtime.path(), &maker.url);
    let done = temp.join("sandy-reader/warmed");
    wait_for_warm_reading(&done);
    let written = || std::fs::metadata(&done).unwrap().modified().unwrap();
    let first = written();
    drop((app, host));
    let (_host, _app) = installed(&temp, runtime.path(), &maker.url);
    // Longer than the program waits before it reads.
    std::thread::sleep(Duration::from_secs(6));
    assert_eq!(written(), first);
    assert!(maker.requests().is_empty());
}

// Fault: found on 27 December 2026. On a busy Mac the first reading failed, and it
// was not tried again until the next start. Here something is in its way.
#[test]
fn a_first_reading_that_failed_is_tried_again() {
    let (temp, _, runtime) = folders();
    let temp = temp.path().canonicalize().unwrap();
    let maker = Maker::start([]);
    let cache = temp.join("sandy-reader");
    std::fs::write(&cache, "in the way").unwrap();
    let (host, _app) = installed(&temp, runtime.path(), &maker.url);
    // Longer than the program waits before it reads.
    std::thread::sleep(Duration::from_secs(6));
    std::fs::remove_file(&cache).unwrap();
    wait_for_warm_reading(&cache.join("warmed"));
    assert!(host.turns().is_empty());
    assert!(maker.requests().is_empty());
}

// Fault: a person adds a photo while the program still reads its own picture.
// Two first readings at once can both fail, so the program's own gives way. It
// is done later.
#[test]
fn a_photo_does_not_wait_for_the_programs_own_picture() {
    let (temp, _, runtime) = folders();
    let temp = temp.path().canonicalize().unwrap();
    let pdf = temp.join("bill.pdf");
    let png = temp.join("photo.png");
    std::fs::write(&pdf, invoice()).unwrap();
    ran(Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(&pdf)
        .arg("--out")
        .arg(&png));
    let bytes = std::fs::read(&png).unwrap();
    let maker = Maker::start([say("Read.")]);
    let (host, _app) = installed(&temp, runtime.path(), &maker.url);
    until("it reads its own picture", || warming(&temp).then_some(()));
    for offset in (0..bytes.len()).step_by(32768) {
        let end = bytes.len().min(offset + 32768);
        let mut put = upload::put("photo", &bytes, offset, end);
        put["name"] = "photo.png".into();
        assert_eq!(host.send(&put)["status"], "ok");
    }
    let mut request = upload::message("cmd1", "Read it", None);
    let mut part = upload::attachment("photo", &bytes);
    part["name"] = "photo.png".into();
    request["parts"].as_array_mut().unwrap().push(part);
    let sent = Instant::now();
    assert_eq!(host.send(&request)["status"], "ok");
    until("it gives way", || (!warming(&temp)).then_some(()));
    assert!(sent.elapsed() < Duration::from_secs(3));
    until("the answer", || {
        (host.turns()[0]["work"]["state"] == "finished").then_some(())
    });
    let asked = maker.requests()[0].json()["input"].to_string();
    assert!(asked.contains("Invoice total 4815 euro"), "{asked}");
    let done = temp.join("sandy-reader/warmed");
    wait_for_warm_reading(&done);
}

// Fault: the program is stopped while it reads its own picture. It goes at once
// and leaves no reader behind.
#[test]
fn reading_its_own_picture_does_not_hold_up_a_stop() {
    let (temp, _, runtime) = folders();
    let temp = temp.path().canonicalize().unwrap();
    let maker = Maker::start([]);
    let (mut host, _app) = installed(&temp, runtime.path(), &maker.url);
    until("it reads its own picture", || warming(&temp).then_some(()));
    let stopped = Instant::now();
    ran(Command::new("/bin/kill").arg(host.child.id().to_string()));
    let status = until("it goes", || host.child.try_wait().unwrap());
    assert!(status.success() && stopped.elapsed() < Duration::from_secs(3));
    assert!(!warming(&temp));
    assert!(!temp.join("sandy-reader/warmed").exists());
}

// Use: a person asks for something from today. This one asks the real internet,
// so it runs only by hand:
// cargo test -p sandy-host --test real -- --ignored --nocapture the_real
#[test]
#[ignore = "asks the real internet"]
fn the_real_search_opens_a_page_and_a_pdf() {
    use sandy_core::agent::{Call, Outcome, Tools};
    let job = tempfile::tempdir().unwrap();
    let tools = sandy_host::tools::Toolbox::new();
    let stop = std::sync::atomic::AtomicBool::new(false);
    let run = |tool: &str, arguments: Value| {
        let call = Call {
            id: "c1".into(),
            tool: tool.into(),
            arguments,
        };
        let began = Instant::now();
        let outcome = tools.run(job.path(), &call, &Stop(&stop));
        let Outcome::Done { text, web, .. } = outcome else {
            panic!("{tool}: {outcome:?}")
        };
        let start: String = text.chars().take(700).collect();
        println!(
            "== {tool}, {:?}, {} characters\n{start}\n{web:#?}",
            began.elapsed(),
            text.chars().count()
        );
        web
    };
    let found = run("search_web", json!({"words": "jadwal kereta bandara"})).unwrap();
    assert!(!found.failed);
    let page = run("open_address", json!({"address": "https://example.com/"})).unwrap();
    assert!(!page.failed);
    let result = &found.pages[0].address;
    run("open_address", json!({ "address": result }));
    let form = "https://www.w3.org/WAI/ER/tests/xhtml/testfiles/resources/pdf/dummy.pdf";
    let pdf = run("open_address", json!({ "address": form })).unwrap();
    assert!(!pdf.failed);
}

struct Stop<'a>(&'a std::sync::atomic::AtomicBool);
impl sandy_core::ports::Cancellation for Stop<'_> {
    fn cancelled(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}
