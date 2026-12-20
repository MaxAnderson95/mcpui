//! Local suggestions for a partially typed JSON document. Free-form objects
//! can complete a typed key without a schema or a request to a server.
use rune::TextEdit;
use serde_json::Value;
use std::ops::Range;

pub struct Choice {
    pub label: String,
    pub detail: String,
    replacement: String,
    selection: Range<usize>,
}

impl Choice {
    fn new(label: &str, detail: &str, replacement: String) -> Self {
        let end = replacement.len();
        Self {
            label: label.into(),
            detail: detail.into(),
            replacement,
            selection: end..end,
        }
    }

    fn apply(&self, edit: &mut TextEdit, range: Range<usize>) {
        let start = range.start;
        edit.undo_group(|edit| {
            edit.set_selection(start, range.end);
            edit.insert(&self.replacement);
            edit.set_selection(start + self.selection.start, start + self.selection.end);
        });
    }
}

pub struct Suggestions {
    pub choices: Vec<Choice>,
    pub active: usize,
    pub caret: usize,
    range: Range<usize>,
}

impl Suggestions {
    pub fn accept(&self, edit: &mut TextEdit, index: usize) {
        if edit.range() == (self.caret, self.caret)
            && let Some(choice) = self.choices.get(index)
        {
            choice.apply(edit, self.range.clone());
        }
    }
}

fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    schema["$ref"]
        .as_str()
        .and_then(|r| r.strip_prefix('#'))
        .and_then(|path| root.pointer(path))
        .unwrap_or(schema)
}

// Walk up to the caret, tolerating an unfinished value and missing closing
// delimiters. Leave validation and decoding of escaped names to serde_json.
struct Context<'a> {
    schema: &'a Value,
    object_start: Option<usize>,
    key: bool,
    quoted: bool,
    range: Range<usize>,
}

fn context<'a>(
    text: &str,
    caret: usize,
    root: &'a Value,
    schema: &'a Value,
) -> Option<Context<'a>> {
    let bytes = text.as_bytes();
    let mut containers = Vec::new();
    let mut slot = resolve(root, schema);
    let mut key = false;
    let mut last_string = None;
    let mut i = 0;
    let mut range = caret..caret;
    let mut quoted = false;
    while i < caret {
        let start = i;
        let ch = bytes[i];
        i += 1;
        match ch {
            b'{' | b'[' => {
                containers.push((slot, start));
                key = ch == b'{';
                if !key {
                    slot = resolve(root, &slot["items"]);
                }
            }
            b'}' | b']' => {
                containers.pop()?;
                key = false;
                slot = &Value::Null;
            }
            b',' => {
                let &(parent, at) = containers.last()?;
                key = bytes[at] == b'{';
                slot = if key {
                    parent
                } else {
                    resolve(root, &parent["items"])
                };
            }
            b':' => {
                let &(parent, _) = containers.last()?;
                let name: String = serde_json::from_str(last_string.take()?).ok()?;
                let prop = parent["properties"]
                    .get(&name)
                    .unwrap_or(&parent["additionalProperties"]);
                slot = resolve(root, prop);
                key = false;
            }
            b'"' => {
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                if i >= caret {
                    quoted = true;
                    range = start..if i < bytes.len() { i + 1 } else { caret };
                    break;
                }
                i += 1;
                last_string = Some(&text[start..i]);
                if i == caret {
                    return None;
                }
            }
            b if b.is_ascii_whitespace() => (),
            _ => {
                while i < bytes.len() && !b" \t\r\n,[]{}:\"".contains(&bytes[i]) {
                    i += 1;
                }
                if i >= caret {
                    range = start..i;
                    break;
                }
            }
        }
    }
    if !quoted
        && range.is_empty()
        && !text[..caret].trim_end().ends_with(['[', '{', ',', ':'])
        && !text[..caret].trim().is_empty()
    {
        return None;
    }
    Some(Context {
        schema: slot,
        object_start: containers.last().map(|&(_, at)| at),
        key,
        quoted,
        range,
    })
}

