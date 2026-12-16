use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use serde::Deserialize;
use toml::{Table, Value};

use crate::command::{TIMEOUT, run_shell};

pub const DEFAULT_EDITOR: &str = "zed";
pub const EDITOR_ENV: &str = "DINOCULUS_EDITOR";
pub const ATTENTION_ENV: &str = "DINOCULUS_ATTENTION";
pub const ATTENTION_AUTO_ENV: &str = "DINOCULUS_ATTENTION_AUTO";
pub const ATTENTION_AUTO_SORT_ENV: &str = "DINOCULUS_ATTENTION_AUTO_SORT";
pub const OMP_ATTENTION_COMMAND: &str = "omp -p --no-session --no-tools --no-skills --no-rules --no-context-files --no-extensions --no-lsp --no-title --thinking off";
const CLAUDE_ATTENTION_COMMAND: &str = "claude -p --no-session-persistence --tools \"\" --strict-mcp-config --disable-slash-commands --effort low";
const NO_REPO_CONFIG: &str = "no .dinoculus/config.toml in this repo";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Layer {
    editor: EditorLayer,
    attention: AttentionLayer,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct EditorLayer {
    command: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AttentionLayer {
    command: Option<String>,
    auto: Option<bool>,
    auto_sort: Option<bool>,
}

pub struct Settings {
    pub editor: String,
    pub attention_command: Option<String>,
    pub attention_auto: bool,
    pub attention_auto_sort: bool,
    pub default_attention_command: Option<&'static str>,
}

impl Settings {
    pub fn get_attention_command(&self) -> Option<&str> {
        self.attention_command
            .as_deref()
            .or(self.default_attention_command)
    }
}

static SETTINGS: LazyLock<RwLock<Arc<Settings>>> = LazyLock::new(|| {
    RwLock::new(Arc::new(Settings {
        editor: DEFAULT_EDITOR.to_string(),
        attention_command: None,
        attention_auto: false,
        attention_auto_sort: false,
        default_attention_command: find_default_attention_command(),
    }))
});

fn find_default_attention_command() -> Option<&'static str> {
    [("omp", OMP_ATTENTION_COMMAND), ("claude", CLAUDE_ATTENTION_COMMAND)]
        .into_iter()
        .find(|(program, _)| has_executable_on_path(program))
        .map(|(_, command)| command)
}

fn has_executable_on_path(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|paths| {
        env::split_paths(&paths).any(|folder| {
            fs::metadata(folder.join(program))
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
    })
}

pub fn get_settings() -> Arc<Settings> {
    SETTINGS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn load_settings() -> Result<(), String> {
    let settings = Arc::new(read_settings()?);
    *SETTINGS.write().unwrap_or_else(PoisonError::into_inner) = settings;
    Ok(())
}

pub fn write_user_settings(
    editor: &str,
    attention_command: &str,
    attention_auto: bool,
    attention_auto_sort: bool,
) -> Result<(), String> {
    let path = get_user_config_path().ok_or("no config directory: set HOME or XDG_CONFIG_HOME")?;
    let table = read_config(&path)?.map_or_else(
        || Ok(Table::new()),
        |content| {
            toml::from_str::<Table>(&content)
                .map_err(|error| format!("{}: {error}", path.display()))
        },
    )?;
    let editor_section = build_section(&table, "editor", [("command", build_text_value(editor))]);
    let attention_section = build_section(
        &table,
        "attention",
        [
            ("command", build_text_value(attention_command)),
            ("auto", Some(Value::Boolean(attention_auto))),
            ("auto_sort", Some(Value::Boolean(attention_auto_sort))),
        ],
    );
    let updated = replace_entry(
        replace_entry(table, "editor", Some(editor_section)),
        "attention",
        Some(attention_section),
    );
    let content = toml::to_string(&updated).map_err(|error| error.to_string())?;
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, content))
        .map_err(|error| format!("{}: {error}", path.display()))
}

fn build_section<const N: usize>(
    table: &Table,
    name: &str,
    entries: [(&str, Option<Value>); N],
) -> Value {
    let section = table
        .get(name)
        .and_then(Value::as_table)
        .cloned()
        .unwrap_or_default();
    Value::Table(entries.into_iter().fold(section, |section, (key, value)| {
        replace_entry(section, key, value)
    }))
}

fn replace_entry(table: Table, key: &str, value: Option<Value>) -> Table {
    table
        .into_iter()
        .filter(|(name, _)| name != key)
        .chain(value.map(|value| (key.to_string(), value)))
        .collect()
}

fn build_text_value(text: &str) -> Option<Value> {
    Some(text.trim())
        .filter(|text| !text.is_empty())
        .map(|text| Value::String(text.to_string()))
}

fn read_settings() -> Result<Settings, String> {
    let user = get_user_config_path()
        .map_or_else(|| Ok(None), |path| read_layer(&path))?
        .unwrap_or_default();
    let repo = read_repo_layer()?;
    Ok(Settings {
        editor: read_env(EDITOR_ENV)
            .or(user.editor.command)
            .or(repo.editor.command)
            .filter(|command| !command.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_EDITOR.to_string()),
        attention_command: read_env(ATTENTION_ENV)
            .or(user.attention.command)
            .or(repo.attention.command)
            .filter(|command| !command.trim().is_empty()),
        attention_auto: read_env_flag(ATTENTION_AUTO_ENV)
            .or(user.attention.auto)
            .or(repo.attention.auto)
            .unwrap_or(false),
        attention_auto_sort: read_env_flag(ATTENTION_AUTO_SORT_ENV)
            .or(user.attention.auto_sort)
            .or(repo.attention.auto_sort)
            .unwrap_or(false),
        default_attention_command: find_default_attention_command(),
    })
}

pub fn run_trust() -> ExitCode {
    match trust_repo_config() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("dinoculus: {error}");
            ExitCode::FAILURE
        }
    }
}

