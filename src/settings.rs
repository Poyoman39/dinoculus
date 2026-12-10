use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::command::{TIMEOUT, run_shell};
use crate::update::get_state_dir;

const DEFAULT_EDITOR: &str = "zed";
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
}

impl Layer {
    fn merge(self, lower: Layer) -> Layer {
        Layer {
            editor: EditorLayer {
                command: self.editor.command.or(lower.editor.command),
            },
            attention: AttentionLayer {
                command: self.attention.command.or(lower.attention.command),
                auto: self.attention.auto.or(lower.attention.auto),
            },
        }
    }
}

pub struct Settings {
    pub editor: String,
    pub attention_command: Option<String>,
    pub attention_auto: bool,
}

static SETTINGS: LazyLock<Result<Settings, String>> = LazyLock::new(read_settings);
static DEFAULT_SETTINGS: LazyLock<Settings> = LazyLock::new(|| build_settings(Layer::default()));

pub fn get_settings() -> &'static Settings {
    SETTINGS.as_ref().unwrap_or(&DEFAULT_SETTINGS)
}

pub fn check_settings() -> Result<(), String> {
    SETTINGS.as_ref().map(|_| ()).map_err(Clone::clone)
}

fn read_settings() -> Result<Settings, String> {
    let user = get_user_config_path()
        .map_or_else(|| Ok(None), |path| read_layer(&path))?
        .unwrap_or_default();
    let repo = read_repo_layer()?;
    Ok(build_settings(read_env_layer().merge(user).merge(repo)))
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
    io::stdin()
        .is_terminal()
        .then_some(())
        .ok_or("trust needs a terminal")?;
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

fn read_env_layer() -> Layer {
    Layer {
        editor: EditorLayer {
            command: read_env("DINOCULUS_EDITOR"),
        },
        attention: AttentionLayer {
            command: read_env("DINOCULUS_ATTENTION"),
            auto: read_env("DINOCULUS_ATTENTION_AUTO").map(|value| value == "1"),
        },
    }
}

fn read_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn build_settings(layer: Layer) -> Settings {
    Settings {
        editor: layer
            .editor
            .command
            .filter(|command| !command.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_EDITOR.to_string()),
        attention_command: layer
            .attention
            .command
            .filter(|command| !command.trim().is_empty()),
        attention_auto: layer.attention.auto.unwrap_or(false),
    }
}

fn get_user_config_path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|dir| dir.join("dinoculus/config.toml"))
}

fn find_repo_config() -> Option<(PathBuf, PathBuf)> {
    run_shell("git rev-parse --show-toplevel", None, Some(TIMEOUT))
        .ok()
        .map(|output| PathBuf::from(output.trim()))
        .map(|toplevel| {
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
