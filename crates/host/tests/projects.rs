//! Owner, 30 December 2026: "misal codex untuk menulis, claude memeriksa … sesuai
//! dengan coding agent yg sudah di connectkan". AI programs work on something of
//! the person's in a copy. The programs are stand-ins the test wrote itself; the
//! fence around them is that of macOS.
#![cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_core::protocol_chat::Assistant;
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DONE: &str = r#"echo '{"method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Beres."}}}}'
      echo '{"id":'$id',"result":{"stopReason":"end_turn"}}'"#;
const FULL: &str = r#"echo '{"id":'$id',"error":{"code":-32603,"message":"Usage limit reached"}}'"#;

struct Home {
    folder: tempfile::TempDir,
    desk: Desk,
}

impl Home {
    /// Two AI programs that do this when they are given work.
    fn new(kimi: &str, qwen: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = Self {
            folder,
            desk: Desk::new(),
        };
        home.write("Situs/index.html", "lama");
        home.write("Situs/lama.txt", "lama");
        for (name, does) in [("kimi", kimi), ("qwen", qwen)] {
            let text = format!(
                r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -E 's/^\{{"id":([0-9]+).*/\1/')
  case "$line" in
    *'"method":"initialize"'*) echo '{{"id":'$id',"result":{{"protocolVersion":1}}}}' ;;
    *'"method":"session/new"'*) echo '{{"id":'$id',"result":{{"sessionId":"one"}}}}' ;;
    *'"method":"session/prompt"'*) {does} ;;
  esac
done
"#
            );
            home.write(&format!(".local/bin/{name}"), &text);
            let program = home.path(&format!(".local/bin/{name}"));
            fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let brain = home.desk.workspace().brain();
        brain.on_computer(home.path(""), home.path("none"));
        brain
            .choose(vec![Assistant::Kimi, Assistant::Qwen])
            .unwrap();
        home
    }
    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().canonicalize().unwrap().join(name)
    }
    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }
    fn control(&self, control: &str, folder: Option<&str>) -> Value {
        let chat = self.desk.chat();
        let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlProject",
            "authorityGeneration":chat["authorityGeneration"],"control":control});
        if control != "add" {
            request["projectId"] = chat["projects"][0]["projectId"].clone();
        }
        if let Some(folder) = folder {
            request["folder"] = json!(self.path(folder));
        }
        let reply = self.desk.request(&request);
        assert_eq!(reply["status"], "ok", "{reply}");
        reply
    }
    fn project(&self) -> Value {
        self.desk.chat()["projects"][0].clone()
    }
    /// One request, for which the brain hands out these roles. Gives what it was
    /// told of each.
    fn ask(&self, project: &str, roles: &[&str]) -> Vec<String> {
        self.desk.ask("Rapikan situs saya.", &[]);
        let give = |role: &&str| {
            let give = json!({"project":project,"role":role,"task":"Rapikan situsnya."});
            call(role, "give_work", give)
        };
        let brain = Prepared::new(roles.iter().map(give).chain([say("Selesai.")]));
        run_until_idle(self.desk.workspace(), &brain, &Bench::default());
        let shown = brain.shown.lock().unwrap();
        let mut told = shown[1..].iter();
        let told = told
            .by_ref()
            .map(|talk| format!("{:?}", talk.last().unwrap()));
        told.collect()
    }
}

