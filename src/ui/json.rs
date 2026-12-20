use super::*;
use crate::completion::{Suggestions, suggest};
use rune::{Key, KeyEvent};
use rune_kit::{CodeEditor, PopupItem, PopupList};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Body,
    Field(usize),
}

#[derive(Default)]
pub struct JsonEditor {
    pub(super) expanded: Option<Target>,
    menu: Option<(Target, Suggestions)>,
    issue: Option<(Target, String)>,
}

impl JsonEditor {
    pub fn collapse(&mut self, tx: &mut Tx) -> bool {
        if self.menu.is_some() {
            return false;
        }
        if let Some(target) = self.expanded.take() {
            tx.focus_in(target.key(), "input", false);
            tx.instant();
            return true;
        }
        false
    }
}

impl Target {
    fn key(self) -> String {
        match self {
            Self::Body => "json-body".into(),
            Self::Field(i) => format!("json-field-{i}"),
        }
    }
    fn label(self, draft: &Draft) -> &str {
        match self {
            Self::Body => "JSON arguments",
            Self::Field(i) => &draft.fields[i].name,
        }
    }
    fn value(self, draft: &Draft) -> &TextEdit {
        match self {
            Self::Body => &draft.body,
            Self::Field(i) => &draft.fields[i].value,
        }
    }
    fn edit(self, s: &mut State) -> Option<&mut TextEdit> {
        match self {
            Self::Body => Some(&mut s.draft.body),
            Self::Field(i) => Some(&mut s.draft.fields.get_mut(i)?.value),
        }
    }
    fn parse(self, draft: &Draft) -> Result<Option<Value>, String> {
        match self {
            Self::Body => draft.arguments().map(Some),
            Self::Field(i) => draft.fields[i].parse(),
        }
    }
    fn changed(self, s: &mut State) {
        s.error = None;
        if let Self::Field(i) = self {
            let f = &mut s.draft.fields[i];
            f.present = !f.value.text.trim().is_empty();
        }
        let source = &self.value(&s.draft).text;
        s.editor.issue = if source.len() <= 64 * 1024 && !source.trim().is_empty() {
            self.parse(&s.draft).err().map(|e| (self, e))
        } else {
            None
        };
    }
    fn complete(self, s: &mut State, manual: bool) {
        if manual
            && let Some(edit) = self.edit(s)
            && matches!(edit.text.as_str(), "{}" | "[]")
            && edit.range() == (2, 2)
        {
            edit.set_caret(1);
        }
        let field = match self {
            Self::Body => None,
            Self::Field(_) => Some(self.label(&s.draft)),
        };
        let schema = s.item().map_or(&Value::Null, |i| &i.schema["inputSchema"]);
        s.editor.menu =
            suggest(self.value(&s.draft), schema, field, manual).map(|items| (self, items));
    }
    fn format(self, s: &mut State, tx: &mut Tx) {
        s.editor.menu = None;
        match self.parse(&s.draft) {
            Ok(Some(value)) => {
                let formatted = pretty(&value);
                if let Some(edit) = self.edit(s)
                    && edit.text != formatted
                {
                    edit.replace_text_recorded(formatted);
                }
                self.changed(s);
            }
            Ok(None) => (),
            Err(error) => s.editor.issue = Some((self, error)),
        }
        tx.focus_in(self.key(), "input", false);
    }
    fn keypress(self, s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.mods.ctrl && (ev.is_command(' ') || matches!(&ev.key,Key::Text(t) if t==" ")) {
            self.complete(s, true);
            tx.instant();
            return true;
        }
        let Some((target, menu)) = &mut s.editor.menu else {
            return false;
        };
        if *target != self || ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.shift {
            return false;
        }
        let count = menu.choices.len();
        let i = menu.active;
        match ev.key {
            Key::Down => menu.active = (i + 1) % count,
            Key::Up => menu.active = (i + count - 1) % count,
            Key::Escape => s.editor.menu = None,
            Key::Tab | Key::Enter => accept(s, i, tx),
            _ => return false,
        }
        tx.instant();
        true
    }
}

