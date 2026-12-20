use rune::TextEdit;
use serde_json::{Value, json};

pub fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    #[default]
    Tools,
    Prompts,
    Resources,
    Templates,
    Skills,
    Tasks,
    Inspect,
    History,
}

impl Group {
    pub const ALL: [Self; 8] = [
        Self::Tools,
        Self::Prompts,
        Self::Resources,
        Self::Templates,
        Self::Skills,
        Self::Tasks,
        Self::Inspect,
        Self::History,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Tools => "Tools",
            Self::Prompts => "Prompts",
            Self::Resources => "Resources",
            Self::Templates => "Templates",
            Self::Skills => "Skills",
            Self::Tasks => "Tasks",
            Self::Inspect => "Server",
            Self::History => "History",
        }
    }

    pub fn list(self) -> Option<&'static str> {
        Some(match self {
            Self::Tools => "tools-list",
            Self::Prompts => "prompts-list",
            Self::Resources => "resources-list",
            Self::Templates => "resources-templates-list",
            Self::Skills => "skills-list",
            Self::Tasks => "tasks-list",
            _ => return None,
        })
    }
}

// Each command owns the order of its positional arguments. Flag values never
// come from server-provided schema keys.
#[derive(Clone, Copy)]
pub struct Action {
    pub title: &'static str,
    pub command: &'static str,
    pub help: &'static str,
}

pub const ACTIONS: &[Action] = &[
    Action {
        title: "Server info",
        command: "",
        help: "Inspect instructions, capabilities, versions and notifications.",
    },
    Action {
        title: "Ping",
        command: "ping",
        help: "Check whether the server responds. Timing includes the local CLI.",
    },
    Action {
        title: "Discover",
        command: "server-discover",
        help: "Request the server’s discovery document.",
    },
    Action {
        title: "Search",
        command: "grep",
        help: "Search server tools, prompts, resources and instructions.",
    },
    Action {
        title: "Logs",
        command: "logs",
        help: "Inspect recent bridge activity. Logs may include sensitive data.",
    },
    Action {
        title: "Logging level",
        command: "logging-set-level",
        help: "Set the server’s minimum log level, if supported.",
    },
    Action {
        title: "Tool schema",
        command: "tools-get",
        help: "Fetch a tool definition by name or validate it against a saved schema.",
    },
    Action {
        title: "Read resource",
        command: "resources-read",
        help: "Read any resource by URI, including an unlisted resource.",
    },
    Action {
        title: "Read directory",
        command: "resources-directory-read",
        help: "List a resource directory by URI.",
    },
    Action {
        title: "Subscribe",
        command: "resources-subscribe",
        help: "Ask mcpc to write updates to a local file.",
    },
    Action {
        title: "Unsubscribe",
        command: "resources-unsubscribe",
        help: "Stop writing updates for a resource.",
    },
    Action {
        title: "Read skill",
        command: "skills-get",
        help: "Read a skill by name or URI, optionally selecting a file.",
    },
    Action {
        title: "Task status",
        command: "tasks-get",
        help: "Check the status of a task by ID.",
    },
    Action {
        title: "Task result",
        command: "tasks-result",
        help: "Fetch the result of a completed task.",
    },
    Action {
        title: "Cancel task",
        command: "tasks-cancel",
        help: "Ask the server to cancel a running task.",
    },
    Action {
        title: "Complete prompt",
        command: "completion-complete",
        help: "Enter the prompt name and a JSON object. The last argument receives suggestions.",
    },
    Action {
        title: "Complete resource",
        command: "completion-complete",
        help: "Enter the URI template and a JSON object. The last argument receives suggestions.",
    },
    Action {
        title: "Wallet info",
        command: "x402",
        help: "Check the configured mcpc wallet and balances. Manage payments in the CLI.",
    },
];

#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub detail: String,
    pub schema: Value,
    pub command: &'static str,
    pub target: String,
}

impl Item {
    pub fn action(action: Action) -> Self {
        Self {
            name: action.title.into(),
            detail: action.help.into(),
            schema: Value::Null,
            command: action.command,
            target: String::new(),
        }
    }

    pub fn from_list(group: Group, schema: Value) -> Option<Self> {
        let (command, target) = match group {
            Group::Tools => ("tools-call", &schema["name"]),
            Group::Prompts => ("prompts-get", &schema["name"]),
            Group::Resources => ("resources-read", &schema["uri"]),
            Group::Templates => ("resources-read", &schema["uriTemplate"]),
            Group::Skills => ("skills-get", &schema["uri"]),
            Group::Tasks => ("tasks-get", schema.get("taskId").unwrap_or(&schema["id"])),
            _ => return None,
        };
        let target = target.as_str()?.to_owned();
        let info = if group == Group::Skills {
            &schema["frontmatter"]
        } else {
            &schema
        };
        let name = info["name"].as_str().unwrap_or(&target).to_owned();
        let detail = info["description"]
            .as_str()
            .or_else(|| info["status"].as_str())
            .unwrap_or("")
            .to_owned();
        Some(Self {
            name,
            detail,
            schema,
            target,
            command,
        })
    }

    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || [&self.name, &self.detail, &self.target]
                .iter()
                .any(|s| s.to_lowercase().contains(query))
    }
}

