use super::*;
use rune::{Cursor, Phase};
use rune_kit::CodeEditor;
use std::borrow::Cow;

pub fn view(s: &State, p: Paint, width: f32, height: f32, layers: &mut Vec<El>) -> El {
    let rail = (width * 0.26)
        .clamp(186., 300.)
        .min((width - 396.).max(120.));
    let mut body = row().key("workspace").grow(1.).min_h(0.);
    if !s.expanded {
        body = body
            .child(catalog(s, p, rail))
            .child(el().w(p.hair).fill(p.text().alpha(0.1)));
    }
    let Some(item) = s.item() else {
        let label = if s.busy() {
            s.busy_label().to_string()
        } else if s.group == Group::History {
            "No requests yet".into()
        } else {
            format!("No {}", s.group.title().to_lowercase())
        };
        let detail = if s.busy() {
            "Waiting for mcpc."
        } else if s.group == Group::History {
            "Requests stay in memory until you quit."
        } else {
            "Refresh the list or inspect the server’s capabilities."
        };
        let empty = EmptyState::new("empty", glyph(s.group), label).description(detail);
        let empty = if !s.busy() {
            empty.action(button(p, "Server info", |s| {
                s.inspect(0);
                s.submit();
            }))
        } else {
            empty
        };
        return body.child(col().grow(1.).center().child(empty.build(p)));
    };
    let space = height - if s.error.is_some() { 64. } else { 0. };
    let mut detail = col().key("detail").grow(1.).min_w(0.);
    let request_h = if s.expanded {
        0.
    } else {
        let h = if s.split == 0. {
            (space * 0.5).max(330.)
        } else {
            s.split
        };
        h.clamp(190., (space - 158.).max(190.))
    };
    if !s.expanded {
        detail = detail
            .child(request(s, item, p, request_h, width - rail, layers))
            .child(
                el().key("split")
                    .h(7.)
                    .cursor(Cursor::ResizeRow)
                    .center()
                    .hover_fill(p.accent().alpha(0.12))
                    .child(rule(p))
                    .on_drag(move |s: &mut State, d, tx| {
                        tx.instant();
                        match d.phase {
                            Phase::Down => s.drag_start = request_h,
                            Phase::Move => {
                                s.split =
                                    (s.drag_start + d.dy).clamp(190., (space - 158.).max(190.))
                            }
                            Phase::Up => {
                                if d.cancelled() {
                                    s.split = s.drag_start;
                                }
                            }
                        }
                    }),
            );
    }
    body.child(detail.child(response(
        s,
        p,
        space - request_h - if s.expanded { 0. } else { 7. },
    )))
}

fn catalog(s: &State, p: Paint, width: f32) -> El {
    let mut filter = TextInput::new(&s.filter)
        .label("Filter list")
        .placeholder(format!("Filter {}…", s.group.title().to_lowercase()))
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .width(None)
        .large();
    if !s.filter.text.is_empty() {
        filter = filter.clear_button();
    }
    let filter = filter
        .on_edit(|s: &mut State| &mut s.filter)
        .on_change(|s: &mut State, _| s.reindex())
        .on_submit(|s: &mut State, _| {
            if let Some(&i) = s.filtered.first() {
                s.select(i);
            }
        })
        .build(p.k)
        .key("filter");
    let mut rail = col()
        .key("catalog")
        .w(width)
        .py(12.)
        .px(9.)
        .gap(10.)
        .child(filter);
    if s.filtered.is_empty() && !s.filter.text.is_empty() {
        rail = rail.child(caption(p, "No matches").px(8.));
    }
    let list = col()
        .key("rows")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            s.filtered.len(),
            50.,
            |s: &State, i| Cow::Owned(format!("{:?}-{}", s.group, s.filtered[i])),
            move |s: &State, i| catalog_item(s, p, s.filtered[i]),
        );
    rail = rail.child(scroll(p, "items", list));
    let n = s.filtered.len();
    let mut footer = row()
        .center_y()
        .px(6.)
        .h(24.)
        .gap(6.)
        .child(
            text(format!("{n} {}", if n == 1 { "item" } else { "items" }))
                .font(p.meta())
                .color(p.faint()),
        )
        .child(spacer());
    if s.group == Group::History {
        footer = footer.child(small(p, "Clear", |s| {
            if !s.busy() {
                s.history.retain(|r| r.session != s.session);
                s.go(Group::History);
            }
        }));
    } else {
        footer = footer.child(tool(
            p,
            "search-servers",
            &ic::MAGNIFYING_GLASS,
            "Search all servers",
            |s, _| {
                if !s.busy() {
                    s.inspect(3);
                    s.draft.global = true;
                }
            },
        ));
    }
    rail.child(footer)
}

