mod attention;
mod badge;
mod button;
mod command;
mod diff;
#[cfg(target_os = "macos")]
mod dock_icon;
mod drafts;
mod file_icons;
mod folder;
mod highlight;
mod load;
mod loading;
mod markdown;
#[cfg(target_os = "macos")]
mod native_menu;
mod review;
mod scrollbar;
mod search;
mod settings;
mod spinner;
mod stolen_line;
mod submit;
mod text_zoom;
mod theme;
mod trace;
mod tree;
mod update;
mod version;
mod window_chrome;

use std::cell::Cell;
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use clap::{ArgGroup, CommandFactory, Parser, Subcommand, error::ErrorKind};
use gpui::{
    App, AppContext, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowHandle, WindowOptions,
    actions, point, px, size,
};
use gpui_component::Root;
use gpui_platform::application;

use crate::command::{TIMEOUT, run_shell};
use crate::load::{
    LoadCheck, LoadStep, Loaded, build_local_changes_load, check_load, check_raw, load_raw,
    load_review,
};
use crate::loading::{LoadProgress, LoadingView};
use crate::review::file_finder::bind_file_finder_keys;
use crate::review::review_keys::{OpenSettings, bind_review_keys};
use crate::review::search_bar::bind_search_keys;
use crate::review::{Commands, ReviewView};
use crate::settings::get_repo_root;

actions!(dinoculus, [Quit]);

const ENVIRONMENT_HELP: &str = "Environment:
  DINOCULUS_EDITOR        Editor command, overrides the config files
  DINOCULUS_DEFAULT_SORT  default, attention or guided
  DINOCULUS_NO_UPDATE=1   Disable self-update
Exit codes: 0 success, 1 load, settings or check failure, 2 usage error
Load and submit JSON format: dinoculus help contract
Validate a load: dinoculus check <file> | dinoculus check --load <command>";

const CONTRACT: &str = include_str!("../docs/adapter-contract.md");

#[derive(Parser)]
#[command(
    version = env!("DINOCULUS_VERSION"),
    about,
    args_conflicts_with_subcommands = true,
    disable_help_subcommand = true,
    after_help = ENVIRONMENT_HELP
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(
        long,
        value_name = "COMMAND",
        conflicts_with = "file",
        help = "Shell command printing the load JSON"
    )]
    load: Option<String>,
    #[arg(
        long,
        value_name = "COMMAND",
        requires = "load",
        help = "Shell command receiving the submission JSON on stdin"
    )]
    submit: Option<String>,
    #[arg(
        long,
        help = "Print the submission JSON to stdout; with --submit, choose at submit time"
    )]
    stdout: bool,
    #[arg(help = "Unified diff or load JSON file, or a folder to review")]
    file: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Update dinoculus to the latest release")]
    Update {
        #[arg(long, help = "Check and install without output")]
        background: bool,
    },
    #[command(about = "Print the local git diff as load JSON")]
    GitDiff,
    #[command(about = "Print a folder's files as load JSON")]
    Folder { dir: PathBuf },
    #[command(about = "Trust this repo's .dinoculus/config.toml")]
    Trust,
    #[command(about = "Validate a load without opening a window")]
    #[command(group(ArgGroup::new("input").required(true).args(["file", "load"])))]
    Check {
        #[arg(
            long,
            value_name = "COMMAND",
            help = "Shell command printing the load JSON"
        )]
        load: Option<String>,
        #[arg(help = "Unified diff or load JSON file, or a folder")]
        file: Option<PathBuf>,
    },
    #[command(
        about = "Print help for a subcommand, or `contract` for the load and submit JSON format"
    )]
    Help {
        #[arg(value_name = "SUBCOMMAND|contract")]
        topic: Option<String>,
    },
}

enum Source {
    Command(String),
    File(PathBuf),
    Stdin(String),
}

