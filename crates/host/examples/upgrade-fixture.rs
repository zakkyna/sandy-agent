//! Fault: production builds no longer accept a simulated AI from the environment.
//! Only scripts/rehearse-upgrade runs this test host, in its own empty folder.
use sandy_host::brains::{Connection, Simulation};
use sandy_host::server::{Outcome, serve_with_connection};
use serde_json::json;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

fn main() -> ExitCode {
    let url = std::env::var("SANDY_BRAIN_URL").expect("use scripts/rehearse-upgrade");
    let args = ["serve", "--workspace", "work", "--runtime-dir", "run"];
    assert!(std::env::args().skip(1).eq(args));
    assert_eq!(
        std::env::current_dir().unwrap(),
        Path::new(&std::env::var_os("HOME").unwrap())
    );
    match serve_with_connection(
        Path::new("work"),
        Some(Path::new("run")),
        Duration::from_secs(5),
        &|folder, changed| Connection::simulated(folder, Simulation::Local, &url, changed),
        sandy_host::server::Mode::Desktop,
    ) {
        Ok(Outcome::Stopped) => ExitCode::SUCCESS,
        Ok(Outcome::AlreadyRunning(endpoint)) => {
            println!(
                "{}",
                json!({"status":"already_running","endpoint":endpoint})
            );
            ExitCode::from(3)
        }
        Err(error) => {
            if error.get_ref().is_some_and(|e| e.is::<sandy_host::Newer>()) {
                println!("{}", json!({"status":"newer_workspace"}));
            }
            eprintln!("test host: {error}");
            ExitCode::FAILURE
        }
    }
}