fn catalog_item(s: &State, p: Paint, i: usize) -> El {
    let Some(item) = s.at(i) else {
        return el();
    };
    let selected = Some(i) == s.selected;
    let mut line = col()
        .h(48.)
        .w_full()
        .radius(7.)
        .continuous_corners()
        .justify_center()
        .px(10.)
        .gap(2.)
        .role("button")
        .label(item.name.clone())
        .focusable(true)
        .keyboard_focus_only()
        .focus_ring(1., 0., p.k.c.border_focus)
        .a11y_selected(selected)
        .on_press(move |s: &mut State| s.select(i));
    if selected {
        line = line
            .fill(p.accent().alpha(if p.dark() { 0.135 } else { 0.09 }))
            .border(p.hair, p.accent().alpha(0.22));
    } else {
        line = line.hover_fill(p.k.c.hover);
    }
    let description = if s.group == Group::History {
        let output = &s.history[i].output;
        format!(
            "{} · {} ms",
            if output.error.is_some() {
                "Error"
            } else {
                "Success"
            },
            output.elapsed
        )
    } else if s.group == Group::Inspect {
        if item.command.is_empty() {
            "@session".into()
        } else {
            item.command.to_owned()
        }
    } else if item.detail.is_empty() {
        item.target.clone()
    } else {
        item.detail.lines().next().unwrap_or_default().to_owned()
    };
    col().key(format!("{:?}-{i}", s.group)).h(50.).child(
        line.child(
            text(&item.name)
                .font(if selected { p.strong() } else { p.row_title() })
                .color(if selected { p.accent() } else { p.text() })
                .truncate(),
        )
        .child(
            text(description)
                .font(p.description())
                .color(p.muted())
                .truncate(),
        ),
    )
}

fn request(s: &State, item: &Item, p: Paint, h: f32, w: f32, layers: &mut Vec<El>) -> El {
    let draft = &s.draft;
    let compact = w < 540.;
    let send = match draft.command {
        "tools-call" => "Call tool",
        "prompts-get" => "Get prompt",
        "resources-read" | "skills-get" => "Read",
        "tasks-cancel" => "Cancel task",
        "grep" => "Search",
        "logs" => "Read logs",
        "ping" => "Ping",
        _ => "Send",
    };
    let mut header = row().h(54.).px(18.).center_y().gap(10.).child(
        text(item.name.clone())
            .font(p.display())
            .color(p.text())
            .grow(1.)
            .truncate_middle()
            .selectable(true),
    );
    if !compact && item.schema["annotations"]["readOnlyHint"] == true {
        header = header.child(
            StatusPill::new("Read only")
                .compact(true)
                .tone(Tone::Neutral)
                .build(p),
        );
    }
    if !compact {
        header = header.child(surface::mini_caps(p, "shortcut", &[MOD, "↵"], 18.));
    }
    header = header.child(actions(s, p, layers)).child(
        Button::new(send)
            .icon(&ic::ARROW_RIGHT)
            .key("send")
            .tone(ButtonTone::Primary)
            .disabled(s.busy())
            .on_press(State::submit)
            .build(p),
    );
    let mut tabs = row().center_y().gap(6.).px(18.).h(34.);
    let names: &[&str] = if item.schema.is_null() {
        &["Request", "Options"]
    } else {
        &["Request", "Options", "Schema"]
    };
    tabs = tabs
        .child(segment(p, "Request view", names, s.request_tab, |s, i| {
            s.request_tab = i
        }))
        .child(spacer());
    if s.request_tab == 0 && !draft.fields.is_empty() {
        tabs = tabs.child(segment(
            p,
            "Arguments",
            &["Form", "JSON"],
            draft.raw as usize,
            |s, i| s.error = s.draft.switch(i == 1).err(),
        ));
    }
    let mut body = col()
        .key("request-content")
        .px(18.)
        .pt(10.)
        .pb(20.)
        .gap(14.);
    match s.request_tab {
        0 => {
            if !item.detail.is_empty() {
                body = body.child(caption(p, &item.detail).selectable(true));
            }
            body = inputs(s, p, body, layers);
        }
        1 => body = options(s, p, body),
        _ => {
            let schema = pretty(&item.schema);
            body = body
                .child(code(p, "Schema", &schema, h - 120., true, true))
                .child(
                    row().child(
                        Button::new("Copy schema")
                            .on_press_tx(|s: &mut State, tx: &mut Tx| {
                                if let Some(item) = s.item() {
                                    tx.copy(pretty(&item.schema));
                                    s.toasts.push(Toast::success("Schema copied"), tx);
                                }
                            })
                            .build(p),
                    ),
                );
        }
    }
    col()
        .key("request")
        .h(h)
        .clip_y()
        .child(header)
        .child(tabs)
        .child(scroll(
            p,
            &format!(
                "request-{}-{}",
                s.selected.unwrap_or_default(),
                s.request_tab
            ),
            body,
        ))
}