#[derive(Clone)]
pub struct Field {
    pub name: String,
    pub kind: String,
    pub hint: String,
    pub required: bool,
    pub value: TextEdit,
    pub choices: Vec<Value>,
    pub present: bool,
}

pub fn display(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
}

impl Field {
    pub fn is_json(&self) -> bool {
        matches!(self.kind.as_str(), "object" | "array" | "json")
    }

    fn editor_text(kind: &str, value: &Value) -> String {
        if kind == "string" {
            display(value)
        } else {
            pretty(value)
        }
    }

    fn new(name: &str, spec: &Value, required: bool, prompt: bool) -> Self {
        let choices = spec["enum"].as_array().cloned().unwrap_or_default();
        let kind = if prompt {
            "string"
        } else {
            spec["type"].as_str().unwrap_or("json")
        };
        let default = spec.get("default");
        Self {
            name: name.to_owned(),
            kind: kind.into(),
            hint: string(&spec["description"]).into(),
            required,
            choices,
            present: default.is_some(),
            value: TextEdit::new(
                default
                    .map(|v| Self::editor_text(kind, v))
                    .unwrap_or_default(),
            ),
        }
    }

    pub fn parse(&self) -> Result<Option<Value>, String> {
        let text = &self.value.text;
        if (text.is_empty() && !self.present) || (self.is_json() && text.trim().is_empty()) {
            return if self.required {
                Err(format!("Enter a value for {}.", self.name))
            } else {
                Ok(None)
            };
        }
        let v = if self.kind == "string" {
            Value::String(text.clone())
        } else {
            serde_json::from_str(text).map_err(|e| format!("{}: {e}", self.name))?
        };
        let valid = match self.kind.as_str() {
            "integer" => v.is_i64() || v.is_u64(),
            "number" => v.is_number(),
            "boolean" => v.is_boolean(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            "null" => v.is_null(),
            _ => true,
        };
        if !valid {
            return Err(format!("{} expects {}.", self.name, self.kind));
        }
        if !self.choices.is_empty() && !self.choices.contains(&v) {
            return Err(format!("Choose a listed value for {}.", self.name));
        }
        Ok(Some(v))
    }
}

#[derive(Default, Clone)]
pub struct Draft {
    pub command: &'static str,
    pub target: TextEdit,
    pub extra: TextEdit,
    pub fields: Vec<Field>,
    pub body: TextEdit,
    pub raw: bool,
    pub schema_path: TextEdit,
    pub schema_mode: usize,
    pub task: usize,
    pub resource_completion: bool,
    pub global: bool,
    pub regex: bool,
    pub case_sensitive: bool,
    pub scope: usize,
    pub timeout: TextEdit,
    pub verbose: bool,
}

pub const SCOPES: [&str; 5] = ["All", "Tools", "Prompts", "Resources", "Instructions"];
pub const MODES: [&str; 3] = ["compatible", "strict", "ignore"];
pub const LEVELS: [&str; 8] = [
    "debug",
    "info",
    "notice",
    "warning",
    "error",
    "critical",
    "alert",
    "emergency",
];

impl Draft {
    pub fn new(item: &Item) -> Self {
        let mut draft = Self {
            command: item.command,
            target: TextEdit::new(&item.target),
            resource_completion: item.name == "Complete resource",
            ..Self::default()
        };
        let input = &item.schema["inputSchema"];
        if let Some(props) = input["properties"].as_object() {
            for (key, spec) in props {
                let required = input["required"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == key));
                draft.fields.push(Field::new(key, spec, required, false));
            }
        }
        if let Some(args) = item.schema["arguments"].as_array() {
            for spec in args {
                draft.fields.push(Field::new(
                    string(&spec["name"]),
                    spec,
                    spec["required"] == true,
                    true,
                ));
            }
        }
        if draft.command == "logging-set-level" {
            draft.target = TextEdit::new("info");
        }
        if draft.command == "logs" {
            draft.target = TextEdit::new("100");
        }
        if item.schema["execution"]["taskSupport"] == "required" {
            draft.task = 1;
        }
        draft.raw = draft.fields.is_empty();
        draft.body = TextEdit::new("{}");
        draft
    }

    pub fn has_body(&self) -> bool {
        matches!(
            self.command,
            "tools-call" | "prompts-get" | "completion-complete"
        )
    }

