mod badge;
mod button;
mod command;
mod diff;
#[cfg(target_os = "macos")]
mod dock_icon;
mod highlight;
mod input;
mod load;
mod mode;
mod panel;
mod review;
mod rows;
mod scrollbar;
mod search;
mod search_bar;
mod sidebar;
mod submit;
mod theme;
mod trace;
mod tree;
mod update;

use std::env;
use std::path::Path;
use std::process::ExitCode;

use gpui::{
    App, AppContext, Application, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions,
    actions, point, px, size,
};

use serde_json::json;

use crate::command::run_shell;
use crate::input::bind_input_keys;
use crate::load::{Loaded, load_review};
use crate::review::{Commands, ReviewView};
use crate::search_bar::bind_search_keys;

actions!(dinoculus, [Quit]);

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    if arguments == ["--version"] {
        println!("dinoculus {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if arguments == ["update"] {
        return update::run_foreground();
    }
    if arguments == ["update", "--background"] {
        return update::run_background();
    }
    if arguments == ["git-diff"] {
        return print_git_diff_load();
    }
    let Some(commands) = default_commands(&arguments).or_else(|| parse_commands(&arguments)) else {
        eprintln!("usage: dinoculus --load '<shell command>' --submit '<shell command>'");
        return ExitCode::from(2);
    };
    update::start_at_launch();
    match load_review(&commands.load) {
        Ok(loaded) => {
            Application::new().run(move |cx| open_review_window(commands, loaded, cx));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("dinoculus: {error}");
            ExitCode::FAILURE
        }
    }
}

fn parse_commands(arguments: &[String]) -> Option<Commands> {
    let value_of = |flag: &str| {
        arguments
            .as_chunks::<2>()
            .0
            .iter()
            .find(|[name, _]| name == flag)
            .map(|[_, value]| value.clone())
    };
    (arguments.len() == 4).then_some(())?;
    Some(Commands {
        load: value_of("--load")?,
        submit: Some(value_of("--submit")?),
    })
}

fn default_commands(arguments: &[String]) -> Option<Commands> {
    arguments.is_empty().then_some(())?;
    run_shell("git rev-parse --is-inside-work-tree", None)
        .ok()
        .filter(|inside| inside.trim() == "true")?;
    let executable = env::current_exe().ok()?;
    let quoted = executable.to_string_lossy().replace('\'', r"'\''");
    Some(Commands {
        load: format!("'{quoted}' git-diff"),
        submit: None,
    })
}

fn print_git_diff_load() -> ExitCode {
    let loaded = run_shell("git rev-parse --show-toplevel", None).and_then(|toplevel| {
        run_shell("git diff HEAD --no-color --no-ext-diff", None).map(|diff| (toplevel, diff))
    });
    match loaded {
        Ok((toplevel, diff)) => {
            let title = Path::new(toplevel.trim())
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let load = json!({
                "version": 1,
                "title": title,
                "mode": {
                    "label": "Local changes",
                    "accent": "violet",
                    "empty_hint": "Click a line to comment. Feedback prints to stdout.",
                    "submit_label": "Send feedback",
                    "events": []
                },
                "refs": { "head": "working tree", "base": "HEAD" },
                "diff": diff
            });
            println!("{load}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn open_review_window(commands: Commands, loaded: Loaded, cx: &mut App) {
    #[cfg(target_os = "macos")]
    dock_icon::set_dock_icon();
    bind_input_keys(cx);
    bind_search_keys(cx);
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_window_closed(|cx| cx.quit()).detach();
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(format!("dinoculus — {}", loaded.review.title).into()),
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
        cx.new(|cx| ReviewView::new(commands, loaded, window, cx))
    }) {
        Ok(_) => cx.activate(true),
        Err(error) => {
            eprintln!("dinoculus: cannot open window: {error}");
            cx.quit();
        }
    }
}
