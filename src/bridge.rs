use serde_json::Value;
use std::env;
use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const STDOUT_LIMIT: usize = 16 * 1024 * 1024;
const STDERR_LIMIT: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Reply {
    pub data: Value,
    pub stderr: String,
    pub error: Option<String>,
}

impl Reply {
    fn failure(message: impl Into<String>) -> Self {
        Self {
            data: Value::Null,
            stderr: String::new(),
            error: Some(message.into()),
        }
    }
}

/// Runs one mcpc command. Cancellation stops the local CLI; a server may still
/// finish a call already sent through mcpc's detached session bridge.
pub fn run(args: &[String], input: Option<&str>, cancel: &AtomicBool) -> Reply {
    if cancel.load(Ordering::Relaxed) {
        return Reply::failure("Cancelled");
    }
    match command() {
        Ok(cmd) => execute(cmd, args, input, cancel),
        Err(message) => Reply::failure(message),
    }
}

#[cfg(not(windows))]
fn command() -> Result<Command, String> {
    let cmd = Command::new(env::var_os("MCPUI_MCPC").unwrap_or_else(|| "mcpc".into()));
    #[cfg(target_os = "macos")]
    let cmd = {
        let mut cmd = cmd;
        // Finder launches usually lack Homebrew and npm paths. Node scripts
        // using /usr/bin/env and stdio servers also need the augmented PATH.
        let path = env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
        let mut dirs: Vec<_> = env::split_paths(&path).collect();
        dirs.extend(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]);
        if let Some(home) = env::var_os("HOME").map(std::path::PathBuf::from) {
            for dir in [".local/bin", ".npm-global/bin", ".volta/bin"] {
                dirs.push(home.join(dir));
            }
        }
        cmd.env("PATH", env::join_paths(dirs).map_err(|e| e.to_string())?);
        cmd
    };
    Ok(cmd)
}

#[cfg(windows)]
fn command() -> Result<Command, String> {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;

    let path = env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<_> = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    if let Some(appdata) = env::var_os("APPDATA") {
        dirs.push(PathBuf::from(appdata).join("npm"));
    }
    let script = "node_modules/@apify/mcpc/bin/mcpc";
    let target = env::var_os("MCPUI_MCPC")
        .map(PathBuf::from)
        .or_else(|| {
            dirs.iter()
                .flat_map(|dir| [dir.join("mcpc.exe"), dir.join(script)])
                .find(|p| p.is_file())
        })
        .ok_or(
            "Install @apify/mcpc with npm or set MCPUI_MCPC to the mcpc executable or Node script.",
        )?;

    // npm's .cmd shim would pass user-controlled arguments through cmd.exe.
    // Only launch .exe files directly, even for an explicit override.
    let extension = target
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mut cmd = if extension == "exe" {
        Command::new(target)
    } else {
        let entry = match extension.as_str() {
            "cmd" | "bat" | "ps1" => target
                .parent()
                .ok_or("Invalid MCPUI_MCPC path")?
                .join(script),
            _ => target,
        };
        if !entry.is_file() {
            return Err(format!(
                "Missing mcpc script at {}. Set MCPUI_MCPC to @apify/mcpc/bin/mcpc or mcpc.exe.",
                entry.display()
            ));
        }
        let node = dirs
            .iter()
            .map(|dir| dir.join("node.exe"))
            .find(|p| p.is_file())
            .ok_or("Install Node.js 22.12 or later and put node.exe on PATH.")?;
        let mut cmd = Command::new(node);
        cmd.arg("--").arg(entry);
        cmd
    };
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    Ok(cmd)
}