fn main() -> ExitCode {
    let cli = Cli::try_parse().unwrap_or_else(|error| {
        if error.kind() == ErrorKind::DisplayVersion && io::stdout().is_terminal() {
            version::print_banner();
            std::process::exit(0);
        }
        error.exit()
    });
    match cli.command {
        Some(Command::Update { background: true }) => update::run_background(),
        Some(Command::Update { background: false }) => update::run_foreground(),
        Some(Command::GitDiff) => print_git_diff_load(),
        Some(Command::Folder { dir }) => folder::print_folder_load(&dir),
        Some(Command::Trust) => settings::run_trust(),
        Some(Command::Check { load, file }) => check_review(load, file),
        Some(Command::Help { topic }) => print_help_topic(topic.as_deref()),
        None => open_review(cli.load, cli.submit, cli.stdout, cli.file),
    }
}

fn open_review(
    load: Option<String>,
    submit: Option<String>,
    stdout: bool,
    file: Option<PathBuf>,
) -> ExitCode {
    let source = load
        .map(Source::Command)
        .or_else(|| file.map(get_file_source))
        .or_else(|| read_piped_stdin().map(Source::Stdin))
        .or_else(|| get_default_load_command().map(Source::Command))
        .unwrap_or_else(|| {
            Cli::command()
                .error(
                    ErrorKind::MissingRequiredArgument,
                    "not inside a git work tree: pass --load, a file, or a diff on stdin",
                )
                .exit()
        });
    if let Err(error) = settings::load_settings() {
        eprintln!("dinoculus: {error}");
        return ExitCode::FAILURE;
    }
    update::start_at_launch();
    let failed = Rc::new(Cell::new(false));
    let failed_flag = failed.clone();
    application()
        .with_assets(file_icons::Assets)
        .run(move |cx| open_review_window(source, submit, stdout, failed_flag, cx));
    if failed.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn check_review(load: Option<String>, file: Option<PathBuf>) -> ExitCode {
    load.or_else(|| file.as_deref().and_then(get_folder_load_command))
        .map(|command| run_shell(&command, None, None).map(|output| check_load(&output)))
        .or_else(|| file.map(check_file))
        .map_or(ExitCode::FAILURE, print_load_check)
}

fn check_file(path: PathBuf) -> Result<LoadCheck, String> {
    fs::read(&path)
        .map_err(|error| format!("{}: {error}", path.display()))
        .map(|bytes| check_raw(&String::from_utf8_lossy(&bytes), &get_file_title(&path)))
}

fn print_load_check(result: Result<LoadCheck, String>) -> ExitCode {
    let LoadCheck {
        unknown_keys,
        errors,
    } = result.unwrap_or_else(|error| LoadCheck {
        unknown_keys: Vec::new(),
        errors: vec![error],
    });
    let report: String = unknown_keys
        .iter()
        .map(|key| format!("dinoculus: warning: unknown key {key}\n"))
        .chain(errors.iter().map(|error| format!("dinoculus: {error}\n")))
        .collect();
    eprint!("{report}");
    if errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_help_topic(topic: Option<&str>) -> ExitCode {
    let mut command = Cli::command();
    command.build();
    match topic {
        None => print_command_help(&mut command),
        Some("contract") => print_contract(),
        Some(name) => match command.find_subcommand_mut(name) {
            Some(subcommand) => print_command_help(subcommand),
            None => {
                let topics: Vec<&str> = command
                    .get_subcommands()
                    .map(clap::Command::get_name)
                    .chain(["contract"])
                    .collect();
                command
                    .error(
                        ErrorKind::InvalidValue,
                        format!(
                            "unknown help topic '{name}', expected one of: {}",
                            topics.join(", ")
                        ),
                    )
                    .exit()
            }
        },
    }
}

fn print_command_help(command: &mut clap::Command) -> ExitCode {
    command
        .print_help()
        .map_or(ExitCode::FAILURE, |()| ExitCode::SUCCESS)
}

fn print_contract() -> ExitCode {
    print!("{CONTRACT}");
    ExitCode::SUCCESS
}

fn read_source(
    source: Source,
    report: &dyn Fn(LoadStep),
) -> Result<(Option<String>, Loaded), String> {
    match source {
        Source::Command(command) => {
            load_review(&command, report).map(|loaded| (Some(command), loaded))
        }
        Source::File(path) => {
            let title = get_file_title(&path);
            report(LoadStep::Reading);
            fs::read(&path)
                .map_err(|error| format!("{}: {error}", path.display()))
                .and_then(|bytes| load_raw(&String::from_utf8_lossy(&bytes), &title, report))
                .map(|loaded| (None, loaded))
        }
        Source::Stdin(content) => load_raw(&content, "stdin", report).map(|loaded| (None, loaded)),
    }
}

fn read_piped_stdin() -> Option<String> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        return None;
    }
    let mut bytes = Vec::new();
    stdin.lock().read_to_end(&mut bytes).ok()?;
    let content = String::from_utf8_lossy(&bytes).into_owned();
    if content.trim().is_empty() {
        return None;
    }
    Some(content)
}

