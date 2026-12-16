use std::io::{BufRead, BufReader, Write};
use std::iter;
use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub const TIMEOUT: Duration = Duration::from_secs(60);

enum Event {
    Line(String),
    Exited(std::io::Result<Output>),
}

pub fn run_shell(
    command: &str,
    input: Option<&str>,
    timeout: Option<Duration>,
) -> Result<String, String> {
    run_shell_with_steps(command, input, timeout, &|_| {})
}

pub fn run_shell_with_steps(
    command: &str,
    input: Option<&str>,
    timeout: Option<Duration>,
    on_step: &dyn Fn(&str),
) -> Result<String, String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| format!("cannot run sh: {error}"))?;
    let pid = child.id();
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        let input = input.to_owned();
        thread::spawn(move || stdin.write_all(input.as_bytes()).ok());
    }
    let (sender, receiver) = mpsc::channel();
    let stderr = child.stderr.take();
    let line_sender = sender.clone();
    let reader = thread::spawn(move || {
        stderr.map(|stderr| {
            BufReader::new(stderr)
                .split(b'\n')
                .map_while(Result::ok)
                .try_for_each(|bytes| {
                    line_sender.send(Event::Line(String::from_utf8_lossy(&bytes).into_owned()))
                })
        })
    });
    thread::spawn(move || {
        let output = child.wait_with_output();
        reader.join().ok();
        sender.send(Event::Exited(output)).ok()
    });
    let deadline = timeout.map(|limit| Instant::now() + limit);
    let events: Vec<Event> = iter::from_fn(|| match deadline {
        Some(deadline) => deadline
            .checked_duration_since(Instant::now())
            .and_then(|remaining| receiver.recv_timeout(remaining).ok()),
        None => receiver.recv().ok(),
    })
    .inspect(|event| {
        if let Event::Line(line) = event {
            parse_step(line).map(on_step);
        }
    })
    .collect();
    let exited = events.iter().find_map(|event| match event {
        Event::Exited(output) => Some(output),
        Event::Line(_) => None,
    });
    match exited {
        Some(Ok(output)) if output.status.success() => {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        }
        Some(Ok(output)) => Err(find_first_error(&events).map_or_else(
            || format!("command failed ({})", output.status),
            str::to_string,
        )),
        Some(Err(error)) => Err(format!("command failed: {error}")),
        None => {
            unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
            Err(format!(
                "command timed out after {}s",
                timeout.unwrap_or_default().as_secs()
            ))
        }
    }
}

fn parse_step(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("step:")
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn find_first_error(events: &[Event]) -> Option<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Line(line) => Some(line.trim()),
            Event::Exited(_) => None,
        })
        .find(|line| !line.is_empty() && parse_step(line).is_none())
}

#[cfg(test)]
mod tests {
    use super::parse_step;

    #[test]
    fn parses_step_lines_only() {
        assert_eq!(
            parse_step("  step:  Fetching PR threads  "),
            Some("Fetching PR threads")
        );
        assert_eq!(parse_step("warning: x"), None);
        assert_eq!(parse_step("steps: x"), None);
    }
}