fn stop(child: &mut Child) {
    // Also stop wrappers and their children. mcpc starts persistent session
    // bridges in their own process groups with stdin/out/err detached.
    #[cfg(unix)]
    let _ = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

fn capture(pipe: impl Read, limit: usize) -> io::Result<String> {
    let mut bytes = Vec::new();
    pipe.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other(format!(
            "exceeded {} MiB",
            limit / 1024 / 1024
        )));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

enum Pipe {
    Stdout(io::Result<String>),
    Stderr(io::Result<String>),
    Stdin(io::Result<()>),
}

fn execute(mut cmd: Command, args: &[String], input: Option<&str>, cancel: &AtomicBool) -> Reply {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = match cmd
        .arg("--json")
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            return Reply::failure(format!(
                "Could not start mcpc ({}): {e}. Check the installation or set MCPUI_MCPC to the executable path.",
                cmd.get_program().to_string_lossy()
            ));
        }
    };

    // A child can fill either output pipe before it reads any stdin. Keep
    // cancellation independent of all three blocking operations.
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let stdout_tx = tx.clone();
    thread::spawn(move || {
        let _ = stdout_tx.send(Pipe::Stdout(capture(out, STDOUT_LIMIT)));
    });
    let stderr_tx = tx.clone();
    thread::spawn(move || {
        let _ = stderr_tx.send(Pipe::Stderr(capture(err, STDERR_LIMIT)));
    });
    if let Some(input) = input {
        let body = input.to_owned();
        let mut stdin = child.stdin.take().unwrap();
        thread::spawn(move || {
            let result = stdin.write_all(body.as_bytes());
            drop(stdin);
            let _ = tx.send(Pipe::Stdin(result));
        });
    } else {
        drop(tx);
    }

    let mut stdout = String::new();
    let mut stderr = String::new();
    let mut write_error = None;
    let mut exited = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            if exited.is_none() {
                stop(&mut child);
            }
            return Reply::failure("Cancelled");
        }
        if exited.is_none() {
            match child.try_wait() {
                Ok(Some(status)) => exited = Some((status, Instant::now())),
                Ok(None) => {}
                Err(e) => {
                    stop(&mut child);
                    return Reply::failure(format!("Could not wait for mcpc: {e}"));
                }
            }
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Pipe::Stdout(Ok(text))) => stdout = text,
            Ok(Pipe::Stderr(Ok(text))) => stderr = text,
            Ok(Pipe::Stdin(result)) => {
                write_error = result
                    .err()
                    .map(|e| format!("Could not send input to mcpc: {e}"))
            }
            Ok(Pipe::Stdout(Err(e)) | Pipe::Stderr(Err(e))) => {
                if exited.is_none() {
                    stop(&mut child);
                }
                return Reply::failure(format!("mcpc output: {e}. Request fewer results."));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some((status, _)) = exited {
                    let mut reply = decode(
                        stdout,
                        stderr,
                        (!status.success()).then(|| status.to_string()),
                    );
                    reply.error = reply.error.or(write_error);
                    return reply;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // A wrapper may exit with a descendant still holding a pipe.
                if exited.is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(1)) {
                    return Reply::failure(
                        "mcpc exited but its pipes are still open. Check MCPUI_MCPC.",
                    );
                }
            }
        }
    }
}

fn parse(text: String) -> Value {
    if text.trim().is_empty() {
        return Value::Null;
    }
    if let Ok(value) = serde_json::from_str(&text) {
        return value;
    }
    let records: Result<Vec<Value>, _> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(serde_json::from_str)
        .collect();
    match records {
        Ok(records) => Value::Array(records),
        Err(_) => Value::String(text),
    }
}