fn inputs(s: &State, p: Paint, mut body: El, layers: &mut Vec<El>) -> El {
    let d = &s.draft;
    let label = match d.command {
        "grep" => "Search pattern",
        "logs" => "Lines",
        "tools-get" => "Tool name",
        "tasks-get" | "tasks-result" | "tasks-cancel" => "Task ID",
        "resources-read"
        | "resources-directory-read"
        | "resources-subscribe"
        | "resources-unsubscribe" => "Resource URI",
        "skills-get" => "Skill name or URI",
        "completion-complete" => {
            if d.resource_completion {
                "URI template"
            } else {
                "Prompt name"
            }
        }
        _ => "",
    };
    if !label.is_empty() {
        body = body.child(field(p, "target", label, "Required", &d.target, |s| {
            &mut s.draft.target
        }));
    }
    let extra = match d.command {
        "grep" => Some(("Result limit", "All matches")),
        "logs" => Some(("Since", "1h or an ISO timestamp")),
        "resources-subscribe" => Some(("Destination file", "Required, absolute path")),
        "resources-read" => Some(("Save to file", "Optional, absolute path")),
        "skills-get" => Some(("File", "SKILL.md")),
        _ => None,
    };
    if let Some((name, hint)) = extra {
        let key = if matches!(d.command, "resources-read" | "resources-subscribe") {
            "output-path"
        } else {
            "extra"
        };
        body = body.child(field(p, key, name, hint, &d.extra, |s| &mut s.draft.extra));
    }
    match d.command {
        "logging-set-level" => {
            let opts: Vec<_> = LEVELS.iter().map(|v| PickerOption::new(*v, *v)).collect();
            body = body.child(
                Picker::new(
                    "level",
                    &opts,
                    Some(&d.target.text),
                    &s.picker,
                    |s: &mut State| &mut s.picker,
                )
                .label("Log level")
                .style(PickerStyle::Field)
                .on_choose(|s, id, _| s.draft.target = TextEdit::new(id))
                .build(p, layers),
            );
        }
        "grep" => {
            let opts: Vec<_> = SCOPES.iter().map(|v| PickerOption::new(*v, *v)).collect();
            body = body
                .child(
                    Picker::new(
                        "scope",
                        &opts,
                        Some(SCOPES[d.scope]),
                        &s.picker,
                        |s: &mut State| &mut s.picker,
                    )
                    .label("Search scope")
                    .style(PickerStyle::Field)
                    .on_choose(|s, id, _| {
                        s.draft.scope = SCOPES.iter().position(|&v| v == id).unwrap_or_default()
                    })
                    .build(p, layers),
                )
                .child(switch(p, "All sessions", d.global, |s, v| {
                    s.draft.global = v
                }))
                .child(switch(p, "Regular expression", d.regex, |s, v| {
                    s.draft.regex = v
                }))
                .child(switch(p, "Case sensitive", d.case_sensitive, |s, v| {
                    s.draft.case_sensitive = v
                }));
        }
        "logs" => {
            body = body.child(switch(p, "Refresh every 1.5 seconds", s.follow, |s, v| {
                s.follow = v;
                if v {
                    s.submit();
                }
            }))
        }
        _ => (),
    }
    if d.has_body() {
        if d.raw {
            body = body
                .child(
                    CodeEditor::new(&d.body)
                        .key("body")
                        .label("JSON arguments")
                        .language("json")
                        .height(154.)
                        .wrap_anywhere(true)
                        .tab_width(2)
                        .scroll_bar(true)
                        .auto_close_pairs(true)
                        .on_edit(|s: &mut State| &mut s.draft.body)
                        .on_change(|s: &mut State, _| s.error = None)
                        .build(p.k),
                )
                .child(
                    row().child(small(p, "Format JSON", |s| match s.draft.arguments() {
                        Ok(value) => {
                            s.error = None;
                            s.draft.body = TextEdit::new(pretty(&value));
                        }
                        Err(e) => s.error = Some(e),
                    })),
                );
        } else {
            for (i, f) in d.fields.iter().enumerate() {
                let mut line = row()
                    .center_y()
                    .gap(7.)
                    .child(title(p, &f.name).shrink())
                    .child(text(&f.kind).color(p.faint()).font(p.meta()));
                if f.required {
                    line = line.child(text("Required").font(p.meta()).color(p.accent()));
                }
                line = line.child(spacer());
                if f.present && !f.required {
                    line = line.child(small(p, "Omit", move |s| {
                        let field = &mut s.draft.fields[i];
                        field.present = false;
                        field.value = TextEdit::default();
                    }));
                }
                let mut control = col().gap(5.).key(format!("arg-{i}")).child(line);
                if !f.choices.is_empty()
                    && f.choices.len() <= 4
                    && f.choices.iter().map(|v| display(v).len()).sum::<usize>() <= 32
                    || f.kind == "boolean" && f.choices.is_empty()
                {
                    let values: Vec<_> = if f.choices.is_empty() {
                        vec!["true".to_owned(), "false".to_owned()]
                    } else {
                        f.choices
                            .iter()
                            .map(|v| {
                                if f.kind == "string" {
                                    display(v)
                                } else {
                                    v.to_string()
                                }
                            })
                            .collect()
                    };
                    let choice = values
                        .iter()
                        .position(|v| v == &f.value.text && (f.present || !v.is_empty()));
                    control = control.child(
                        row().child(
                            Segmented::new(format!("choice-{i}"), &values, choice)
                                .label(&f.name)
                                .fit()
                                .on_pick(move |s: &mut State, n, _| {
                                    let f = &mut s.draft.fields[i];
                                    f.value = TextEdit::new(&values[n]);
                                    f.present = true;
                                    s.error = None;
                                })
                                .build(p),
                        ),
                    );
                } else {
                    let hint = if !f.choices.is_empty() {
                        f.choices.iter().map(display).collect::<Vec<_>>().join(", ")
                    } else if f.kind == "string" {
                        "Enter text".into()
                    } else {
                        format!("Enter {}", f.kind)
                    };
                    control = control.child(
                        TextInput::new(&f.value)
                            .label(&f.name)
                            .placeholder(hint)
                            .width(None)
                            .large()
                            .on_edit(move |s: &mut State| &mut s.draft.fields[i].value)
                            .on_change(move |s: &mut State, _| {
                                s.error = None;
                                s.draft.fields[i].present = true;
                            })
                            .build(p.k),
                    );
                }
                if !f.hint.is_empty() {
                    control = control.child(caption(p, &f.hint));
                }
                body = body.child(control);
            }
        }
    }
    body
}

