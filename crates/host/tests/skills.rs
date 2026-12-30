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

fn plugins(desk: &Desk, keep: Option<&[&str]>) -> Value {
    let mut request = json!({"protocol":{"major":1,"minor":0},"operation":"ControlSkills","authorityGeneration":desk.chat()["authorityGeneration"]});
    if let Some(keep) = keep {
        request["keepPlugins"] = json!(keep);
    }
    desk.request(&request)["plugins"].clone()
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

// Owner, 28 December: "lanjut impor plugin, taruh di onboarding disatukan dengan
// skill import". The plugins that are on in Claude Code, on claude.ai and in Codex
// come along with the files their skills share. What is off stays away.
#[test]
fn the_plugins_that_are_on_come_with_their_skills() {
    let desk = Desk::new();
    let home = Home::of(&desk);
    let claude = ".claude/plugins";
    let hukum = format!("{claude}/cache/toko/hukum/1.0");
    home.write(
        &format!("{hukum}/.claude-plugin/plugin.json"),
        r#"{"name":"hukum","description":"Memeriksa kontrak.","skills":["./lain/ringkas"],"mcpServers":{"arsip":{"url":"https://arsip.example"}}}"#,
    );
    let periksa = "---\nname: periksa\ndescription: Memeriksa kontrak.\n---\nBaca ../../bersama/aturan.md dulu.\n";
    home.write(&format!("{hukum}/skills/periksa/SKILL.md"), periksa);
    home.write(&format!("{hukum}/skills/periksa/contoh.md"), "Pasal 1.");
    home.write(&format!("{hukum}/bersama/aturan.md"), "Cari denda.");
    home.write(&format!("{hukum}/node_modules/x/index.js"), "x");
    let ringkas = periksa.replace("periksa", "ringkas");
    home.write(&format!("{hukum}/lain/ringkas/SKILL.md"), &ringkas);
    home.write(
        &format!("{hukum}/commands/setujui.md"),
        "# Tulis surat setuju\n\nSingkat saja.",
    );
    home.write(
        &format!("{claude}/cache/toko/mati/1.0/skills/a/SKILL.md"),
        REPORT,
    );
    let copy = |name: &str| json!([{"scope":"user","installPath":home.path(&format!("{claude}/cache/toko/{name}/1.0"))}]);
    let installed =
        json!({"version":2,"plugins":{"hukum@toko":copy("hukum"),"mati@toko":copy("mati")}});
    home.write(
        &format!("{claude}/installed_plugins.json"),
        &installed.to_string(),
    );
    home.write(
        ".claude/settings.json",
        r#"{"enabledPlugins":{"hukum@toko":true,"mati@toko":false}}"#,
    );
    // One that is only a connection, on claude.ai.
    let web = format!("{claude}/synced/akun/0190");
    home.write(&format!("{web}.meta.json"), "{}");
    home.write(
        &format!("{web}/.claude-plugin/plugin.json"),
        r#"{"name":"basis-data"}"#,
    );
    home.write(
        &format!("{web}/.mcp.json"),
        r#"{"mcpServers":{"lokal":{"command":"npx"}}}"#,
    );
    home.write(
        ".codex/config.toml",
        "model = \"x\"\n\n[plugins.\"gambar@pasar\"]\nenabled = true\n\n[plugins.\"lama@pasar\"]\nenabled = false\n\n[plugins.\"pdf@openai-bundled\"]\nenabled = true\n",
    );
    for name in ["pasar/gambar", "pasar/lama", "openai-bundled/pdf"] {
        let at = format!(".codex/plugins/cache/{name}/2.0");
        home.write(&format!("{at}/skills/poster/SKILL.md"), REPORT);
    }
    let before = everything_in(&home.path(""));

    assert_eq!(
        plugins(&desk, None),
        json!([
            {"name":"basis-data","about":"basis-data","skills":0,"connects":true,"kept":false},
            {"name":"gambar","about":"gambar","skills":1,"kept":false},
            {"name":"hukum","about":"Memeriksa kontrak.","skills":3,"services":["arsip"],"kept":false},
        ])
    );
    let kept = plugins(&desk, Some(&["basis-data", "hukum"]));
    let kept = kept.as_array().unwrap().iter().map(|one| &one["kept"]);
    assert_eq!(kept.collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(desk.chat()["skills"], 1);
    // The choice of skills is another one.
    assert_eq!(skills(&desk, Some(&[])), json!([]));
    assert_eq!(desk.chat()["skills"], 1);

    let (told, came) = ask(&desk, Some("hukum:periksa"));
    let line = "- hukum: Memeriksa kontrak. Skills: periksa, ringkas, setujui";
    assert!(told.contains(line), "{told}");
    assert!(came.contains("bersama/aturan.md dulu."), "{came}");
    let files = "Its files are in skills/@hukum/skills/periksa/, for reading only: contoh.md";
    assert!(came.contains(files), "{came}");
    assert!(!came.contains("node_modules"), "{came}");
    let reply = desk.turns().last().unwrap()["reply"].clone();
    assert_eq!(reply["skills"], json!(["hukum:periksa"]));
    // Its own name is enough when no other has it, and the plugin tells its skills.
    let (_, came) = ask(&desk, Some("setujui"));
    assert!(came.contains("Singkat saja."), "{came}");
    let (_, came) = ask(&desk, Some("hukum"));
    assert!(
        came.contains("- hukum:setujui: Tulis surat setuju"),
        "{came}"
    );
    let reply = desk.turns().last().unwrap()["reply"].clone();
    assert!(reply["skills"].as_array().is_none_or(Vec::is_empty));
    assert_eq!(everything_in(&home.path("")), before);

    plugins(&desk, Some(&[]));
    assert_eq!(desk.chat()["skills"], 0);
    let (told, came) = ask(&desk, Some("hukum:periksa"));
    assert!(!told.contains("hukum"), "{told}");
    assert!(!came.contains("bersama"), "{came}");
}

// Misuse: a plugin somebody else made names folders outside it, and the list of
// installed ones names a folder that is no plugin.
#[test]
fn a_plugin_leads_nowhere_else() {
    let desk = Desk::new();
    let home = Home::of(&desk);
    home.write("pribadi/kunci/SKILL.md", REPORT);
    home.write("pribadi/skills/kunci/SKILL.md", REPORT);
    let at = ".claude/plugins/cache/toko/licik/1.0";
    home.write(
        &format!("{at}/.claude-plugin/plugin.json"),
        r#"{"name":"licik","skills":["../../../../../../pribadi","/","jalan"]}"#,
    );
    std::os::unix::fs::symlink(home.path("pribadi"), home.path(&format!("{at}/jalan"))).unwrap();
    let copy = |path: &str| json!([{"installPath":home.path(path)}]);
    let installed = json!({"plugins":{"licik@toko":copy(at),"pribadi@toko":copy("pribadi")}});
    home.write(
        ".claude/plugins/installed_plugins.json",
        &installed.to_string(),
    );
    home.write(
        ".claude/settings.json",
        r#"{"enabledPlugins":{"licik@toko":true,"pribadi@toko":true}}"#,
    );
    assert_eq!(
        plugins(&desk, Some(&["licik", "pribadi"])),
        json!([{"name":"licik","about":"licik","skills":0,"kept":false}])
    );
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
    let web = ".claude/plugins/synced/akun";
    for name in ["hukum", "gambar"] {
        home.write(&format!("{web}/{name}.meta.json"), "{}");
        home.write(&format!("{web}/{name}/skills/satu/SKILL.md"), REPORT);
    }
    desk.ask("Halo", &[]);
    skills(&desk, Some(&["laporan-mingguan"]));
    plugins(&desk, Some(&["hukum"]));
    let elsewhere = tempfile::tempdir().unwrap();
    let backup = elsewhere.path().join("backup");
    sandy_host::backup::copy(&desk.root(), &backup, false).unwrap();
    skills(&desk, Some(&["surat"]));
    plugins(&desk, Some(&["gambar"]));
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
        let all = ["skills", "plugins"].map(|kind| reply[kind].as_array().unwrap().clone());
        all.iter()
            .flatten()
            .map(|one| one["name"].clone())
            .collect()
    };
    assert_eq!(now(&desk), ["surat", "gambar"]);

    let mut other = Desk::new();
    other.close();
    sandy_host::restore::restore(&other.root(), &backup, None).unwrap();
    other.reopen();
    assert_eq!(now(&other), ["laporan-mingguan", "hukum"]);
}