fn until(what: impl Fn() -> bool) {
    let started = Instant::now();
    while !what() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_folder_changes_only_with_a_yes() {
    // Misuse: it also tries to write where the person keeps the original.
    let writes = format!(
        "echo baru > index.html; echo tambah > baru.txt; rm lama.txt; echo x > \"$HOME/Situs/index.html\"; cat \"$HOME/Situs/lama.txt\" > bocor.txt; {DONE}"
    );
    let home = Home::new(&writes, DONE);
    home.control("add", Some("Situs"));
    assert_eq!(home.project()["name"], "Situs");

    let told = home.ask("situs", &["write", "check"]);
    assert!(told[0].contains("Kimi did it"), "{told:?}");
    assert!(told[1].contains("Qwen did it"), "{told:?}");
    let turns = home.desk.chat()["turns"].clone();
    assert_eq!(
        turns.as_array().unwrap().last().unwrap()["reply"]["did"],
        json!([{"kind":"run","times":2,"files":[],"others":true}])
    );
    let project = home.project();
    assert_eq!(project["state"], "ready");
    assert_eq!(
        project["doneBy"],
        json!([{"role":"write","by":"kimi"}, {"role":"check","by":"qwen"}])
    );
    assert_eq!(home.read("Situs/index.html").unwrap(), "lama");
    assert_eq!(home.read("Situs/lama.txt").unwrap(), "lama");

    assert!(home.control("accept", None)["problem"].is_null());
    assert_eq!(home.read("Situs/index.html").unwrap(), "baru\n");
    assert_eq!(home.read("Situs/baru.txt").unwrap(), "tambah\n");
    assert_eq!(home.read("Situs/lama.txt"), None);
    assert_eq!(home.read("Situs/bocor.txt").unwrap(), "");
    assert_eq!(home.project()["state"], "accepted");
}

#[test]
fn what_the_person_changed_meanwhile_stays() {
    // Fault: the person went on with the same file while the AI worked.
    let writes = format!("echo baru > index.html; echo tambah > baru.txt; {DONE}");
    let home = Home::new(&writes, DONE);
    home.control("add", Some("Situs"));
    home.ask("Situs", &["write"]);
    home.write("Situs/index.html", "milik saya");
    assert_eq!(home.control("accept", None)["problem"], "changed");
    assert_eq!(home.read("Situs/index.html").unwrap(), "milik saya");
    assert_eq!(home.read("Situs/baru.txt"), None);
    assert_eq!(home.project()["state"], "ready");

    home.control("cancel", None);
    assert_eq!(home.project()["state"], "cancelled");
    assert_eq!(home.read("Situs/index.html").unwrap(), "milik saya");
}

#[test]
fn the_next_one_goes_on_when_an_allowance_is_used_up() {
    // Fault: the allowance of an account is used up in the middle.
    let home = Home::new(
        &format!("echo separuh > a.txt; {FULL}"),
        &format!("cat a.txt > b.txt; printf '%s' \"$line\" > c.txt; {DONE}"),
    );
    let told = home.ask("Resep keluarga", &["write"]);
    assert!(told[0].contains("Qwen did it"), "{told:?}");

    // Owner: a new project is saved where the person says, whole.
    assert_eq!(home.control("accept", None)["problem"], "folder");
    fs::create_dir(home.path("Simpan")).unwrap();
    home.write("Simpan/Resep keluarga/lain.txt", "punya saya");
    assert!(home.control("accept", Some("Simpan"))["problem"].is_null());
    assert_eq!(
        home.read("Simpan/Resep keluarga 2/b.txt").unwrap(),
        "separuh\n"
    );
    let order = home.read("Simpan/Resep keluarga 2/c.txt").unwrap();
    assert!(order.contains("Another AI began this"), "{order}");
    assert_eq!(
        fs::read_dir(home.path("Simpan/Resep keluarga"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn it_opens_when_the_person_wants_and_nothing_stays_running() {
    // Fault: an AI leaves a server running in a session of its own.
    let left =
        "perl -e 'use POSIX; setsid(); exec \"sleep\", \"31415\"' >/dev/null 2>&1 & sleep 1;";
    let home = Home::new(&format!("{left} echo x > a.txt; {DONE}"), DONE);
    home.ask("Toko", &["write"]);
    let running = || {
        let found = Command::new("/usr/bin/pgrep")
            .args(["-f", "sleep 31415"])
            .output();
        !found.unwrap().stdout.is_empty()
    };
    assert!(!running());
    assert_eq!(home.project()["state"], "ready");

    let port = {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    let opened = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&opened);
    home.desk.workspace().set_browser(move |address| {
        seen.lock().unwrap().push(address.to_owned());
        Ok(())
    });
    let address = format!("http://localhost:{port}");
    let show = |arguments: Value| {
        home.desk.ask("Buka.", &[]);
        let brain = Prepared::new([call("s", "show_project", arguments), say("Selesai.")]);
        run_until_idle(home.desk.workspace(), &brain, &Bench::default());
    };
    // Misuse: a place elsewhere is no project of this computer.
    show(json!({"project":"Toko","start":"true","address":"http://example.com:80"}));
    assert!(home.project()["door"].is_null());
    show(json!({"project":"Toko","start":format!("nc -lk 127.0.0.1 {port}"),"address":address}));
    assert_eq!(home.project()["door"], "closed");
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    home.control("open", None);
    until(|| home.project()["door"] == "open");
    assert_eq!(*opened.lock().unwrap(), [address]);
    home.control("close", None);
    until(|| TcpStream::connect(("127.0.0.1", port)).is_err());
}