fn accept(s: &mut State, index: usize, tx: &mut Tx) {
    if let Some((target, menu)) = s.editor.menu.take()
        && let Some(edit) = target.edit(s)
    {
        menu.accept(edit, index);
        target.changed(s);
        tx.focus_in(target.key(), "input", false);
        tx.instant();
    }
}

pub(super) fn completions(s: &State, p: Paint, cx: &Cx<State>, layers: &mut Vec<El>) {
    let Some((target, menu)) = &s.editor.menu else {
        return;
    };
    let Some(caret) = cx.caret(&target.key()) else {
        return;
    };
    let items = menu.choices.iter().enumerate().map(|(i, c)| {
        PopupItem::new(i.to_string(), &c.label)
            .trailing(text(&c.detail).font(p.meta()).color(p.faint()))
    });
    PopupList::new("json-suggestions", "")
        .open(true)
        .label("JSON suggestions")
        .width(252.)
        .max_height(184.)
        .anchored_rect(caret, rune::Side::Bottom, rune::Align::Start, 4.)
        .non_blocking_dismiss(true)
        .items(items)
        .active(Some(menu.active))
        .on_active(|s: &mut State, i| {
            if let Some((_, m)) = &mut s.editor.menu {
                m.active = i;
            }
        })
        .on_choose(|s, id, tx| {
            if let Ok(index) = id.parse() {
                accept(s, index, tx);
            }
        })
        .on_close(|s| s.editor.menu = None)
        .build(p.k, layers);
}

pub(super) fn editor(s: &State, p: Paint, target: Target, height: f32) -> El {
    let edit = target.value(&s.draft);
    let issue = s
        .editor
        .issue
        .as_ref()
        .filter(|(t, _)| *t == target)
        .map(|(_, e)| e);
    let placeholder = match target {
        Target::Field(i) if s.draft.fields[i].kind == "array" => "[]",
        Target::Field(i) if s.draft.fields[i].kind == "json" => "JSON value",
        _ => "{}",
    };
    let input = CodeEditor::new(edit)
        .key(target.key())
        .label(target.label(&s.draft))
        .language("json")
        .height(height)
        .wrap_anywhere(true)
        .tab_width(2)
        .placeholder(placeholder)
        .scroll_bar(true)
        .auto_close_pairs(true)
        .invalid(issue.is_some() && !edit.focused)
        .reveal_caret_on_focus(true)
        .on_edit_opt(move |s: &mut State| target.edit(s))
        .on_change(move |s: &mut State, _| {
            target.changed(s);
            target.complete(s, false);
        })
        .on_input_selection(move |s: &mut State, _| {
            if let Some((t, items)) = &s.editor.menu
                && *t == target
                && target.value(&s.draft).range() != (items.caret, items.caret)
            {
                s.editor.menu = None;
            }
        })
        .on_blur(move |s: &mut State, _| {
            if s.editor.menu.as_ref().is_some_and(|(t, _)| *t == target) {
                s.editor.menu = None;
            }
        })
        .on_key(move |s: &mut State, ev, tx| target.keypress(s, ev, tx))
        .build(p.k);
    let mut footer = row().key("json-status").h(24.).center_y().gap(4.);
    if let Some(error) = issue {
        footer = footer.child(
            text(error.clone())
                .font(p.description())
                .color(if edit.focused { p.muted() } else { p.danger() })
                .grow(1.)
                .truncate()
                .help(error.clone()),
        );
    } else {
        footer = footer.child(
            text("Ctrl+Space for suggestions")
                .font(p.meta())
                .color(p.faint())
                .grow(1.)
                .truncate(),
        );
    }
    if target == Target::Body && s.editor.expanded.is_none() {
        footer = footer.child(controls(p, target));
    }
    col().gap(2.).child(input).child(footer)
}

