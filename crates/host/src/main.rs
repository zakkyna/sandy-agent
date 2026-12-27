use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_core::protocol::Reply;
use sandy_host::backup::{self, Refused};
use sandy_host::restore;
use sandy_host::server::Mode;
use sandy_host::workspace::open_workspace;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> UnixMillis {
        UnixMillis(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        )
    }
}
fn smoke() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()?;
    let workspace = open_workspace(directory.path(), SystemClock)?;
    let reply = workspace.submit(
        &Session::owner(),
        br#"{"protocol":{"major":1,"minor":0},"operation":"GetChat","channelId":"general"}"#,
    );
    if let Reply::Chat { protocol, chat } = reply {
        println!(
            "{{\"status\":\"ok\",\"protocol\":{},\"channel\":{},\"counts\":{{\"turns\":{}}}}}",
            serde_json::to_string(&protocol)?,
            serde_json::to_string(&chat.channel_id)?,
            chat.turns.len()
        );
        workspace.close();
        Ok(())
    } else {
        Err("smoke query refused".into())
    }
}
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--smoke" {
        if let Err(error) = smoke() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(command @ ("backup" | "restore")) = args.first().and_then(|arg| arg.to_str()) {
        let answer = backup_or_restore(command, &args[1..])
            .unwrap_or_else(|why| json!({"status":"refused","why":why}));
        println!("{answer}");
        std::process::exit((answer["status"] != "ok").into());
    }
    let mut workspace = None;
    let mut runtime = None;
    let mut mode = Mode::Desktop;
    if args.first().is_some_and(|arg| arg == "serve") {
        let mut iter = args[1..].iter();
        while let Some(arg) = iter.next() {
            if arg == "--workspace" && workspace.is_none() {
                workspace = iter.next();
            } else if arg == "--runtime-dir" && runtime.is_none() {
                runtime = iter.next();
            } else if arg == "--headless-trial" && mode == Mode::Desktop {
                mode = Mode::HeadlessTrial;
            } else {
                usage();
            }
            if workspace.is_none() && arg == "--workspace"
                || runtime.is_none() && arg == "--runtime-dir"
            {
                usage();
            }
        }
    }
    let Some(workspace) = workspace else { usage() };
    if workspace == "--headless-trial" || runtime.is_some_and(|dir| dir == "--headless-trial") {
        usage();
    }
    match sandy_host::server::serve(
        std::path::Path::new(workspace),
        runtime.map(std::path::Path::new),
        std::time::Duration::from_secs(5),
        mode,
    ) {
        Ok(sandy_host::server::Outcome::Stopped) => {}
        Ok(sandy_host::server::Outcome::AlreadyRunning(endpoint)) => {
            println!(
                "{{\"status\":\"already_running\",\"endpoint\":{}}}",
                serde_json::Value::from(endpoint.to_string_lossy())
            );
            std::process::exit(3);
        }
        Err(error) => {
            // The app says this in the person's language.
            if error.get_ref().is_some_and(|e| e.is::<sandy_host::Newer>()) {
                println!("{{\"status\":\"newer_workspace\"}}");
            }
            eprintln!("host: {error}");
            std::process::exit(1);
        }
    }
}
/// Saves the chat in one file, or puts such a file in its place.
fn backup_or_restore(command: &str, args: &[OsString]) -> Result<Value, Refused> {
    let (mut workspace, mut file, mut keep, mut check) = (None, None, None, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let value = match (command, arg.to_str()) {
            (_, Some("--workspace")) => &mut workspace,
            ("backup", Some("--to")) | ("restore", Some("--from")) => &mut file,
            ("restore", Some("--keep-as")) => &mut keep,
            ("restore", Some("--check")) if !check => {
                check = true;
                continue;
            }
            _ => usage(),
        };
        if value
            .replace(Path::new(args.next().unwrap_or_else(|| usage())))
            .is_some()
        {
            usage();
        }
    }
    let (Some(workspace), Some(file)) = (workspace, file) else {
        usage()
    };
    if command == "backup" {
        let saved = backup::copy(workspace, file, true)?;
        return Ok(
            json!({"status":"ok","messages":saved.messages,"files":saved.files,"left_out":saved.left_out.len()}),
        );
    }
    let about = |info: restore::Info| json!({"status":"ok","time":info.time,"messages":info.messages,"files":info.files,"left_out":info.left_out});
    if check {
        return Ok(about(restore::prepare(file)?.info));
    }
    let there = |keep: &Path| keep.symlink_metadata().is_ok();
    let new = keep.is_some_and(|keep| !there(keep));
    match restore::restore(workspace, file, keep) {
        Ok(restored) => {
            let mut answer = about(restored.info);
            answer["kept"] = restored.kept.is_some().into();
            answer["kept_left_out"] = restored.kept_left_out.into();
            answer["kept_gone"] = restored.kept_gone.into();
            answer["set_aside"] = restored.set_aside.into();
            Ok(answer)
        }
        // It went wrong after the chat that is here was saved.
        Err(why) if new && keep.is_some_and(there) && !matches!(why, Refused::KeepExists) => {
            Ok(json!({"status":"refused","why":why,"kept":true}))
        }
        Err(why) => Err(why),
    }
}
fn usage() -> ! {
    eprintln!(
        "usage: sandy-host serve [--headless-trial] --workspace <dir> [--runtime-dir <dir>] | backup --workspace <dir> --to <file> | restore --workspace <dir> --from <file> [--check] [--keep-as <file>] | --smoke"
    );
    std::process::exit(2);
}