fn get_file_title(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn get_file_source(path: PathBuf) -> Source {
    get_folder_load_command(&path).map_or(Source::File(path), Source::Command)
}

fn get_folder_load_command(path: &Path) -> Option<String> {
    let dir = fs::canonicalize(path).ok().filter(|dir| dir.is_dir())?;
    let executable = env::current_exe().ok()?;
    Some(format!(
        "{} folder {}",
        quote_path(&executable),
        quote_path(&dir)
    ))
}

fn get_default_load_command() -> Option<String> {
    get_repo_root()?;
    let executable = env::current_exe().ok()?;
    Some(format!("{} git-diff", quote_path(&executable)))
}

fn quote_path(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}

fn build_git_diff_load() -> Result<serde_json::Value, String> {
    let root = get_repo_root().ok_or("not inside a git repository")?;
    let diff = run_shell(
        "git -c core.quotePath=false diff HEAD --no-color --no-ext-diff",
        None,
        Some(TIMEOUT),
    )?;
    Ok(build_local_changes_load(&get_file_title(&root), &diff))
}

fn print_git_diff_load() -> ExitCode {
    match build_git_diff_load() {
        Ok(load) => {
            println!("{load}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn open_review_window(
    source: Source,
    submit: Option<String>,
    stdout: bool,
    failed: Rc<Cell<bool>>,
    cx: &mut App,
) {
    #[cfg(target_os = "macos")]
    dock_icon::set_dock_icon();
    gpui_component::init(cx);
    bind_search_keys(cx);
    bind_file_finder_keys(cx);
    bind_review_keys(cx);
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.set_menus(vec![Menu {
        name: "dinoculus".into(),
        items: vec![
            MenuItem::action("Settings…", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Quit dinoculus", Quit),
        ],
        disabled: false,
    }]);
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("dinoculus".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(12.))),
        }),
        window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
        window_background: if cfg!(target_os = "linux") {
            WindowBackgroundAppearance::Transparent
        } else {
            WindowBackgroundAppearance::Opaque
        },
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1440.), px(920.)),
            cx,
        ))),
        ..WindowOptions::default()
    };
    let progress = Arc::new(LoadProgress::default());
    let open_progress = progress.clone();
    let open = cx.open_window(options, move |window, cx| {
        theme::apply_appearance(window.appearance(), cx);
        cx.new(|cx| LoadingView::new(open_progress.clone(), window, cx))
    });
    cx.spawn(async move |cx| match open.await {
        Ok(handle) => cx.update(|cx| {
            cx.activate(true);
            start_load(source, submit, stdout, failed, progress, handle, cx);
        }),
        Err(error) => cx.update(|cx| {
            eprintln!("dinoculus: cannot open window: {error}");
            cx.quit();
        }),
    })
    .detach();
}

fn start_load(
    source: Source,
    submit: Option<String>,
    stdout: bool,
    failed: Rc<Cell<bool>>,
    progress: Arc<LoadProgress>,
    handle: WindowHandle<LoadingView>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move { read_source(source, &|step| progress.report(step)) })
            .await;
        handle
            .update(cx, |view, window, cx| match result {
                Ok((load, loaded)) => {
                    window.replace_root(cx, |window, cx| {
                        let view = cx.new(|cx| {
                            ReviewView::new(
                                Commands {
                                    load,
                                    submit,
                                    stdout,
                                },
                                loaded,
                                window,
                                cx,
                            )
                        });
                        Root::new(view, window, cx)
                    });
                }
                Err(error) => {
                    eprintln!("dinoculus: {error}");
                    failed.set(true);
                    view.show_error(error.into(), cx);
                }
            })
            .ok();
    })
    .detach();
}