pub fn suggest(
    edit: &TextEdit,
    root: &Value,
    field: Option<&str>,
    manual: bool,
) -> Option<Suggestions> {
    let (start, caret) = edit.range();
    let text = &edit.text;
    if start != caret || edit.is_composing() || edit.has_extra_carets() || text.len() > 64 * 1024 {
        return None;
    }
    if !manual
        && !text[..caret]
            .chars()
            .next_back()
            .is_some_and(|c| c == '"' || c.is_alphanumeric() || matches!(c, '_' | '-'))
    {
        return None;
    }
    let schema = field.map_or(root, |name| &root["properties"][name]);
    let Context {
        schema,
        object_start,
        key,
        quoted,
        range,
    } = context(text, caret, root, schema)?;
    let prefix = &text[range.start + usize::from(quoted)..caret];
    let mut choices = Vec::new();
    let matches = |name: &str| name.starts_with(prefix) && (manual || name != prefix);
    if key {
        let has_colon = text[range.end..].trim_start().starts_with(':');
        // Supply the incomplete member so the rest of the object still
        // parses and we can exclude keys on either side of the caret.
        let existing = object_start.and_then(|at| {
            let placeholder = if has_colon { r#""""# } else { r#""":null"# };
            let probe = [&text[at..range.start], placeholder, &text[range.end..]].concat();
            serde_json::Deserializer::from_str(&probe)
                .into_iter::<Value>()
                .next()?
                .ok()
        });
        if let Some(props) = schema["properties"].as_object() {
            for (name, prop) in props {
                if !name.starts_with(prefix)
                    || existing.as_ref().is_some_and(|v| v.get(name).is_some())
                {
                    continue;
                }
                let prop = resolve(root, prop);
                let kind = prop["type"].as_str().unwrap_or("value");
                let mut replacement = Value::String(name.clone()).to_string();
                if !has_colon {
                    replacement.push_str(": ");
                }
                choices.push(Choice::new(name, kind, replacement));
                if choices.len() == 32 {
                    break;
                }
            }
        }
        if choices.is_empty() && !has_colon && schema["additionalProperties"] != false {
            if manual && prefix.is_empty() {
                let mut choice = Choice::new("New property", "key: value", r#""key": "#.into());
                choice.selection = 1..4;
                choices.push(choice);
            } else if !quoted
                && !prefix.is_empty()
                && !existing.as_ref().is_some_and(|v| v.get(prefix).is_some())
            {
                let name = Value::String(prefix.into()).to_string();
                choices.push(Choice::new(&name, "property", format!("{name}: ")));
            }
        }
    } else if let Some(values) = schema["enum"].as_array() {
        for v in values {
            let label = v.to_string();
            if matches(v.as_str().unwrap_or(&label)) && (!quoted || v.is_string()) {
                choices.push(Choice::new(&label, "enum", label.clone()));
            }
            if choices.len() == 32 {
                break;
            }
        }
    } else if !quoted {
        let kind = schema["type"].as_str();
        for (literal, ty) in [
            ("{}", "object"),
            ("[]", "array"),
            ("\"\"", "string"),
            ("true", "boolean"),
            ("false", "boolean"),
            ("null", "null"),
            ("0", "number"),
        ] {
            if !matches(literal)
                || kind.is_some_and(|k| k != ty && !(k == "integer" && ty == "number"))
            {
                continue;
            }
            let mut choice = Choice::new(literal, ty, literal.into());
            if literal.len() == 2 {
                choice.selection = 1..1;
            }
            if ty == "number" {
                choice.selection = 0..1;
            }
            choices.push(choice);
        }
    }
    (!choices.is_empty()).then_some(Suggestions {
        choices,
        active: 0,
        caret,
        range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn completes_nested_keys_and_enum_values_in_place() {
        let root = json!({"properties":{"params":{"type":"object","properties":{
            "rows":{"type":"array","items":{"$ref":"#/$defs/row"}}
        }}},"$defs":{"row":{"properties":{"type":{"enum":["red","green"]}}}}});
        let mut edit = TextEdit::new(r#"{"rows":[{"ty"}]}"#);
        edit.set_caret(edit.text.find("ty").unwrap() + 2);
        suggest(&edit, &root, Some("params"), false)
            .unwrap()
            .accept(&mut edit, 0);
        assert_eq!(edit.text, r#"{"rows":[{"type": }]}"#);
        edit.insert("gr");
        suggest(&edit, &root, Some("params"), false)
            .unwrap()
            .accept(&mut edit, 0);
        assert_eq!(edit.text, r#"{"rows":[{"type": "green"}]}"#);
        edit.undo();
        assert_eq!(edit.text, r#"{"rows":[{"type": gr}]}"#);
    }

    #[test]
    fn free_form_keys_complete_without_a_backend_schema() {
        let mut edit = TextEdit::new("{\n  displayName\n}");
        edit.set_caret(edit.text.find("\n}").unwrap());
        suggest(&edit, &Value::Null, None, false)
            .unwrap()
            .accept(&mut edit, 0);
        assert_eq!(edit.text, "{\n  \"displayName\": \n}");
        let list = suggest(&edit, &Value::Null, None, true).unwrap();
        assert!(list.choices.iter().any(|v| v.label == "true"));
    }

    #[test]
    fn filters_existing_siblings_and_keeps_an_existing_colon() {
        let schema = json!({"type":"object","properties":{"id":{},"ids":{},"index":{}}});
        let mut edit = TextEdit::new(r#"{"id":5,"i":true,"index":0}"#);
        edit.set_caret(edit.text.find("\":true").unwrap());
        let list = suggest(&edit, &schema, None, false).unwrap();
        assert_eq!(list.choices.len(), 1);
        list.accept(&mut edit, 0);
        assert_eq!(edit.text, r#"{"id":5,"ids":true,"index":0}"#);
    }

    #[test]
    fn free_form_values_do_not_complete_inside_strings() {
        let mut edit = TextEdit::new(r#"{"π":"a\"b","flag":fa"#);
        suggest(&edit, &Value::Null, None, false)
            .unwrap()
            .accept(&mut edit, 0);
        assert!(edit.text.ends_with("false"));
        let string = TextEdit::new(r#"{"π":"tru"#);
        assert!(suggest(&string, &Value::Null, None, false).is_none());
    }
}
