use sandy_core::ports::{Clock, Session, UnixMillis};
use sandy_core::protocol::Reply;
use sandy_host::workspace::open_workspace;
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
    let mut workspace = None;
    let mut runtime = None;
    if args.first().is_some_and(|arg| arg == "serve") {
        let mut iter = args[1..].iter();
        while let Some(arg) = iter.next() {
            if arg == "--workspace" && workspace.is_none() {
                workspace = iter.next();
            } else if arg == "--runtime-dir" && runtime.is_none() {
                runtime = iter.next();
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
    match sandy_host::server::serve(
        std::path::Path::new(workspace),
        runtime.map(std::path::Path::new),
        std::time::Duration::from_secs(5),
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
fn usage() -> ! {
    eprintln!("usage: sandy-host serve --workspace <dir> [--runtime-dir <dir>] | --smoke");
    std::process::exit(2);
}