fn trust_repo_config() -> Result<bool, String> {
    if !io::stdin().is_terminal() {
        return Err("trust needs a terminal".to_string());
    }
    let (toplevel, path) = find_repo_config().ok_or(NO_REPO_CONFIG)?;
    let content = read_config(&path)?.ok_or(NO_REPO_CONFIG)?;
    print!(
        "{}\n\n{}\n\nTrust it? [y/N] ",
        path.display(),
        content.trim_end()
    );
    io::stdout().flush().map_err(|error| error.to_string())?;
    let answer = io::stdin()
        .lines()
        .next()
        .transpose()
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
        return Ok(false);
    }
    let dir = get_trusted_dir().ok_or("no state directory: set HOME or XDG_STATE_HOME")?;
    fs::create_dir_all(&dir)
        .and_then(|()| fs::write(dir.join(build_trust_key(&toplevel)), &content))
        .map(|()| true)
        .map_err(|error| format!("cannot record trust: {error}"))
}

pub fn read_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

pub fn read_env_flag(name: &str) -> Option<bool> {
    read_env(name).map(|value| value != "0")
}

fn get_user_config_path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|dir| dir.join("dinoculus/config.toml"))
}

pub fn get_state_dir() -> Option<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .map(|state| state.join("dinoculus"))
}

pub fn get_repo_root() -> Option<PathBuf> {
    run_shell("git rev-parse --show-toplevel", None, Some(TIMEOUT))
        .ok()
        .map(|output| PathBuf::from(output.trim()))
}

fn find_repo_config() -> Option<(PathBuf, PathBuf)> {
    get_repo_root().map(|toplevel| {
        let path = toplevel.join(".dinoculus/config.toml");
        (toplevel, path)
    })
}

fn read_repo_layer() -> Result<Layer, String> {
    let Some((toplevel, path)) = find_repo_config() else {
        return Ok(Layer::default());
    };
    match read_config(&path)? {
        None => Ok(Layer::default()),
        Some(content) if is_trusted(&toplevel, &content) => parse_layer(&path, &content),
        Some(_) => {
            eprintln!(
                "dinoculus: {} is not trusted, run 'dinoculus trust'",
                path.display()
            );
            Ok(Layer::default())
        }
    }
}

fn read_layer(path: &Path) -> Result<Option<Layer>, String> {
    read_config(path)?
        .map(|content| parse_layer(path, &content))
        .transpose()
}

fn read_config(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn parse_layer(path: &Path, content: &str) -> Result<Layer, String> {
    toml::from_str(content).map_err(|error| format!("{}: {error}", path.display()))
}

fn get_trusted_dir() -> Option<PathBuf> {
    get_state_dir().map(|dir| dir.join("trusted"))
}

fn build_trust_key(toplevel: &Path) -> String {
    toplevel
        .to_string_lossy()
        .replace('%', "%25")
        .replace('/', "%2F")
}

fn is_trusted(toplevel: &Path, content: &str) -> bool {
    get_trusted_dir()
        .and_then(|dir| fs::read_to_string(dir.join(build_trust_key(toplevel))).ok())
        .is_some_and(|trusted| trusted == content)
}
