use std::env;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::command::{TIMEOUT, run_shell};

pub const DEFAULT_EDITOR: &str = "zed";
pub const EDITOR_ENV: &str = "DINOCULUS_EDITOR";
pub const DEFAULT_SORT_ENV: &str = "DINOCULUS_DEFAULT_SORT";
const NO_REPO_CONFIG: &str = "no .dinoculus/config.toml in this repo";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Layer {
    editor: EditorLayer,
    review: ReviewLayer,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct EditorLayer {
    command: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ReviewLayer {
    default_sort: Option<SortMode>,
    #[serde(rename = "font-size")]
    font_size: Option<i64>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SortMode {
    #[default]
    Default,
    Attention,
    Guided,
}

pub const MIN_FONT_SIZE: i64 = 8;
pub const MAX_FONT_SIZE: i64 = 32;
pub const DEFAULT_FONT_SIZE: i64 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontSize(u8);

impl FontSize {
    pub fn new(value: i64) -> Self {
        Self(value.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE) as u8)
    }

    pub const fn get(self) -> u8 {
        self.0
    }

    pub fn scale(self, base: f32) -> f32 {
        base * f32::from(self.0) / DEFAULT_FONT_SIZE as f32
    }
}

impl Default for FontSize {
    fn default() -> Self {
        Self::new(DEFAULT_FONT_SIZE)
    }
}

pub struct Settings {
    pub editor: String,
    pub default_sort: SortMode,
    pub font_size: FontSize,
}

static SETTINGS: LazyLock<RwLock<Arc<Settings>>> = LazyLock::new(|| {
    RwLock::new(Arc::new(Settings {
        editor: DEFAULT_EDITOR.to_string(),
        default_sort: SortMode::Guided,
        font_size: FontSize::default(),
    }))
});

pub fn get_settings() -> Arc<Settings> {
    SETTINGS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn get_font_size() -> FontSize {
    SETTINGS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .font_size
}

pub fn load_settings() -> Result<(), String> {
    let settings = Arc::new(read_settings()?);
    *SETTINGS.write().unwrap_or_else(PoisonError::into_inner) = settings;
    Ok(())
}

pub fn write_user_settings(
    editor: &str,
    default_sort: SortMode,
    font_size: FontSize,
) -> Result<(), String> {
    update_user_config(|table| {
        let editor_section =
            build_section(&table, "editor", [("command", build_text_value(editor))]);
        let review_section = build_section(
            &table,
            "review",
            [
                ("default_sort", Value::try_from(default_sort).ok()),
                (
                    "font-size",
                    Some(Value::Integer(i64::from(font_size.get()))),
                ),
            ],
        );
        replace_entry(
            replace_entry(table, "editor", Some(editor_section)),
            "review",
            Some(review_section),
        )
    })
}

/// Updates the runtime value without writing the config. Saving is handled by the Settings modal.
pub fn set_font_size(font_size: FontSize) {
    let mut settings = SETTINGS.write().unwrap_or_else(PoisonError::into_inner);
    *settings = Arc::new(with_font_size(&settings, font_size));
}

fn with_font_size(settings: &Settings, font_size: FontSize) -> Settings {
    Settings {
        editor: settings.editor.clone(),
        default_sort: settings.default_sort,
        font_size,
    }
}

fn update_user_config(update: impl FnOnce(Table) -> Table) -> Result<(), String> {
    let path = get_user_config_path().ok_or("no config directory: set HOME or XDG_CONFIG_HOME")?;
    let table = read_config(&path)?.map_or_else(
        || Ok(Table::new()),
        |content| {
            toml::from_str::<Table>(&content)
                .map_err(|error| format!("{}: {error}", path.display()))
        },
    )?;
    let content = toml::to_string(&update(table)).map_err(|error| error.to_string())?;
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
        default_sort: read_env(DEFAULT_SORT_ENV)
            .and_then(|value| Value::String(value).try_into().ok())
            .or(user.review.default_sort)
            .or(repo.review.default_sort)
            .unwrap_or(SortMode::Guided),
        font_size: user
            .review
            .font_size
            .or(repo.review.font_size)
            .map(FontSize::new)
            .unwrap_or_default(),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_review(content: &str) -> ReviewLayer {
        match parse_layer(Path::new("test-config.toml"), content) {
            Ok(layer) => layer.review,
            Err(error) => panic!("invalid test config: {error}"),
        }
    }

    #[test]
    fn font_size_config_uses_the_review_key_and_shared_default() {
        let configured = parse_review("[review]\nfont-size = 18");
        assert_eq!(configured.font_size, Some(18));
        assert_eq!(
            configured.font_size.map(FontSize::new).unwrap_or_default(),
            FontSize::new(18)
        );

        let missing = parse_review("[review]\ndefault_sort = \"guided\"");
        assert_eq!(
            missing.font_size.map(FontSize::new).unwrap_or_default(),
            FontSize::default()
        );
    }

    #[test]
    fn font_size_config_is_clamped_and_invalid_values_are_rejected() {
        for (configured, expected) in [
            (-4, MIN_FONT_SIZE),
            (0, MIN_FONT_SIZE),
            (99, MAX_FONT_SIZE),
        ] {
            let content = format!("[review]\nfont-size = {configured}");
            let review = parse_review(&content);
            assert_eq!(
                review.font_size.map(FontSize::new).unwrap_or_default(),
                FontSize::new(expected)
            );
        }
        assert!(
            parse_layer(
                Path::new("test-config.toml"),
                "[review]\nfont-size = \"large\""
            )
            .is_err()
        );
    }

    #[test]
    fn runtime_font_size_preserves_other_settings_and_restores_its_snapshot() {
        let original = Settings {
            editor: DEFAULT_EDITOR.to_string(),
            default_sort: SortMode::Guided,
            font_size: FontSize::default(),
        };
        let changed = with_font_size(&original, FontSize::new(18));
        assert_eq!(changed.font_size, FontSize::new(18));
        assert_eq!(changed.editor, original.editor);
        assert!(matches!(changed.default_sort, SortMode::Guided));
        assert_eq!(original.font_size, FontSize::default());

        let restored = with_font_size(&changed, original.font_size);
        assert_eq!(restored.font_size, original.font_size);
        assert_eq!(restored.editor, original.editor);
        assert!(matches!(restored.default_sort, SortMode::Guided));
    }
}
