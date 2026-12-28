//! The plugins the person has turned on in the AI programs on this computer. Sandy
//! takes the skills and the commands in them, which are words. It takes neither
//! their connections to other services nor the programs they start by themselves.
use crate::skills::{self, WORDS, can_be_named, field, files, within};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

const CLAUDE: &str = ".claude/plugins";
const CODEX: &str = ".codex/plugins/cache";
/// Where Codex gets the ones that are for its own tools.
const FOR_CODEX: [&str; 2] = ["openai-bundled", "openai-primary-runtime"];

#[derive(Clone, Debug)]
pub struct Plugin {
    pub name: String,
    pub about: String,
    pub folder: PathBuf,
    pub holds: Vec<Held>,
    /// It also has a connection to a service, which stays behind.
    pub connects: bool,
    pub too_big: bool,
}

/// A skill or a command in a plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub name: String,
    pub about: String,
    /// The path of its words in the plugin.
    pub file: String,
}

/// All of them by name. Of two with one name it is the one that came last.
pub fn find(home: &Path) -> Vec<Plugin> {
    let mut found: Vec<(Plugin, SystemTime)> = Vec::new();
    let claude = claude(home).into_iter().chain(synced(home));
    let claude = claude.filter_map(|(name, path)| lies_in(&home.join(CLAUDE), name, &path));
    let codex = codex(home).into_iter();
    let codex = codex.filter_map(|(name, path)| lies_in(&home.join(CODEX), name, &path));
    for (called, folder) in claude.chain(codex) {
        let Some((plugin, at)) = read(&folder, &called) else {
            continue;
        };
        let same = |(one, _): &&mut (Plugin, _)| one.name.eq_ignore_ascii_case(&plugin.name);
        match found.iter_mut().find(same) {
            Some(one) if one.1 < at => *one = (plugin, at),
            Some(_) => {}
            None => found.push((plugin, at)),
        }
    }
    let mut all: Vec<_> = found.into_iter().map(|(plugin, _)| plugin).collect();
    all.sort_by_key(|plugin| plugin.name.to_lowercase());
    all
}

/// A list of a program names folders. One elsewhere is not a plugin of it.
fn lies_in(all: &Path, name: String, path: &Path) -> Option<(String, PathBuf)> {
    let real = path.canonicalize().ok()?;
    let inside = real.starts_with(all.canonicalize().ok()?);
    (inside && real.is_dir()).then_some((name, real))
}