fn options(s: &State, p: Paint, mut body: El) -> El {
    let d = &s.draft;
    body = body
        .child(field(
            p,
            "timeout",
            "Timeout in seconds",
            "60",
            &d.timeout,
            |s| &mut s.draft.timeout,
        ))
        .child(switch(p, "Verbose diagnostics", d.verbose, |s, v| {
            s.draft.verbose = v
        }));
    if d.command == "tools-call" {
        body = body.child(title(p, "Execution")).child(row().child(segment(
            p,
            "Execution",
            &["Default", "Task", "Detach"],
            d.task,
            |s, i| s.draft.task = i,
        )));
    }
    if matches!(d.command, "tools-call" | "tools-get") {
        body = body
            .child(field(
                p,
                "schema-path",
                "Expected schema file",
                "Optional, absolute path",
                &d.schema_path,
                |s| &mut s.draft.schema_path,
            ))
            .child(
                row().child(segment(p, "Validation", &MODES, d.schema_mode, |s, i| {
                    s.draft.schema_mode = i
                })),
            );
    }
    if let Ok(call) = d.build(&s.session) {
        body = body.child(title(p, "Shell command")).child(
            text(call.command_line())
                .font(p.mono())
                .color(p.muted())
                .wrap_anywhere()
                .selectable(true),
        );
    }
    body
}

