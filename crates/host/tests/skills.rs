//! Owner, 28 December: "lanjut impor skill, taruh di onboarding setelah impor
//! memory". What the person taught another AI on this computer, Sandy can do too.
#[allow(dead_code)]
#[path = "common/desk.rs"]
mod desk;
#[allow(dead_code)]
#[path = "common/prepared.rs"]
mod prepared;
use desk::{Bench, Desk};
use prepared::{Prepared, call, say};
use sandy_core::agent::Entry;
use sandy_core::protocol::Query;
use sandy_host::agent::run_until_idle;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const REPORT: &str = "---\nname: laporan-mingguan\ndescription: >-\n  Menyusun laporan mingguan untuk klien.\n  Pakai saat diminta \"laporan\".\nlicense: MIT\n---\n\n# Laporan\n\nMulai dengan angka. Ikuti contoh/susunan.md.\n";

/// A home folder on the computer of this desk.
struct Home(tempfile::TempDir);

impl Home {
    fn of(desk: &Desk) -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        home.stands_in(desk);
        home
    }
    fn stands_in(&self, desk: &Desk) {
        let (home, root) = (self.path(""), self.path("none"));
        desk.workspace().brain().on_computer(home, root);
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().canonicalize().unwrap().join(name)
    }
    fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn skills(desk: &Desk, keep: Option<&[&str]>) -> Value {
    let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlSkills","authorityGeneration":desk.chat()["authorityGeneration"]});
    if let Some(keep) = keep {
        request["keep"] = json!(keep);
    }
    desk.request(&request)["skills"].clone()
}

/// One request, for which the brain reads this skill. Gives what it was told first,
/// and what came of the call.
fn ask(desk: &Desk, skill: Option<&str>) -> (String, String) {
    desk.ask("Buat laporan minggu ini.", &[]);
    let mut steps = Vec::new();
    if let Some(name) = skill {
        steps.push(call("s", "use_skill", json!({"name": name})));
    }
    steps.push(say("Selesai."));
    let brain = Prepared::new(steps);
    run_until_idle(desk.workspace(), &brain, &Bench::default());
    let shown = brain.shown.lock().unwrap();
    let told = shown[0].iter().filter_map(|entry| match entry {
        Entry::Sandy(words) => Some(words.as_str()),
        _ => None,
    });
    let came = format!("{:?}", shown.last().unwrap().last().unwrap());
    (told.collect::<Vec<_>>().join("\n---\n"), came)
}

fn everything_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => all.extend(everything_in(&path)),
            false => all.push((path.clone(), fs::read(&path).unwrap())),
        }
    }
    all.sort();
    all
}

