use crate::request::{Call, flag, positional};
use rune::TextEdit;
use serde_json::json;
use std::{fs, io::Write, path::PathBuf};

#[derive(Default)]
pub struct Connection {
    pub mode: usize,
    pub server: TextEdit,
    pub name: TextEdit,
    pub profile: TextEdit,
    pub advanced: bool,
    pub anonymous: bool,
    pub stdio: bool,
    pub insecure: bool,
    pub version: TextEdit,
    pub timeout: TextEdit,
    pub proxy: TextEdit,
    pub headers: TextEdit,
    pub scope: TextEdit,
    pub client: TextEdit,
    pub grant: usize,
    pub options: TextEdit,
}

pub const GRANTS: [&str; 3] = ["authorization-code", "client-credentials", "id-jag"];
pub const LOGIN_OPTIONS: &[&str] = &[
    "client-name",
    "client-metadata-url",
    "no-client-metadata-url",
    "client-key",
    "client-key-alg",
    "token-endpoint",
    "idp",
    "idp-client-id",
    "idp-scope",
    "callback-port",
    "callback-host",
];

impl Connection {
    pub fn build(&self, login: bool) -> Result<Call, String> {
        let mut args = vec![String::from(if login { "login" } else { "connect" })];
        let server = self.server.text.trim();
        let discover = !login && self.mode == 2;
        if !discover {
            if server.is_empty() {
                return Err("Enter a server address or config file.".into());
            }
            let remote = login || self.mode == 0;
            if remote && !server.starts_with("http://") && !server.starts_with("https://") {
                if server.starts_with(['/', '~', '.'])
                    || server.contains(['\\', '/'])
                    || [".json", ".yaml", ".yml"]
                        .iter()
                        .any(|ext| server.to_ascii_lowercase().contains(ext))
                {
                    return Err(
                        "Use a full HTTP URL or choose Config file to use a local config.".into(),
                    );
                }
                args.push(format!("https://{}", positional(server)?));
            } else {
                args.push(positional(server)?);
            }
        }
        let mut warning = None;
        if login {
            flag(&mut args, "--scope", &self.scope.text);
            flag(&mut args, "--client-id", &self.client.text);
            flag(&mut args, "--grant", GRANTS[self.grant]);
            for line in self
                .options
                .text
                .lines()
                .filter(|line| !line.trim().is_empty())
            {
                let (key, value) = line.trim().split_once('=').unwrap_or((line.trim(), ""));
                if !LOGIN_OPTIONS.contains(&key) {
                    return Err(format!("Unknown sign-in option: {key}"));
                }
                if key == "no-client-metadata-url" {
                    args.push("--no-client-metadata-url".into());
                } else if value.is_empty() || value.contains("PRIVATE KEY") {
                    return Err(format!("Provide a value or file path for {key}."));
                } else {
                    flag(&mut args, &format!("--{key}"), value);
                }
            }
        } else {
            if !discover && !self.name.text.trim().is_empty() {
                args.push(format!(
                    "@{}",
                    self.name.text.trim().trim_start_matches('@')
                ));
            }
            if self.mode != 0 && self.stdio {
                args.push("--stdio".into());
            }
            if self.anonymous {
                args.push("--no-profile".into());
            }
            if self.mode != 0 {
                warning=Some("Config files can read environment variables and launch local programs. Continue only if you trust the selected configs.".to_owned());
            }
            if self.insecure {
                args.push("--insecure".into());
                warning
                    .get_or_insert_default()
                    .push_str(" TLS certificate checks will be disabled.");
            }
            if !self.proxy.text.trim().is_empty() {
                flag(&mut args, "--proxy", &self.proxy.text);
                warning.get_or_insert_default().push_str(
                    " The proxy exposes this session to clients that can reach its address.",
                );
            }
            flag(&mut args, "--protocol-version", &self.version.text);
        }
        if login || !self.anonymous && !discover {
            flag(&mut args, "--profile", &self.profile.text);
        }
        flag(&mut args, "--timeout", &self.timeout.text);
        Ok(Call {
            args,
            warning,
            input: None,
        })
    }
}

// mcpc accepts a named config entry as an alternative to putting header
// values on the command line. Keep it only until mcpc has secured the session.
pub struct TempConfig(PathBuf);
impl TempConfig {
    pub fn prepare(args: &mut Vec<String>, headers: &str) -> std::io::Result<Option<Self>> {
        let (entry, server) = if args.is_empty() {
            args.extend(["connect".into(), String::new(), "@mcpui-lab".into()]);
            // A packaged build must never execute a script from the working directory.
            let script = include_str!("../examples/lab.mjs");
            (
                "lab",
                json!({"command":"node","args":["--input-type=module","--eval",script]}),
            )
        } else if !headers.trim().is_empty() {
            if args[1].contains("${") || headers.contains("${") {
                return Err(std::io::Error::other(
                    "Use a trusted config file for environment references.",
                ));
            }
            let mut fields = serde_json::Map::new();
            for header in headers.lines().filter(|s| !s.trim().is_empty()) {
                let (name, value) = header
                    .split_once(':')
                    .ok_or_else(|| std::io::Error::other("Use Name: value for each header."))?;
                let name = name.trim();
                if name.is_empty()
                    || name.contains(char::is_whitespace)
                    || fields.keys().any(|k| k.eq_ignore_ascii_case(name))
                {
                    return Err(std::io::Error::other(
                        "Enter a unique name without spaces for each header.",
                    ));
                }
                let name = if name.eq_ignore_ascii_case("authorization") {
                    "Authorization"
                } else {
                    name
                };
                fields.insert(name.to_owned(), json!(value.trim()));
            }
            ("http", json!({"url":args[1],"headers":fields}))
        } else {
            return Ok(None);
        };
        let path = std::env::temp_dir().join(format!(
            "mcpui-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.write(true).create_new(true).open(&path)?;
        let guard = Self(path);
        let config = json!({"mcpServers":{(entry):server}});
        file.write_all(config.to_string().as_bytes())?;
        args[1] = format!("{}:{entry}", guard.0.display());
        Ok(Some(guard))
    }
}
impl Drop for TempConfig {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headers_stay_out_of_process_arguments() {
        let c = Connection {
            server: TextEdit::new("example.com"),
            headers: TextEdit::new("X-Test: abc:123"),
            ..Default::default()
        };
        let mut call = c.build(false).unwrap();
        let config = TempConfig::prepare(&mut call.args, &c.headers.text)
            .unwrap()
            .unwrap();
        assert!(!call.command_line().contains("abc:123"));
        let path = config.0.clone();
        let data: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(data["mcpServers"]["http"]["headers"]["X-Test"], "abc:123");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }
        drop(config);
        assert!(!path.exists());
    }
    #[test]
    fn only_explicit_discovery_runs_without_a_target() {
        let mut c = Connection::default();
        assert!(c.build(false).is_err());
        c.server = TextEdit::new("./mcp.json:local");
        assert!(c.build(false).is_err());
        c.mode = 2;
        let call = c.build(false).unwrap();
        assert_eq!(call.args, ["connect"]);
        assert!(call.warning.is_some());
    }
}
