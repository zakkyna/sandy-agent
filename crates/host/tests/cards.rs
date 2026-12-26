//! The picture in a file's card, while the app asks other things of the program.
#![cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;

use desk::exchange;
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_core::agent::{Call, Opened, Outcome, ToolSpec, Tools};
use sandy_core::ports::Cancellation;
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// Hands over what the test writes, checked as Sandy really checks it.
struct Checked(Bench);
impl Tools for Checked {
    fn specs(&self) -> Vec<ToolSpec> {
        self.0.specs()
    }
    fn about(&self, folder: &Path, call: &Call) -> Vec<String> {
        self.0.about(folder, call)
    }
    fn run(&self, folder: &Path, call: &Call, stop: &dyn Cancellation) -> Outcome {
        self.0.run(folder, call, stop)
    }
    fn open(&self, file: &Path, stop: &dyn Cancellation) -> Result<Opened, String> {
        sandy_host::tools::Toolbox::new().open(file, stop)
    }
}

/// Puts `sandy-maker` beside this test, where the program looks for it.
fn maker() {
    let here = std::env::current_exe().unwrap();
    let built = tempfile::tempdir_in(here.parent().unwrap()).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../native/build.sh");
    let status = Command::new(script).arg(built.path()).status().unwrap();
    assert!(status.success(), "sandy-maker did not build");
    std::fs::rename(
        built.path().join("sandy-maker"),
        here.with_file_name("sandy-maker"),
    )
    .unwrap();
}

// Fault: somebody sends a web page that takes this computer very long to draw,
// and the person has it changed. Stop, Save and Open go through the same program.
#[test]
fn a_slow_card_picture_holds_nothing_else_up() {
    maker();
    let slow = "<div style='position:absolute;top:0;left:0;width:1000px;height:8000px;\
                filter:blur(120px);background:linear-gradient(red,blue)'>t</div>"
        .repeat(150);
    let tools = Checked(Bench::running(move |folder, _, _| {
        std::fs::write(folder.join("out/page.html"), &slow).unwrap();
        std::fs::write(folder.join("out/list.csv"), "item,price\n").unwrap();
        None
    }));
    let desk = Desk::new();
    desk.ask("Change the page", &[]);
    let brain = Prepared::new([call("c", "run_program", json!({})), say("Done.")]);
    run_until_idle(desk.workspace(), &brain, &tools);
    let turn = desk.turn(0);
    let id = |name: &str| {
        turn["reply"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|file| file["name"] == name)
            .unwrap_or_else(|| panic!("{turn}"))["fileId"]
            .clone()
    };
    let read = |file: Value, page: Option<u64>| {
        let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ReadFile",
            "fileId":file,"offset":0,"length":32768});
        if let Some(page) = page {
            request["page"] = page.into();
        }
        let asked = Instant::now();
        (exchange(desk.workspace(), &request), asked.elapsed())
    };
    let (page, list) = (id("page.html"), id("list.csv"));
    std::thread::scope(|all| {
        let card = all.spawn(|| read(page.clone(), Some(1)));
        std::thread::sleep(Duration::from_secs(1));
        let (reply, took) = read(list.clone(), None);
        assert_eq!(reply["status"], "ok", "{reply}");
        assert!(!card.is_finished(), "the card was not being drawn");
        assert!(took < Duration::from_secs(1), "{took:?}");
        // The app gives a request ten seconds.
        let (reply, took) = card.join().unwrap();
        assert_ne!(reply["status"], "ok", "drawn after all");
        assert!(took < Duration::from_secs(9), "{took:?}");
    });
    // The app asks again with the next news.
    let (reply, took) = read(page, Some(1));
    assert_ne!(reply["status"], "ok");
    assert!(took < Duration::from_secs(1), "{took:?}");
}
