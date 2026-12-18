use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axoupdater::{AxoUpdater, AxoupdateError, UpdateRequest};
use semver::Version;

use crate::settings::{get_state_dir, read_env_flag};

const REPO: &str = "https://github.com/Poyoman39/dinoculus";
const BACKGROUND_DEADLINE: Duration = Duration::from_secs(5 * 60);
const CHECK_INTERVAL_MS: u64 = 24 * 60 * 60 * 1000;

enum Receipt {
    Ours,
    Missing,
    Other { prefix: String },
    Homebrew,
}

enum Outcome {
    UpToDate {
        latest: Option<Version>,
    },
    Updated {
        from: Version,
        to: Version,
        name: Option<String>,
    },
    NoReceipt,
    OtherReceipt {
        prefix: String,
    },
    Homebrew,
}

pub fn run_foreground() -> ExitCode {
    let running = get_running();
    println!("dinoculus {running}");
    match run_update(&mut AxoUpdater::new_for("dinoculus"), &running, true) {
        Ok(Outcome::UpToDate { .. }) => {
            println!("dinoculus {running} is up to date.");
            ExitCode::SUCCESS
        }
        Ok(Outcome::Updated { from, to, name }) => {
            println!(
                "Updated {from} → {}. The new version runs from the next launch.",
                to_target_label(&to, name.as_deref())
            );
            run_installed_version();
            ExitCode::SUCCESS
        }
        Ok(Outcome::NoReceipt) => print_reinstall(
            "No install receipt was found (a cargo or dev install), so dinoculus cannot update itself.",
            &running,
        ),
        Ok(Outcome::OtherReceipt { prefix }) => print_reinstall(
            &format!(
                "The install receipt points to {prefix}, not this binary, so dinoculus cannot update itself."
            ),
            &running,
        ),
        Ok(Outcome::Homebrew) => {
            println!(
                "dinoculus was installed with Homebrew. Update it with:\n  brew upgrade poyoman39/tap/dinoculus"
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("dinoculus: update failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_installed_version() {
    let _ = io::stdout().flush();
    match env::current_exe().and_then(|exe| Command::new(exe).arg("--version").status()) {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("dinoculus: could not run the new version: exited with {status}"),
        Err(error) => eprintln!("dinoculus: could not run the new version: {error}"),
    }
}

pub fn run_background() -> ExitCode {
    let started = get_now_ms() / 1000;
    let Some(dir) = get_updates_dir() else {
        return ExitCode::SUCCESS;
    };
    let _lock = match acquire_lock(&dir) {
        Ok(Some(lock)) => lock,
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            println!("[{started}] update lock: {error}");
            return ExitCode::SUCCESS;
        }
    };
    std::thread::spawn(move || {
        std::thread::sleep(BACKGROUND_DEADLINE);
        println!(
            "[{started}] gave up after {} s",
            BACKGROUND_DEADLINE.as_secs()
        );
        std::process::exit(0);
    });
    let running = get_running();
    let line = match run_update(&mut AxoUpdater::new_for("dinoculus"), &running, false) {
        Ok(Outcome::UpToDate { latest }) => format!(
            "{running} is up to date (latest: {})",
            latest.map_or_else(|| "none".to_owned(), |version| version.to_string())
        ),
        Ok(Outcome::Updated { from, to, name }) => {
            format!(
                "updated {from} → {}; it runs from the next launch",
                to_target_label(&to, name.as_deref())
            )
        }
        Ok(Outcome::NoReceipt) => "no install receipt: not updating".to_owned(),
        Ok(Outcome::OtherReceipt { prefix }) => {
            format!("the receipt points to {prefix}: not updating")
        }
        Ok(Outcome::Homebrew) => "installed with Homebrew: not updating".to_owned(),
        Err(error) => format!("update failed: {error}"),
    };
    println!("[{started}] {line}");
    ExitCode::SUCCESS
}

pub fn start_at_launch() {
    if read_env_flag("DINOCULUS_NO_UPDATE").unwrap_or(false) {
        return;
    }
    let Some(dir) = get_updates_dir() else {
        return;
    };
    if !matches!(
        get_receipt(&mut AxoUpdater::new_for("dinoculus")),
        Receipt::Ours
    ) {
        return;
    }
    let last_check = fs::read_to_string(dir.join("last-check"))
        .ok()
        .and_then(|text| text.trim().parse().ok());
    let now = get_now_ms();
    if !is_check_due(last_check, now) {
        return;
    }
    if !matches!(acquire_lock(&dir), Ok(Some(_))) {
        return;
    }
    if spawn_background(&dir).is_ok() {
        fs::write(dir.join("last-check"), now.to_string()).ok();
    }
}

fn spawn_background(dir: &Path) -> io::Result<()> {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("update.log"))?;
    Command::new(env::current_exe()?)
        .args(["update", "--background"])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .process_group(0)
        .spawn()
        .map(|_| ())
}

fn get_updates_dir() -> Option<PathBuf> {
    get_state_dir().map(|dir| dir.join("updates"))
}

fn acquire_lock(dir: &Path) -> io::Result<Option<File>> {
    fs::create_dir_all(dir)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("update.lock"))?;
    match unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } {
        0 => Ok(Some(file)),
        _ => match io::Error::last_os_error() {
            error if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            error => Err(error),
        },
    }
}