fn response(s: &State, p: Paint, h: f32) -> El {
    let mut view = col()
        .key("response")
        .grow(1.)
        .min_h(0.)
        .clip_y()
        .px(16.)
        .pb(14.);
    let mut head = row()
        .key("response-title")
        .h(44.)
        .gap(8.)
        .center_y()
        .child(title(p, "Response"));
    if let Some(out) = &s.output {
        let (label, tone) = if out.error.is_some() {
            ("Error", Tone::Danger)
        } else {
            ("Success", Tone::Success)
        };
        head = head
            .child(
                StatusPill::new(label)
                    .tone(tone)
                    .dot(true)
                    .compact(true)
                    .build(p),
            )
            .child(
                text(format!("{} ms  ·  {} B", out.elapsed, out.json.len()))
                    .font(p.tabular(p.meta()))
                    .color(p.muted()),
            );
    }
    head = head.child(spacer()).child(tool(
        p,
        "expand",
        &ic::OUTLINE_MAXIMIZE,
        if s.expanded {
            "Restore split"
        } else {
            "Expand response"
        },
        |s, _| s.expanded = !s.expanded,
    ));
    view = view.child(head);
    let Some(out) = &s.output else {
        return view.child(
            col()
                .key("awaiting")
                .grow(1.)
                .center()
                .gap(10.)
                .child(icon(&ic::CODE, 24.).color(p.faint()))
                .child(caption(
                    p,
                    if s.busy() {
                        "Waiting for mcpc…"
                    } else {
                        "Send a request to inspect the result."
                    },
                ))
                .child(surface::mini_caps(p, "run-hint", &[MOD, "↵"], 19.)),
        );
    };
    let mut tabs = vec![("JSON", out.json.as_str(), true)];
    if !out.content.is_empty() {
        tabs.push(("Content", &out.content, out.content.starts_with(['[', '{'])));
    }
    tabs.push(("Command", &out.command, false));
    if !out.diagnostic.is_empty() {
        tabs.push(("Diagnostics", &out.diagnostic, false));
    }
    let index = s.output_tab.min(tabs.len() - 1);
    let (name, value, json) = tabs[index];
    let names: Vec<_> = tabs.iter().map(|t| t.0).collect();
    view = view.child(
        row()
            .key("response-tabs")
            .h(32.)
            .gap(4.)
            .center_y()
            .child(segment(p, "Response view", &names, index, |s, i| {
                s.output_tab = i;
                s.response_page = 0;
            }))
            .child(spacer())
            .child(tool(
                p,
                "wrap",
                &ic::TEXT_WRAP,
                if s.wrap {
                    "Disable wrapping"
                } else {
                    "Wrap lines"
                },
                |s, _| s.wrap = !s.wrap,
            ))
            .child(tool(
                p,
                "copy-response",
                &ic::COPY,
                "Copy entire tab",
                move |s, tx| {
                    if let Some(out) = &s.output {
                        let source = match name {
                            "Content" => &out.content,
                            "Command" => &out.command,
                            "Diagnostics" => &out.diagnostic,
                            _ => &out.json,
                        };
                        tx.copy_then(source.clone(), |s: &mut State, result, tx| {
                            let toast = if result.is_ok() {
                                Toast::success("Copied to clipboard")
                            } else {
                                Toast::danger("Could not write to clipboard")
                            };
                            s.toasts.push(toast, tx);
                        });
                    }
                },
            )),
    );
    if let Some(e) = &out.error {
        view = view.child(
            text(e.clone())
                .key("response-error")
                .font(p.description())
                .color(p.danger())
                .truncate()
                .selectable(true)
                .h(22.),
        );
    }
    // Keep Rune's layout and highlighter bounded even for base64 resource payloads.
    const PAGE: usize = 64 * 1024;
    let pages = value.len().div_ceil(PAGE).max(1);
    let page = s.response_page.min(pages - 1);
    let first = value.floor_char_boundary(page * PAGE);
    let end = value.floor_char_boundary(((page + 1) * PAGE).min(value.len()));
    if pages > 1 {
        view = view.child(
            row()
                .key("pages")
                .gap(8.)
                .center_y()
                .child(small(p, "Previous", |s| {
                    s.response_page = s.response_page.saturating_sub(1)
                }))
                .child(caption(p, format!("Page {} of {pages}", page + 1)))
                .child(small(p, "Next", move |s| {
                    s.response_page = (page + 1).min(pages - 1)
                })),
        );
    }
    let remaining =
        h - 100. - if out.error.is_some() { 22. } else { 0. } - if pages > 1 { 26. } else { 0. };
    view.child(
        code(
            p,
            &format!("{name}-{page}"),
            &value[first..end],
            remaining,
            s.wrap,
            json,
        )
        .mt(6.),
    )
}