    pub fn arguments(&self) -> Result<Value, String> {
        if self.raw {
            let v: Value = serde_json::from_str(&self.body.text).map_err(|e| e.to_string())?;
            if !v.is_object() {
                return Err("Arguments must be a JSON object.".into());
            }
            return Ok(v);
        }
        let mut object = json!({});
        for field in &self.fields {
            if let Some(v) = field.parse()? {
                object[&field.name] = v;
            }
        }
        Ok(object)
    }

    pub fn switch(&mut self, raw: bool) -> Result<(), String> {
        if raw == self.raw {
            return Ok(());
        }
        if raw {
            let mut value = json!({});
            for f in &self.fields {
                if f.present || !f.value.text.is_empty() {
                    value[&f.name] = f.parse()?.unwrap_or(Value::Null);
                }
            }
            self.body = TextEdit::new(pretty(&value));
        } else {
            let value = self.arguments()?;
            for (key, v) in value.as_object().unwrap() {
                if !self
                    .fields
                    .iter()
                    .any(|f| &f.name == key && (f.kind != "string" || v.is_string()))
                {
                    return Err(format!("Keep JSON mode to preserve “{key}”."));
                }
            }
            for f in &mut self.fields {
                f.present = value.get(&f.name).is_some();
                f.value = TextEdit::new(
                    value
                        .get(&f.name)
                        .map(|v| Field::editor_text(&f.kind, v))
                        .unwrap_or_default(),
                );
            }
        }
        self.raw = raw;
        Ok(())
    }

    pub fn build(&self, session: &str) -> Result<Call, String> {
        let mut args = vec![];
        if self.verbose {
            args.push("--verbose".into());
        }
        if !self.timeout.text.trim().is_empty() {
            let n = positive(&self.timeout.text, "Timeout")?;
            args.extend(["--timeout".into(), n]);
        }
        if !(self.command == "grep" && self.global || self.command == "x402") {
            if !session.starts_with('@') {
                return Err("Select a session.".into());
            }
            args.push(session.to_owned());
        }
        if !self.command.is_empty() {
            args.push(self.command.to_owned());
        }
        let target = self.target.text.trim();
        let extra = self.extra.text.trim();
        let mut warning = None;
        match self.command {
            "" | "ping" | "server-discover" | "x402" => (),
            "logs" => {
                args.extend(["-n".into(), positive(target, "Lines")?]);
                flag(&mut args, "--since", extra);
            }
            "grep" => {
                if self.regex {
                    args.push("--regex".into());
                }
                if self.case_sensitive {
                    args.push("--case-sensitive".into());
                }
                if self.scope > 0 {
                    args.push(format!("--{}", SCOPES[self.scope].to_lowercase()));
                }
                if !extra.is_empty() {
                    args.extend(["--max-results".into(), positive(extra, "Result limit")?]);
                }
                args.push(positional(target)?);
            }
            command => {
                if command == "completion-complete" {
                    args.push(
                        if self.resource_completion {
                            "resource"
                        } else {
                            "prompt"
                        }
                        .into(),
                    );
                }
                args.push(positional(target)?);
                match command {
                    "tools-call" | "tools-get" => {
                        if command == "tools-call" && self.task > 0 {
                            args.push(if self.task == 1 { "--task" } else { "--detach" }.into());
                        }
                        if !self.schema_path.text.trim().is_empty() {
                            flag(&mut args, "--schema", &self.schema_path.text);
                            flag(&mut args, "--schema-mode", MODES[self.schema_mode]);
                        }
                    }
                    "resources-subscribe" | "resources-read"
                        if command == "resources-subscribe" || !extra.is_empty() =>
                    {
                        if command == "resources-read" {
                            args.push("--output".into());
                        }
                        args.push(positional(extra)?);
                        warning = Some(format!("mcpc may overwrite {extra}."));
                    }
                    "skills-get" if !extra.is_empty() => args.push(positional(extra)?),
                    "tasks-cancel" => warning = Some(format!("Cancel task {target} on {session}?")),
                    _ => (),
                }
            }
        }
        let input = if self.has_body() {
            Some(self.arguments()?.to_string())
        } else {
            None
        };
        Ok(Call {
            args,
            input,
            warning,
        })
    }
}

fn positive(s: &str, label: &str) -> Result<String, String> {
    s.trim()
        .parse::<std::num::NonZeroU32>()
        .map(|n| n.to_string())
        .map_err(|_| format!("{label} must be a positive integer."))
}

pub fn positional(s: &str) -> Result<String, String> {
    if s.is_empty() || s.starts_with('-') || s.contains('\0') {
        return Err("Enter a value that doesn’t start with a dash.".into());
    }
    Ok(s.to_owned())
}

pub fn flag(args: &mut Vec<String>, name: &str, value: &str) {
    if !value.trim().is_empty() {
        args.push(format!("{name}={}", value.trim()));
    }
}