fn message(data: &Value) -> Option<&str> {
    if data["isError"] == true {
        return Some(
            data["content"]
                .as_array()
                .and_then(|items| {
                    items
                        .iter()
                        .find_map(|item| item["text"].as_str().filter(|s| !s.trim().is_empty()))
                })
                .unwrap_or("The tool returned an error"),
        );
    }
    let error = &data["error"];
    if !error.is_null() && error != false {
        return Some(
            error["message"]
                .as_str()
                .or_else(|| data["message"].as_str())
                .or_else(|| error.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("mcpc reported an error"),
        );
    }
    // connect can return a successful exit status even when the server failed.
    data.as_array()?.iter().find_map(|item| {
        let meta = &item["_mcpc"];
        (meta["status"] == "failed").then(|| {
            meta["error"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Connection failed")
        })
    })
}

fn decode(stdout: String, stderr: String, failure: Option<String>) -> Reply {
    let empty = stdout.trim().is_empty();
    let mut data = parse(stdout);
    // Protocol errors are JSON on stderr. Keep the unmodified diagnostic too.
    let diagnostic = serde_json::from_str::<Value>(&stderr).ok();
    let error = message(&data)
        .or_else(|| diagnostic.as_ref().and_then(message))
        .or_else(|| {
            failure.as_ref()?;
            if !stderr.trim().is_empty() {
                Some(stderr.trim())
            } else {
                data.as_str().map(str::trim)
            }
        })
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(1024).collect())
        .or_else(|| failure.map(|status| format!("mcpc failed ({status})")));
    if empty
        && error.is_some()
        && let Some(value) = diagnostic
    {
        data = value;
    }
    Reply {
        data,
        stderr,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn output_formats() {
        assert_eq!(parse(" \n".into()), Value::Null);
        assert_eq!(
            parse("{\n \"version\": \"0.8.0\"\n}".into()),
            json!({"version":"0.8.0"})
        );
        assert_eq!(
            parse("[{\"raw\":\"line\"}]".into()),
            json!([{"raw":"line"}])
        );
        let logs = "{\"msg\":\"hello\"}\r\n\n{\"raw\":\"line\"}\n";
        assert_eq!(parse(logs.into()), json!([{"msg":"hello"},{"raw":"line"}]));
        let text = "warning\n{\"partial\":true}\n";
        assert_eq!(parse(text.into()), text);
    }

    #[test]
    fn diagnostic_keeps_error_details() {
        let stderr = r#"{"code":4,"error":"Access denied","details":{"retry":false}}"#;
        let reply = decode(String::new(), stderr.into(), Some("exit status: 4".into()));
        assert_eq!(reply.stderr, stderr);
        assert_eq!(reply.error.as_deref(), Some("Access denied"));
        assert_eq!(reply.data["code"], 4);
        assert_eq!(reply.data["details"]["retry"], false);
        let reply = decode(
            "{}".into(),
            "Unknown flag\n".into(),
            Some("exit status: 1".into()),
        );
        assert_eq!(reply.error.as_deref(), Some("Unknown flag"));
    }

    #[test]
    fn tool_and_connection_failures_survive_successful_exit() {
        let result = json!({"isError": true, "content":[{"type":"text","text":"bad input"}], "structuredContent":{"field":"id"}});
        let reply = decode(result.to_string(), "warning".into(), None);
        assert_eq!(reply.error.as_deref(), Some("bad input"));
        assert_eq!(reply.data, result);
        let result = json!([{"_mcpc":{"status":"failed","error":"offline"}}]);
        let reply = decode(result.to_string(), String::new(), None);
        assert_eq!(reply.error.as_deref(), Some("offline"));
        assert_eq!(reply.data, result);
        let reply = decode(
            r#"{"error":{"code":-1,"message":"invalid"}}"#.into(),
            String::new(),
            None,
        );
        assert_eq!(reply.error.as_deref(), Some("invalid"));
        assert_eq!(reply.data["error"]["code"], -1);
    }

    #[test]
    fn respects_capture_limit() {
        assert_eq!(capture(&b"1234"[..], 4).unwrap(), "1234");
        assert!(capture(&b"12345"[..], 4).is_err());
    }

    #[test]
    fn pre_cancelled_command() {
        let reply = run(&["--version".into()], None, &AtomicBool::new(true));
        assert_eq!(reply.error.as_deref(), Some("Cancelled"));
    }

    #[cfg(unix)]
    fn fixture(script: &'static str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script, "fake-mcpc"]);
        cmd
    }

    #[cfg(unix)]
    #[test]
    fn passes_literal_arguments_and_drains_full_pipes_before_stdin() {
        let cmd = fixture(r#"printf '%s\n' "$@"; head -c 262144 /dev/zero >&2; cat"#);
        let argument = r#"x "quoted" $(echo nope) ; | & %PATH%"#;
        let input = "a".repeat(256 * 1024);
        let reply = execute(
            cmd,
            &[argument.into()],
            Some(&input),
            &AtomicBool::new(false),
        );
        assert_eq!(reply.error, None);
        assert_eq!(reply.stderr.len(), 256 * 1024);
        assert_eq!(reply.data, format!("--json\n{argument}\n{input}"));
    }

    #[cfg(unix)]
    #[test]
    fn cancels_while_stdin_is_blocked() {
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let reply = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(80));
                cancel.store(true, Ordering::Relaxed);
            });
            execute(
                fixture("sleep 5"),
                &[],
                Some(&"a".repeat(1024 * 1024)),
                &cancel,
            )
        });
        assert_eq!(reply.error.as_deref(), Some("Cancelled"));
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