fn actions(s: &State, p: Paint, layers: &mut Vec<El>) -> El {
    let mut entries = vec![
        MenuItem::new("copy", "Copy command")
            .icon(&ic::TERMINAL)
            .into(),
    ];
    if s.draft.has_body() {
        entries.push(
            MenuItem::new("load", "Load arguments…")
                .icon(&ic::FOLDER)
                .into(),
        );
        entries.push(
            MenuItem::new("args", "Save arguments…")
                .icon(&ic::DOWNLOAD)
                .into(),
        );
    }
    if s.item().is_some_and(|i| !i.schema.is_null()) {
        entries.push(
            MenuItem::new("schema", "Save schema…")
                .icon(&ic::CODE)
                .into(),
        );
    }
    if s.output.is_some() {
        entries.push(
            MenuItem::new("response", "Save response…")
                .icon(&ic::DOWNLOAD)
                .into(),
        );
    }
    let related: &[usize] = match s.group {
        Group::Tools => &[6],
        Group::Prompts => &[15],
        Group::Resources => &[8, 9, 10],
        Group::Templates => &[16],
        Group::Tasks => &[13, 14],
        _ => &[],
    };
    if !related.is_empty() {
        entries.push(MenuEntry::Separator);
        for &i in related {
            entries.push(
                MenuItem::new(i.to_string(), ACTIONS[i].title)
                    .danger(ACTIONS[i].command == "tasks-cancel")
                    .into(),
            );
        }
    }
    let menu = ActionMenu::new("request-actions", &entries, &s.actions, |s: &mut State| {
        &mut s.actions
    })
    .label("Request actions")
    .placement(rune::Side::Bottom, rune::Align::End)
    .min_width(208.)
    .on_choose(choose_action);
    let trigger = menu.trigger(
        IconButton::new(&ic::OUTLINE_DOTS)
            .variant(rune_kit::IconButtonVariant::Ghost)
            .label("Request actions")
            .help("Request actions")
            .side(28.)
            .build(p.k)
            .key("more"),
    );
    menu.mount(p, "more", layers);
    trigger
}

fn choose_action(s: &mut State, id: &str, tx: &mut Tx) {
    let Some(item) = s.item() else {
        return;
    };
    let data = match id {
        "copy" => {
            match s.draft.build(&s.session) {
                Ok(call) => {
                    tx.copy(call.command_line());
                    s.toasts.push(Toast::success("Command copied"), tx);
                }
                Err(e) => s.error = Some(e),
            }
            return;
        }
        "load" => {
            tx.open_file(
                rune::FileDialogOptions::new().filter("JSON", &["json"]),
                |s: &mut State, result, _| match result {
                    Ok(Some(path)) => s.transfer(path, None),
                    Err(e) => s.error = Some(e.to_string()),
                    _ => (),
                },
            );
            return;
        }
        "args" => match s.draft.arguments() {
            Ok(v) => pretty(&v),
            Err(e) => {
                s.error = Some(e);
                return;
            }
        },
        "schema" => pretty(&item.schema),
        "response" => {
            if let Some(result) = &s.output {
                result.json.clone()
            } else {
                return;
            }
        }
        _ => {
            if let Ok(i) = id.parse::<usize>()
                && !s.busy()
            {
                let target = if s.group == Group::Templates {
                    item.target.clone()
                } else {
                    s.draft.target.text.clone()
                };
                let arg = s.draft.fields.first().map(|f| f.name.clone());
                s.inspect(i);
                s.draft = Draft::new(&Item::action(ACTIONS[i]));
                s.draft.target = TextEdit::new(target);
                if s.draft.command == "completion-complete"
                    && let Some(name) = arg
                {
                    s.draft.body = TextEdit::new(pretty(&serde_json::json!({(name):""})));
                }
                s.output = None;
            }
            return;
        }
    };
    let opts = rune::FileDialogOptions {
        title: "Save JSON".into(),
        file_name: Some(format!("{id}.json")),
        ..Default::default()
    }
    .filter("JSON", &["json"]);
    tx.save_file(opts, move |s: &mut State, result, _| match result {
        Ok(Some(path)) => s.transfer(path, Some(data)),
        Err(e) => s.error = Some(e.to_string()),
        _ => (),
    });
}