pub(super) fn controls(p: Paint, target: Target) -> El {
    row()
        .key("json-controls")
        .h(26.)
        .center_y()
        .child(tool(
            p,
            "suggest-json",
            &ic::CODE,
            "Suggest JSON (Ctrl+Space)",
            move |s, tx| {
                tx.focus_in(target.key(), "input", false);
                target.complete(s, true);
                if s.editor.menu.is_none() {
                    s.toasts
                        .push(Toast::new("No suggestions at this position"), tx);
                }
                tx.instant();
            },
        ))
        .child(format_button(p, target))
        .child(tool(
            p,
            "expand-json",
            &ic::OUTLINE_MAXIMIZE,
            "Expand JSON editor",
            move |s, tx| {
                s.editor.menu = None;
                s.editor.expanded = Some(target);
                tx.focus_in(target.key(), "input", false);
                tx.instant();
            },
        ))
}

fn format_button(p: Paint, target: Target) -> El {
    Button::new("Format JSON")
        .key("format")
        .tone(ButtonTone::GhostMuted)
        .size(ButtonSize::Small)
        .on_press_tx(move |s: &mut State, tx| target.format(s, tx))
        .build(p)
}

pub(super) fn expanded(s: &State, p: Paint, target: Target, h: f32) -> El {
    let height = h - 116. - if s.error.is_some() { 64. } else { 0. };
    col()
        .key("expanded-json")
        .grow(1.)
        .px(18.)
        .child(
            row()
                .h(54.)
                .gap(10.)
                .center_y()
                .child(icon(&ic::CODE, 16.).color(p.muted()))
                .child(title(p, target.label(&s.draft)).grow(1.))
                .child(format_button(p, target))
                .child(surface::mini_caps(p, "escape", &["esc"], 18.))
                .child(
                    Button::new("Done")
                        .key("restore-json")
                        .on_press_tx(|s: &mut State, tx| {
                            s.editor.menu = None;
                            s.editor.collapse(tx);
                        })
                        .build(p),
                ),
        )
        .child(editor(s, p, target, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Mods};
    use serde_json::json;

    #[test]
    fn edit_an_object_in_the_form_and_expand_without_losing_the_value() {
        let mut rt = crate::app()
            .init(|| {
                let mut s = State::default();
                s.offline = true;
                s.session = "@local".into();
                let item = Item::from_list(
                    Group::Tools,
                    json!({
                        "name":"dispatch","inputSchema":{"properties":{"params":{
                            "type":"object","properties":{"enabled":{"type":"boolean"}}
                        }}}
                    }),
                )
                .unwrap();
                s.catalog.insert(Group::Tools, vec![item]);
                s.go(Group::Tools);
                s
            })
            .headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.frame(0.);
        let click = |rt: &mut rune::Runtime<State>, key: &str| {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1. / 60.);
        };
        click(&mut rt, "json-field-0");
        for key in [
            Key::Text("{".into()),
            Key::Enter,
            Key::Text("\"".into()),
            Key::Text("e".into()),
            Key::Tab,
        ] {
            rt.key(KeyEvent::from(key));
            rt.frame(1. / 60.);
        }
        assert_eq!(rt.state.draft.fields[0].value.text, "{\n  \"enabled\": \n}");
        rt.key(KeyEvent {
            key: Key::Text(" ".into()),
            mods: Mods::CTRL,
        });
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        assert!(rt.find("json-suggestions-option-0").is_some());
        rt.key(KeyEvent::from(Key::Enter));
        rt.frame(1. / 60.);
        assert_eq!(
            rt.state.draft.arguments().unwrap(),
            json!({"params":{"enabled":true}})
        );
        click(&mut rt, "expand-json");
        assert!(rt.find("expanded-json").is_some());
        click(&mut rt, "restore-json");
        assert!(rt.state.draft.fields[0].value.focused);
        assert_eq!(
            rt.state.draft.arguments().unwrap(),
            json!({"params":{"enabled":true}})
        );
    }
}
