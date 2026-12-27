//! A separate copy of the test process runs the real server with a loopback
//! connection. No alternate provider switch is linked into the app's CLI.
use sandy_host::brains::{Connection, Simulation};
use sandy_host::server::{Mode, Outcome, serve_with_connection};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub fn start(
    command: &mut Command,
    workspace: &Path,
    runtime: &Path,
    fixture: Simulation,
    url: &str,
) -> (Child, String) {
    start_as(command, workspace, runtime, fixture, url, Mode::Desktop)
}

pub fn start_as(
    command: &mut Command,
    workspace: &Path,
    runtime: &Path,
    fixture: Simulation,
    url: &str,
    mode: Mode,
) -> (Child, String) {
    let mut child = command
        .args([
            "--ignored",
            "--exact",
            "process::host",
            "--nocapture",
            "--quiet",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let setup = json!({"workspace": workspace, "runtime": runtime, "url": url,
                       "headless": mode == Mode::HeadlessTrial,
                       "local": matches!(fixture, Simulation::Local)});
    writeln!(child.stdin.take().unwrap(), "{setup}").unwrap();
    // Keep the pipe open for the test harness's slow-test notice and final
    // result. Dropping it here kills the test host after 60 s on a busy Mac.
    let socket = BufReader::new(child.stdout.as_mut().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| {
            let ready: Value = serde_json::from_str(&line).ok()?;
            ready["endpoint"].as_str().map(str::to_owned)
        })
        .expect("the test host announces its endpoint");
    (child, socket)
}

// Use: the process tests need their own host to stop or replace while it works.
#[test]
#[ignore = "child process of the server tests"]
fn host() {
    let setup: Value = serde_json::from_reader(std::io::stdin().lock()).unwrap();
    let fixture = if setup["local"] == true {
        Simulation::Local
    } else {
        Simulation::Services
    };
    let outcome = serve_with_connection(
        Path::new(setup["workspace"].as_str().unwrap()),
        Some(Path::new(setup["runtime"].as_str().unwrap())),
        Duration::from_secs(5),
        &|folder, changed| {
            Connection::simulated(folder, fixture, setup["url"].as_str().unwrap(), changed)
        },
        if setup["headless"] == true {
            Mode::HeadlessTrial
        } else {
            Mode::Desktop
        },
    )
    .unwrap();
    assert!(matches!(outcome, Outcome::Stopped));
}
