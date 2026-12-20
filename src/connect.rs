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
            if self.mode == 0 {
                for header in self.headers.text.lines().filter(|s| !s.trim().is_empty()) {
                    if !header.contains(':') {
                        return Err("Use Name: value for each header.".into());
                    }
                    flag(&mut args, "--header", header);
                }
            }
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

// Embed the lab in the config so a packaged build never executes a script
// from an arbitrary working directory. mcpc owns the resulting stdio session.
pub struct Lab(PathBuf);
impl Lab {
    pub fn create() -> std::io::Result<(Self, Call)> {
        let path = std::env::temp_dir().join(format!(
            "mcpui-lab-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut file = fs::File::create_new(&path)?;
        let lab = Lab(path);
        let script = include_str!("../examples/lab.mjs");
        let config = json!({"mcpServers":{"lab":{"command":"node","args":["--input-type=module","--eval",script]}}});
        file.write_all(config.to_string().as_bytes())?;
        let server = format!("{}:lab", lab.0.display());
        Ok((
            lab,
            Call {
                args: vec!["connect".into(), server, "@mcpui-lab".into()],
                ..Default::default()
            },
        ))
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