fn json(path: &Path) -> Value {
    let text = fs::read(path).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// Those installed in Claude Code that are on in the person's own settings.
fn claude(home: &Path) -> Vec<(String, PathBuf)> {
    let on = json(&home.join(".claude/settings.json"));
    let installed = json(&home.join(CLAUDE).join("installed_plugins.json"));
    let mut all = Vec::new();
    for (id, copies) in installed["plugins"].as_object().into_iter().flatten() {
        if on["enabledPlugins"][id] != true {
            continue;
        }
        let name = id.split('@').next().unwrap_or_default();
        for copy in copies.as_array().into_iter().flatten() {
            if let Some(path) = copy["installPath"].as_str() {
                all.push((name.into(), path.into()));
            }
        }
    }
    all
}

/// Those the person has on claude.ai, which Claude keeps here in a folder for each
/// account: beside every plugin lies a file about it.
fn synced(home: &Path) -> Vec<(String, PathBuf)> {
    let accounts = within(&home.join(CLAUDE).join("synced"));
    let files = accounts.iter().flat_map(|account| within(account));
    files
        .filter_map(|file| {
            let name = file.file_name()?.to_str()?.strip_suffix(".meta.json")?;
            Some((name.into(), file.with_file_name(name)))
        })
        .collect()
}

/// Those that are on in the settings of Codex, as it writes them. Each version of
/// one has a folder.
fn codex(home: &Path) -> Vec<(String, PathBuf)> {
    let settings = fs::read_to_string(home.join(".codex/config.toml")).unwrap_or_default();
    let mut all = Vec::new();
    let mut section = None;
    for line in settings.lines().map(str::trim) {
        if line.starts_with('[') {
            let id = line.strip_prefix("[plugins.\"");
            section = id
                .and_then(|id| id.strip_suffix("\"]"))
                .and_then(|id| id.rsplit_once('@'));
            continue;
        }
        let Some((name, shop)) = section else {
            continue;
        };
        let (key, value) = line.split_once('=').unwrap_or_default();
        let value = value.split('#').next().unwrap_or_default();
        let named = can_be_named(name) && can_be_named(shop) && !FOR_CODEX.contains(&shop);
        if named && key.trim() == "enabled" && value.trim() == "true" {
            let versions = within(&home.join(CODEX).join(shop).join(name));
            all.extend(versions.into_iter().map(|path| (name.into(), path)));
        }
    }
    all
}

fn read(folder: &Path, called: &str) -> Option<(Plugin, SystemTime)> {
    let about = [".claude-plugin", ".codex-plugin"];
    let about = about.map(|at| folder.join(at).join("plugin.json"));
    let about = about.iter().find(|path| path.is_file());
    let at = fs::metadata(about.map_or(folder, PathBuf::as_path)).ok()?;
    let says = about.map(|path| json(path)).unwrap_or_default();
    let text = |key: &str| {
        says[key]
            .as_str()
            .map(plain)
            .filter(|text| !text.is_empty())
    };
    let name = text("name").unwrap_or_else(|| called.into());
    if !can_be_named(&name) {
        return None;
    }
    let files = files(folder);
    let mut holds = holds(folder, &says);
    if let Ok(files) = &files {
        // What is a link stays behind, so its words would be missing.
        holds.retain(|held| files.iter().any(|(name, _)| *name == held.file));
    }
    let has = |key: &str, file: &str| !says[key].is_null() || folder.join(file).is_file();
    let plugin = Plugin {
        about: text("description").unwrap_or_else(|| name.clone()),
        name,
        holds,
        connects: has("mcpServers", ".mcp.json") || has("apps", ".app.json"),
        too_big: files.is_err(),
        folder: folder.into(),
    };
    Some((plugin, at.modified().ok()?))
}

fn plain(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    skills::seen(&words)
}

/// Its skills, then its commands: where they usually are, and where it says.
fn holds(folder: &Path, says: &Value) -> Vec<Held> {
    let places = |key: &str| {
        let named = match &says[key] {
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect(),
            Value::String(one) => vec![one.as_str()],
            _ => Vec::new(),
        };
        let named = std::iter::once(key).chain(named);
        named
            .filter_map(|place| below(folder, place))
            .flat_map(|place| {
                let mut all = within(&place);
                all.sort();
                all.insert(0, place);
                all
            })
            .collect::<Vec<_>>()
    };
    let mut all: Vec<Held> = Vec::new();
    let mut add = |name: String, about: String, path: PathBuf| {
        let file = path.strip_prefix(folder).ok().and_then(Path::to_str);
        let new = !all.iter().any(|one| one.name.eq_ignore_ascii_case(&name));
        if let Some(file) = file.filter(|_| new) {
            let file = file.into();
            all.push(Held { name, about, file });
        }
    };
    for place in places("skills") {
        let called = place.file_name().unwrap_or_default().to_string_lossy();
        if let Some((name, about, _)) = skills::words(&place, &called) {
            add(name, about, place.join(WORDS));
        }
    }
    for place in places("commands") {
        let name = place.file_name().unwrap_or_default().to_string_lossy();
        let Some(name) = name.strip_suffix(".md").filter(|name| can_be_named(name)) else {
            continue;
        };
        if let Some(text) = skills::text(&place) {
            // It need not say what it is for: then its first line does.
            let first = || text.lines().map(|l| l.trim_start_matches('#').trim());
            let about = field(&text, "description").filter(|about| !about.is_empty());
            let about = about.or_else(|| first().find(|l| !l.is_empty() && *l != "---").map(plain));
            add(name.into(), about.unwrap_or_else(|| name.into()), place);
        }
    }
    all
}

/// A path a plugin names, when it leads nowhere else.
fn below(folder: &Path, place: &str) -> Option<PathBuf> {
    let mut path = folder.to_path_buf();
    for part in Path::new(place).components() {
        match part {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(path)
}