#[derive(Default, Clone)]
pub struct Call {
    pub args: Vec<String>,
    pub input: Option<String>,
    pub warning: Option<String>,
}

impl Call {
    pub fn command_line(&self) -> String {
        let quote = |value: &str| {
            if cfg!(windows) {
                format!("'{}'", value.replace('\'', "''"))
            } else if !value.is_empty()
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@".contains(&b))
            {
                value.into()
            } else {
                format!("'{}'", value.replace('\'', "'\\''"))
            }
        };
        let mut words = vec!["mcpc".to_string(), "--json".into()];
        words.extend(self.args.iter().map(|v| quote(v)));
        if let Some(input) = &self.input {
            words.push(quote(input));
        }
        words.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Draft {
        Draft::new(&Item::from_list(Group::Tools,json!({"name":"echo","inputSchema":{"required":["id"],"properties":{"id":{"type":"string"},"n":{"type":"integer"},"a":{"type":"array"}}}})).unwrap())
    }
    #[test]
    fn forms_round_trip_without_coercing_strings_or_losing_extra_keys() {
        let mut d = sample();
        assert!(d.build("@lab").is_err());
        d.fields[0].value = TextEdit::new("001");
        d.fields[1].value = TextEdit::new("2.5");
        assert!(d.switch(true).is_err());
        d.fields[1].value = TextEdit::new("2");
        d.fields[2].value = TextEdit::new("[false,null]");
        d.switch(true).unwrap();
        assert_eq!(
            d.arguments().unwrap(),
            json!({"id":"001","n":2,"a":[false,null]})
        );
        d.body = TextEdit::new(r#"{"id":"","extra":5}"#);
        assert!(d.switch(false).is_err());
        d.body = TextEdit::new(r#"{"id":""}"#);
        d.switch(false).unwrap();
        assert_eq!(d.arguments().unwrap(), json!({"id":""}));
    }
    #[test]
    fn arguments_travel_on_stdin_and_names_cannot_inject_options() {
        let mut d = sample();
        d.fields[0].value = TextEdit::new("a'b");
        d.task = 2;
        let call = d.build("@local").unwrap();
        assert_eq!(call.args, ["@local", "tools-call", "echo", "--detach"]);
        assert!(
            call.command_line()
                .contains(if cfg!(windows) { "a''b" } else { "a'\\''b" })
        );
        assert_eq!(call.input.unwrap(), r#"{"id":"a'b"}"#);
        d.target = TextEdit::new("--help");
        assert!(d.build("@local").is_err());
    }
    #[test]
    fn nested_values_stay_typed_and_optional_blank_fields_stay_absent() {
        let mut d = Draft::new(
            &Item::from_list(
                Group::Tools,
                json!({
                    "name":"dispatch","inputSchema":{"properties":{
                        "method":{"type":"string"},
                        "payload":{"type":"object"},
                        "options":{"type":"array","default":[{"enabled":true}]}
                    }}
                }),
            )
            .unwrap(),
        );
        d.fields[0].value = TextEdit::new("search");
        d.fields[1].value = TextEdit::new("{\n  \"filter\": {\"tags\": [1, true, null]}\n}");
        assert!(d.fields[2].value.text.contains('\n'));
        d.switch(true).unwrap();
        d.switch(false).unwrap();
        assert!(d.fields[1].value.text.contains("\n  \"filter\""));
        d.fields[2].value = TextEdit::new("  \n");
        let input = d.build("@demo").unwrap().input.unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&input).unwrap(),
            json!({"method":"search","payload":{"filter":{"tags":[1,true,null]}}})
        );
        d.fields[1].value = TextEdit::new("[]");
        assert!(d.arguments().is_err());
        d.fields[1].value = TextEdit::new("{\n  bad\n}");
        assert!(d.arguments().unwrap_err().contains("line 2"));
    }

    #[test]
    fn completion_preserves_context_order() {
        let mut d = Draft::new(&Item::action(ACTIONS[15]));
        d.target = TextEdit::new("greet");
        d.body = TextEdit::new(r#"{"region":"us","name":"A"}"#);
        let call = d.build("@local").unwrap();
        assert_eq!(
            call.args,
            ["@local", "completion-complete", "prompt", "greet"]
        );
        assert_eq!(call.input.as_deref(), Some(d.body.text.as_str()));
    }

    #[test]
    fn saving_resources_and_cancelling_tasks_require_confirmation() {
        for command in ["resources-read", "resources-subscribe", "tasks-cancel"] {
            let d = Draft {
                command,
                target: TextEdit::new("resource://notes"),
                extra: TextEdit::new("notes.txt"),
                ..Default::default()
            };
            assert!(d.build("@local").unwrap().warning.is_some());
        }
    }
}
