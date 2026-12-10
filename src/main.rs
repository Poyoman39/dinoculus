mod attention;
mod badge;
mod button;
mod command;
mod diff;
mod dim;
#[cfg(target_os = "macos")]
mod dock_icon;
mod drafts;
mod highlight;
mod load;
mod loading;
mod markdown;
mod mode;
mod panel;
mod review;
mod review_keys;
mod rows;
mod scrollbar;
mod search;
mod search_bar;
mod settings;
mod settings_modal;
mod sidebar;
mod submit;
mod theme;
mod trace;
mod tree;
mod update;

use std::cell::Cell;
use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser, Subcommand};
use gpui::{
    App, AppContext, Application, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions,
    WindowBounds, WindowHandle, WindowOptions, actions, point, px, size,
};
use gpui_component::Root;

use crate::command::{TIMEOUT, run_shell};
use crate::load::{Loaded, load_raw, load_review, local_changes_load};
use crate::loading::LoadingView;
use crate::review::{Commands, ReviewView};
use crate::review_keys::{OpenSettings, bind_review_keys};
use crate::search_bar::bind_search_keys;

actions!(dinoculus, [Quit]);

#[derive(Parser)]
#[command(version, about, args_conflicts_with_subcommands = true)]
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
    #[arg(long, help = "Print the submission JSON to stdout instead of running --submit")]
    stdout: bool,
    #[arg(help = "Unified diff or load JSON file")]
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
    #[command(about = "Trust this repo's .dinoculus/config.toml")]
    Trust,
}

enum Source {
    Command(String),
    File(PathBuf),
    Stdin(String),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Update { background: true }) => update::run_background(),
        Some(Command::Update { background: false }) => update::run_foreground(),
        Some(Command::GitDiff) => print_git_diff_load(),
        Some(Command::Trust) => settings::run_trust(),
        None => open_review(cli.load, cli.submit.filter(|_| !cli.stdout), cli.file),
    }
}

fn open_review(load: Option<String>, submit: Option<String>, file: Option<PathBuf>) -> ExitCode {
    let source = load
        .map(Source::Command)
        .or_else(|| file.map(Source::File))
        .or_else(|| piped_stdin().map(Source::Stdin))
        .or_else(|| default_load_command().map(Source::Command))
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
    Application::new().run(move |cx| open_review_window(source, submit, failed_flag, cx));
    if failed.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn read_source(source: Source) -> Result<(Option<String>, Loaded), String> {
    match source {
        Source::Command(command) => load_review(&command).map(|loaded| (Some(command), loaded)),
        Source::File(path) => fs::read(&path)
            .map_err(|error| format!("{}: {error}", path.display()))
            .and_then(|bytes| load_raw(&String::from_utf8_lossy(&bytes), &file_title(&path)))
            .map(|loaded| (None, loaded)),
        Source::Stdin(content) => load_raw(&content, "stdin").map(|loaded| (None, loaded)),
    }
}

fn piped_stdin() -> Option<String> {
    let stdin = io::stdin();
    (!stdin.is_terminal()).then_some(())?;
    stdin
        .lock()
        .bytes()
        .collect::<io::Result<Vec<u8>>>()
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .filter(|content| !content.trim().is_empty())
}

fn file_title(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn default_load_command() -> Option<String> {
    run_shell("git rev-parse --is-inside-work-tree", None, Some(TIMEOUT))
        .ok()
        .filter(|inside| inside.trim() == "true")?;
    let executable = env::current_exe().ok()?;
    let quoted = executable.to_string_lossy().replace('\'', r"'\''");
    Some(format!("'{quoted}' git-diff"))
}

fn print_git_diff_load() -> ExitCode {
    let loaded =
        run_shell("git rev-parse --show-toplevel", None, Some(TIMEOUT)).and_then(|toplevel| {
            run_shell(
                "git diff HEAD --no-color --no-ext-diff",
                None,
                Some(TIMEOUT),
            )
            .map(|diff| (toplevel, diff))
        });
    match loaded {
        Ok((toplevel, diff)) => {
            println!(
                "{}",
                local_changes_load(&file_title(Path::new(toplevel.trim())), &diff)
            );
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
    failed: Rc<Cell<bool>>,
    cx: &mut App,
) {
    #[cfg(target_os = "macos")]
    dock_icon::set_dock_icon();
    gpui_component::init(cx);
    bind_search_keys(cx);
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
    }]);
    cx.on_window_closed(|cx| cx.quit()).detach();
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("dinoculus".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(12.))),
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1440.), px(920.)),
            cx,
        ))),
        ..WindowOptions::default()
    };
    match cx.open_window(options, |window, cx| {
        theme::apply_appearance(window.appearance(), cx);
        cx.new(|cx| LoadingView::new(window, cx))
    }) {
        Ok(handle) => {
            cx.activate(true);
            start_load(source, submit, failed, handle, cx);
        }
        Err(error) => {
            eprintln!("dinoculus: cannot open window: {error}");
            cx.quit();
        }
    }
}

fn start_load(
    source: Source,
    submit: Option<String>,
    failed: Rc<Cell<bool>>,
    handle: WindowHandle<LoadingView>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move { read_source(source) })
            .await;
        handle
            .update(cx, |view, window, cx| match result {
                Ok((load, loaded)) => {
                    window.replace_root(cx, |window, cx| {
                        let view = cx.new(|cx| {
                            ReviewView::new(Commands { load, submit }, loaded, window, cx)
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