// Owner: Sandy finds what is there, keeps a copy of what the person chose, tells the
// brain what each is for and gives it the whole of one when it asks.
#[test]
fn what_the_person_chose_is_there_for_every_request() {
    let desk = Desk::new();
    let home = Home::of(&desk);
    assert_eq!(skills(&desk, None), json!([]));
    assert_eq!(desk.chat()["skills"], 0);
    home.write(".claude/skills/laporan/SKILL.md", REPORT);
    home.write(
        ".claude/skills/laporan/contoh/susunan.md",
        "Angka, lalu cerita.",
    );
    home.write(
        ".codex/skills/surat/SKILL.md",
        "---\nname: 'surat'\ndescription: \"Surat resmi: \\\"Yth.\\\"\"\n---\nSopan.\n",
    );
    // The same one for another program, and a folder that is none.
    std::os::unix::fs::symlink(
        home.path(".codex/skills/surat"),
        home.path(".claude/skills/surat"),
    )
    .unwrap();
    home.write(".claude/skills/catatan/README.md", "Bukan skill.");
    let before = everything_in(&home.path(""));

    let found = skills(&desk, None);
    assert_eq!(
        found,
        json!([
            {"name":"laporan-mingguan","about":"Menyusun laporan mingguan untuk klien. Pakai saat diminta \"laporan\".","kept":false},
            {"name":"surat","about":"Surat resmi: \"Yth.\"","kept":false},
        ])
    );
    assert!(!ask(&desk, None).0.contains("laporan-mingguan"));

    let revision = desk.chat()["revision"].clone();
    let kept = skills(&desk, Some(&["laporan-mingguan"]));
    assert_eq!(
        (&kept[0]["kept"], &kept[1]["kept"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(desk.chat()["skills"], 1);
    assert_ne!(desk.chat()["revision"], revision);
    let (told, came) = ask(&desk, Some("laporan-mingguan"));
    assert!(
        told.contains("- laporan-mingguan: Menyusun laporan"),
        "{told}"
    );
    assert!(!told.contains("surat"), "{told}");
    assert!(came.contains("Mulai dengan angka."), "{came}");
    assert!(
        came.contains("skills/laporan-mingguan/, for reading only: contoh/susunan.md"),
        "{came}"
    );
    let reply = desk.turns().last().unwrap()["reply"].clone();
    assert_eq!(reply["skills"], json!(["laporan-mingguan"]));
    assert_eq!(reply["did"], json!([]));
    assert_eq!(everything_in(&home.path("")), before);

    // Its own copy stays when the original goes, until the person takes it away.
    fs::remove_dir_all(home.path(".claude/skills/laporan")).unwrap();
    assert!(
        ask(&desk, Some("laporan-mingguan"))
            .1
            .contains("Mulai dengan angka.")
    );
    assert_eq!(skills(&desk, None)[0]["kept"], true);
    skills(&desk, Some(&[]));
    assert_eq!(desk.chat()["skills"], 0);
    let (told, came) = ask(&desk, Some("laporan-mingguan"));
    assert!(!told.contains("laporan-mingguan"), "{told}");
    assert!(!came.contains("Mulai dengan angka."), "{came}");
}

// Use: a person who has never opened a folder made theirs on claude.ai, and Claude's
// app keeps it on the computer beside those of Anthropic.
#[test]
fn what_the_person_made_on_the_web_is_found_too() {
    let desk = Desk::new();
    let home = Home::of(&desk);
    let account = ".claude/skills/synced/akun";
    home.write(&format!("{account}/laporan-mingguan/SKILL.md"), REPORT);
    let theirs = REPORT.replace("laporan-mingguan", "pdf");
    home.write(&format!("{account}/pdf/SKILL.md"), &theirs);
    let list = r#"{"skills":[{"name":"pdf","source":"anthropic-example"},{"name":"laporan-mingguan","source":"custom"},{"name":"../../..","source":"custom"}]}"#;
    home.write(&format!("{account}/manifest.json"), list);
    let found = skills(&desk, None);
    assert_eq!(found.as_array().unwrap().len(), 1, "{found}");
    assert_eq!(found[0]["name"], "laporan-mingguan");
}

// Misuse: a skill somebody else made can link to a file outside it, hold a hidden
// file with a key, or be called as a way out of the folder of the job.
#[test]
fn nothing_outside_a_skill_comes_with_it() {
    let desk = Desk::new();
    let home = Home::of(&desk);
    home.write("rahasia.txt", "kunci-pribadi");
    home.write(
        ".claude/skills/laporan/SKILL.md",
        &REPORT.replace("laporan-mingguan", "../../keluar"),
    );
    home.write(".claude/skills/laporan/.env", "KEY=kunci-pribadi");
    let link = home.path(".claude/skills/laporan/tautan.txt");
    std::os::unix::fs::symlink(home.path("rahasia.txt"), link).unwrap();
    // Its words themselves elsewhere.
    fs::create_dir_all(home.path(".claude/skills/lain")).unwrap();
    std::os::unix::fs::symlink(
        home.path("rahasia.txt"),
        home.path(".claude/skills/lain/SKILL.md"),
    )
    .unwrap();
    home.write(
        ".claude/skills/berat/SKILL.md",
        &REPORT.replace("laporan-mingguan", "berat"),
    );
    let heavy = fs::File::create(home.path(".claude/skills/berat/foto.raw")).unwrap();
    heavy.set_len(20_000_001).unwrap();

    let kept = skills(&desk, Some(&["berat", "laporan"]));
    assert_eq!(kept.as_array().unwrap().len(), 2, "{kept}");
    assert_eq!(
        (&kept[0]["kept"], &kept[0]["tooBig"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(
        (&kept[1]["name"], &kept[1]["kept"]),
        (&json!("laporan"), &json!(true))
    );
    let (_, came) = ask(&desk, Some("laporan"));
    assert!(came.contains("Mulai dengan angka."), "{came}");
    assert!(!came.contains("tautan") && !came.contains(".env"), "{came}");
    // There is nothing beside its words.
    assert!(!came.contains("for reading only"), "{came}");
}

// Fault, U18: an older backup does not bring back what was taken away since, nor
// lose what was brought since.
#[test]
fn a_restored_backup_leaves_the_newer_choice() {
    let mut desk = Desk::new();
    let home = Home::of(&desk);
    home.write(".claude/skills/laporan/SKILL.md", REPORT);
    home.write(
        ".claude/skills/surat/SKILL.md",
        &REPORT.replace("laporan-mingguan", "surat"),
    );
    desk.ask("Halo", &[]);
    skills(&desk, Some(&["laporan-mingguan"]));
    let elsewhere = tempfile::tempdir().unwrap();
    let backup = elsewhere.path().join("backup");
    sandy_host::backup::copy(&desk.root(), &backup, false).unwrap();
    skills(&desk, Some(&["surat"]));
    desk.close();
    let kept = elsewhere.path().join("kept");
    sandy_host::restore::restore(&desk.root(), &backup, Some(&kept)).unwrap();
    desk.reopen();
    // A restore ends every session that was open.
    let now = |desk: &Desk| -> Vec<Value> {
        let _nothing = Home::of(desk);
        let workspace = desk.workspace();
        let session = workspace.local_session().unwrap();
        let channel_id = "general".into();
        let chat = workspace.query(&session, Query::GetChat { channel_id });
        let chat = serde_json::to_value(chat).unwrap()["chat"].clone();
        let request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlSkills","authorityGeneration":chat["authorityGeneration"]});
        let reply = workspace.submit(&session, request.to_string().as_bytes());
        let reply = serde_json::to_value(reply).unwrap();
        let all = reply["skills"].as_array().unwrap().iter();
        all.map(|one| one["name"].clone()).collect()
    };
    assert_eq!(now(&desk), ["surat"]);

    let mut other = Desk::new();
    other.close();
    sandy_host::restore::restore(&other.root(), &backup, None).unwrap();
    other.reopen();
    assert_eq!(now(&other), ["laporan-mingguan"]);
}