fn get_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

fn get_running() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_else(|_| Version::new(0, 0, 0))
}

fn is_check_due(last_check: Option<u64>, now: u64) -> bool {
    last_check.is_none_or(|last| now.saturating_sub(last) >= CHECK_INTERVAL_MS)
}

fn get_newer(running: &Version, latest: Option<Version>) -> Option<Version> {
    latest
        .filter(|version| version > running && (!running.pre.is_empty() || version.pre.is_empty()))
}

fn get_receipt(updater: &mut AxoUpdater) -> Receipt {
    let homebrew = env::current_exe()
        .and_then(fs::canonicalize)
        .is_ok_and(|exe| exe.to_string_lossy().contains("/Cellar/dinoculus/"));
    if homebrew {
        return Receipt::Homebrew;
    }
    match updater.load_receipt() {
        Ok(_) => {}
        Err(AxoupdateError::NoReceipt { .. }) => return Receipt::Missing,
        Err(error) => {
            return Receipt::Other {
                prefix: format!("an unreadable receipt ({error})"),
            };
        }
    }
    match updater.check_receipt_is_for_this_executable() {
        Ok(true) => Receipt::Ours,
        _ => Receipt::Other {
            prefix: updater
                .install_prefix_root()
                .map_or_else(|_| "another install".to_owned(), |path| path.to_string()),
        },
    }
}

fn run_update(
    updater: &mut AxoUpdater,
    running: &Version,
    output: bool,
) -> Result<Outcome, String> {
    match get_receipt(updater) {
        Receipt::Missing => return Ok(Outcome::NoReceipt),
        Receipt::Other { prefix } => return Ok(Outcome::OtherReceipt { prefix }),
        Receipt::Homebrew => return Ok(Outcome::Homebrew),
        Receipt::Ours => {}
    }
    updater.configure_version_specifier(if running.pre.is_empty() {
        UpdateRequest::Latest
    } else {
        UpdateRequest::LatestMaybePrerelease
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let latest = runtime
        .block_on(updater.query_new_version())
        .map_err(|error| error.to_string())?
        .and_then(|version| Version::parse(&version.to_string()).ok());
    let Some(to) = get_newer(running, latest.clone()) else {
        return Ok(Outcome::UpToDate { latest });
    };
    updater.configure_version_specifier(UpdateRequest::SpecificVersion(to.to_string()));
    if output {
        updater.enable_installer_output();
    } else {
        updater.disable_installer_output();
    }
    runtime
        .block_on(updater.run())
        .map_err(|error| error.to_string())?;
    Ok(Outcome::Updated {
        from: running.clone(),
        to,
        name: get_installed_name(),
    })
}

fn get_installed_name() -> Option<String> {
    Command::new(env::current_exe().ok()?)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|stdout| to_release_name(stdout.trim()))
}

fn to_release_name(version_line: &str) -> Option<String> {
    version_line
        .strip_suffix(')')
        .and_then(|head| head.rsplit_once(" ("))
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

fn to_target_label(to: &Version, name: Option<&str>) -> String {
    name.map_or_else(|| to.to_string(), |name| format!("{to} “{name}”"))
}

fn print_reinstall(reason: &str, running: &Version) -> ExitCode {
    let url = if running.pre.is_empty() {
        format!("{REPO}/releases/latest/download/dinoculus-installer.sh")
    } else {
        format!("{REPO}/releases/download/v{running}/dinoculus-installer.sh")
    };
    println!(
        "{reason}\nReinstall with the official installer:\n  curl --proto '=https' --tlsv1.2 -LsSf {url} | sh"
    );
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_version(text: &str) -> Version {
        Version::parse(text).expect("valid version")
    }

    #[test]
    fn never_installs_older_or_equal() {
        let running = to_version("1.2.0");
        assert_eq!(get_newer(&running, Some(to_version("1.2.0"))), None);
        assert_eq!(get_newer(&running, Some(to_version("1.1.9"))), None);
        assert_eq!(
            get_newer(&running, Some(to_version("1.2.1"))),
            Some(to_version("1.2.1"))
        );
    }

    #[test]
    fn reads_release_name_from_version_line() {
        assert_eq!(
            to_release_name("dinoculus 0.14.0 (Unblinking Iguanodon)"),
            Some("Unblinking Iguanodon".to_owned())
        );
        assert_eq!(to_release_name("dinoculus 0.8.1"), None);
    }

    #[test]
    fn prerelease_follows_prereleases() {
        let running = to_version("1.2.0-rc.1");
        assert_eq!(
            get_newer(&running, Some(to_version("1.2.0-rc.2"))),
            Some(to_version("1.2.0-rc.2"))
        );
        assert_eq!(get_newer(&running, Some(to_version("1.2.0-rc.1"))), None);
    }

    #[test]
    fn stable_ignores_prereleases() {
        let running = to_version("1.2.0");
        assert_eq!(get_newer(&running, Some(to_version("1.3.0-rc.1"))), None);
    }

    #[test]
    fn checks_once_a_day() {
        assert!(is_check_due(None, 0));
        assert!(!is_check_due(Some(1_000), 1_000 + CHECK_INTERVAL_MS - 1));
        assert!(is_check_due(Some(1_000), 1_000 + CHECK_INTERVAL_MS));
    }
}
