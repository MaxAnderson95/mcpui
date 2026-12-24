mod json;
mod onboarding;
mod work;

use crate::{request::*, state::*};
use anomaly_rune_ui::*;
pub use json::JsonEditor;
use rune::{Cx, El, Icon, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{IconButton, TextInput};
use rune_theme_opencode::icons as ic;

const MOD: &str = if cfg!(target_os = "macos") {
    "⌘"
} else {
    "Ctrl"
};
const TOP: f32 = 46.;

fn spacer() -> El {
    el().grow(1.)
}
fn rule(p: Paint) -> El {
    el().h(p.hair).w_full().fill(p.text().alpha(0.10))
}
fn caption(p: Paint, label: impl Into<String>) -> El {
    text(label.into())
        .font(p.description())
        .color(p.muted())
        .wrap_anywhere()
}
fn title(p: Paint, label: impl Into<String>) -> El {
    text(label.into())
        .font(p.strong())
        .color(p.text())
        .truncate()
}
fn tool(
    p: Paint,
    key: &str,
    image: &'static Icon,
    help: &str,
    act: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    IconButton::new(image)
        .variant(rune_kit::IconButtonVariant::Ghost)
        .label(help.to_owned())
        .help(help.to_owned())
        .side(28.)
        .on_press(act)
        .build(p.k)
        .key(key.to_owned())
}
fn button(p: Paint, label: &str, act: impl Fn(&mut State) + 'static) -> El {
    Button::new(label).key(label).on_press(act).build(p)
}
fn small(p: Paint, label: &str, act: impl Fn(&mut State) + 'static) -> El {
    Button::new(label)
        .key(label)
        .size(ButtonSize::Small)
        .tone(ButtonTone::GhostMuted)
        .on_press(act)
        .build(p)
}
fn field(
    p: Paint,
    key: &str,
    label: &str,
    hint: &str,
    value: &TextEdit,
    access: impl Fn(&mut State) -> &mut TextEdit + Copy + 'static,
) -> El {
    let mut input = TextInput::new(value)
        .large()
        .label(label.to_owned())
        .placeholder(hint.to_owned())
        .width(None)
        .on_edit(access)
        .on_change(|s: &mut State, _| s.error = None);
    if matches!(key, "config-path" | "schema-path" | "output-path") {
        let save = key == "output-path";
        input = input.trailing(tool(
            p,
            "browse",
            &ic::FOLDER,
            "Choose file",
            move |_, tx| {
                let opts = rune::FileDialogOptions::new();
                let picked =
                    move |s: &mut State, answer: rune::FileDialogResult, _: &mut Tx| match answer {
                        Ok(Some(path)) => *access(s) = TextEdit::new(path.to_string_lossy()),
                        Err(e) => s.error = Some(e.to_string()),
                        _ => (),
                    };
                if save {
                    tx.save_file(opts, picked);
                } else {
                    tx.open_file(opts, picked);
                }
            },
        ));
    }
    let input = input.build(p.k).key("value");
    col()
        .w_full()
        .key(key.to_owned())
        .gap(5.)
        .child(title(p, label))
        .child(input)
}
fn switch(p: Paint, label: &str, on: bool, set: impl Fn(&mut State, bool) + 'static) -> El {
    SettingsRow::new(label, label).switch(on, set).build(p)
}
fn scroll(p: Paint, key: &str, content: El) -> El {
    let view = col()
        .grow(1.)
        .min_h(0.)
        .shrink()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(content);
    rune_kit::scroll_bar(p.k, &format!("{key}-scroll"), key, view)
        .grow(1.)
        .min_h(0.)
        .shrink()
}
fn segment(
    p: Paint,
    key: &str,
    names: &[&str],
    selected: usize,
    choose: impl Fn(&mut State, usize) + 'static,
) -> El {
    Segmented::new(key, names, Some(selected))
        .label(key)
        .fit()
        .on_pick(move |s: &mut State, i, tx: &mut Tx| {
            tx.instant();
            choose(s, i)
        })
        .build(p)
}
fn code(p: Paint, key: &str, source: &str, height: f32, wrap: bool, json: bool) -> El {
    let mut view = rune_kit::CodeView::new(source)
        .key(key.to_owned())
        .label(key.to_owned())
        .selectable(true)
        .height(height.max(60.))
        .wrap_anywhere(wrap)
        .scroll_bar(true)
        .line_numbers(true);
    if json && source.len() < 256 * 1024 {
        view = view.language("json");
    }
    view.build(p.k)
}
fn glyph(group: Group) -> &'static Icon {
    match group {
        Group::Tools => &ic::CUBE,
        Group::Prompts => &ic::PROMPT,
        Group::Resources => &ic::FOLDER,
        Group::Templates => &ic::CODE,
        Group::Skills => &ic::POST_SKILL,
        Group::Tasks => &ic::CHECKLIST,
        Group::Inspect => &ic::SERVER,
        Group::History => &ic::OUTLINE_LIST_CHANGELOG,
    }
}
fn toggle_theme(s: &mut State, dark: bool, tx: &mut Tx) {
    s.dark = Some(!dark);
    tx.instant();
}
fn toggle_bar(s: &mut State, _: &mut Tx) {
    s.sidebar.toggle();
}
#[cfg(target_os = "macos")]
fn update_reminder(s: &State, p: Paint) -> Option<El> {
    let version = s.updater.as_ref()?.pending_version()?;
    Some(
        Button::new(format!("Update to {version}"))
            .key("update")
            .icon(&ic::DOWNLOAD)
            .size(ButtonSize::Small)
            .on_press(State::check_for_updates)
            .build(p),
    )
}
#[cfg(not(target_os = "macos"))]
fn update_reminder(_: &State, _: Paint) -> Option<El> {
    None
}
fn status(p: Paint, v: &serde_json::Value) -> El {
    let status = string(&v["status"]);
    let tone = match status {
        "live" | "active" => Tone::Success,
        "connecting" => Tone::Warning,
        _ => Tone::Muted,
    };
    StatusPill::new(status)
        .compact(true)
        .tone(tone)
        .dot(true)
        .build(p)
}
fn sidebar(s: &State, p: Paint) -> El {
    let header = row()
        .h(TOP)
        .center_y()
        .window_drag()
        .child(spacer())
        .child(tool(
            p,
            "sidebar",
            &ic::LAYOUT_LEFT,
            "Hide sidebar",
            toggle_bar,
        ))
        .child(tool(p, "new", &ic::PLUS, "New connection", |s, _| {
            s.navigate(Screen::Connect)
        }));
    let mut nav = col().w_full().gap(1.).pb(12.);
    if !s.session.is_empty() {
        for group in Group::ALL {
            let mut item = NavItem::new(group.title(), glyph(group), group.title())
                .selected(s.screen == Screen::Work && s.group == group)
                .on_press(move |s: &mut State| s.go(group));
            let count = if group == Group::History {
                Some(s.history.iter().filter(|r| r.session == s.session).count())
            } else if group.list().is_some() {
                s.catalog.get(&group).map(Vec::len)
            } else {
                None
            };
            if let Some(n) = count {
                item = item.trailing(
                    text(n.to_string())
                        .font(p.tabular(p.meta()))
                        .color(p.faint()),
                );
            }
            nav = nav.child(item.build(p));
        }
        nav = nav.child(el().h(12.));
    }
    nav = nav.child(
        row()
            .h(32.)
            .center_y()
            .pl(9.)
            .child(caption(p, "Sessions"))
            .child(spacer())
            .child(tool(p, "sync", &ic::REFRESH, "Refresh sessions", |s, _| {
                s.inventory()
            })),
    );
    for (i, session) in s.sessions.iter().enumerate() {
        let name = string(&session["name"]).to_owned();
        let active = s.session == name;
        nav = nav.child(
            NavItem::new(format!("session-{i}"), &ic::MCP, &name)
                .trailing(p.dot(if session["status"] == "live" {
                    Tone::Success
                } else {
                    Tone::Muted
                }))
                .selected(active)
                .on_press(move |s: &mut State| s.open_session(name.clone()))
                .build(p),
        );
    }
    if s.sessions.is_empty() {
        nav = nav.child(caption(p, "No sessions").px(9.).py(6.));
    }
    col()
        .key("sidebar-pane")
        .w(s.sidebar.width - 7.)
        .h_full()
        .pl(9.)
        .child(header)
        .child(
            palette_trigger(p, "commands", "Quick jump", &[MOD, "K"])
                .on_press(|s: &mut State| s.palette.open())
                .mb(12.),
        )
        .child(scroll(p, "nav", nav))
        .child(
            NavItem::new("manage", &ic::SLIDERS, "Manage mcpc")
                .selected(s.screen == Screen::Manage)
                .on_press(|s: &mut State| s.navigate(Screen::Manage))
                .build(p),
        )
        .child(
            row()
                .h(46.)
                .center_y()
                .pl(8.)
                .gap(7.)
                .child(icon(&ic::MCP, 16.).color(p.muted()))
                .child(title(p, "mcpui"))
                .child(spacer())
                .child(tool(p, "home", &ic::HELP, "Getting started", |s, _| {
                    s.navigate(Screen::Welcome)
                }))
                .child(tool(
                    p,
                    "theme",
                    &ic::APPEARANCE,
                    "Switch appearance",
                    move |s, tx| toggle_theme(s, p.dark(), tx),
                )),
        )
}

fn panel_header(s: &State, p: Paint, show: bool) -> El {
    let mut bar = row()
        .key("titlebar")
        .instant_changes()
        .h(TOP)
        .px(14.)
        .gap(8.)
        .center_y()
        .window_drag();
    if !show {
        if cfg!(target_os = "macos") {
            bar = bar.pl(80.);
        }
        if s.screen == Screen::Welcome && s.sessions.is_empty() {
            bar = bar.child(tool(
                p,
                "theme",
                &ic::APPEARANCE,
                "Switch appearance",
                move |s, tx| toggle_theme(s, p.dark(), tx),
            ));
        } else {
            bar = bar.child(tool(
                p,
                "open-sidebar",
                &ic::LAYOUT_LEFT,
                "Show sidebar",
                toggle_bar,
            ));
        }
    }
    // Progress uses the flexible space before the fixed toolbar. A running
    // request must never move a target or put Stop under the last click.
    let mut progress = row()
        .key("progress")
        .grow(1.)
        .min_w(0.)
        .center_y()
        .justify_end()
        .gap(8.);
    if s.show_progress() {
        progress = progress
            .child(
                text(s.busy_label())
                    .font(p.description())
                    .color(p.muted())
                    .shrink()
                    .truncate(),
            )
            .child(button(p, "Stop", State::stop));
    }
    if s.screen == Screen::Work {
        let info = s.current().unwrap_or(&serde_json::Value::Null);
        bar = bar
            .child(icon(&ic::MCP, 16.).color(p.muted()))
            .child(title(p, &s.session).max_w(180.).shrink())
            .child(icon(&ic::CHEVRON_RIGHT, 13.).color(p.faint()))
            .child(title(p, s.group.title()))
            .children(update_reminder(s, p))
            .child(progress)
            .child(status(p, info))
            .child(
                tool(p, "ping", &ic::WAVEFORM, "Ping server", |s, tx| {
                    run_inspector(s, tx, 1);
                })
                .aria_disabled(s.busy()),
            )
            .child(
                tool(p, "logs", &ic::TERMINAL, "View logs", |s, tx| {
                    run_inspector(s, tx, 4);
                })
                .aria_disabled(s.busy()),
            );
    } else {
        let name = match s.screen {
            Screen::Welcome => "mcpui",
            Screen::Login => "Sign in",
            Screen::Connect => "New connection",
            _ => "Manage mcpc",
        };
        bar = bar
            .child(title(p, name))
            .children(update_reminder(s, p))
            .child(progress);
        if !s.session.is_empty() {
            bar = bar.child(small(p, "Back to workbench", |s| s.navigate(Screen::Work)));
        }
    }
    bar.child(
        tool(p, "refresh", &ic::REFRESH, "Refresh", |s, tx| {
            tx.instant();
            s.refresh()
        })
        .aria_disabled(s.busy()),
    )
}

fn run_inspector(s: &mut State, tx: &mut Tx, index: usize) {
    if s.busy() {
        return;
    }
    // Replace the previous request and catalog together, without crossfading text.
    tx.instant();
    if s.group != Group::Inspect || s.selected != Some(index) {
        s.inspect(index);
    }
    s.submit();
}

fn palette(s: &State, p: Paint, layers: &mut Vec<El>) {
    if !s.palette.is_open() {
        return;
    }
    let mut items = vec![
        PaletteItem::new("connect", "New connection", "Workspace")
            .icon(&ic::PLUS)
            .keys(&[MOD, "N"]),
        PaletteItem::new("login", "Sign in with OAuth", "Workspace").icon(&ic::LOCK),
        PaletteItem::new("manage", "Manage sessions and profiles", "Workspace").icon(&ic::SLIDERS),
        PaletteItem::new("theme", "Switch appearance", "Workspace").icon(&ic::APPEARANCE),
        PaletteItem::new("bar", "Toggle sidebar", "Workspace")
            .icon(&ic::LAYOUT_LEFT)
            .keys(&[MOD, "B"]),
        PaletteItem::new("welcome", "Getting started", "Workspace").icon(&ic::HELP),
    ];
    #[cfg(target_os = "macos")]
    if s.updater.is_some() {
        items.push(
            PaletteItem::new("updates", "Check for updates", "Workspace").icon(&ic::DOWNLOAD),
        );
    }
    for (i, session) in s.sessions.iter().enumerate() {
        items.push(
            PaletteItem::new(format!("s{i}"), string(&session["name"]), "Sessions").icon(&ic::MCP),
        );
    }
    if !s.session.is_empty() {
        for (i, g) in Group::ALL.iter().enumerate() {
            items.push(
                PaletteItem::new(format!("g{i}"), g.title(), "Browse")
                    .icon(glyph(*g))
                    .keys(&[MOD, &(i + 1).to_string()]),
            );
        }
        for (i, a) in ACTIONS.iter().enumerate() {
            items.push(
                PaletteItem::new(format!("a{i}"), a.title, "Inspect")
                    .subtitle(a.command)
                    .icon(&ic::TERMINAL),
            );
        }
        for (i, t) in s
            .catalog
            .get(&Group::Tools)
            .into_iter()
            .flatten()
            .enumerate()
        {
            items.push(PaletteItem::new(format!("t{i}"), &t.name, "Tools").icon(&ic::CUBE));
        }
    }
    CommandPalette::new(
        &s.palette,
        items,
        |s: &mut State| &mut s.palette,
        move |s: &mut State, id: &str, tx: &mut Tx| {
            let index = || id[1..].parse::<usize>().unwrap_or_default();
            match id {
                "theme" => toggle_theme(s, p.dark(), tx),
                "bar" => s.sidebar.toggle(),
                "welcome" => s.navigate(Screen::Welcome),
                "manage" => s.navigate(Screen::Manage),
                "connect" => s.navigate(Screen::Connect),
                "login" => s.navigate(Screen::Login),
                #[cfg(target_os = "macos")]
                "updates" => s.check_for_updates(),
                _ if s.busy() => (),
                _ if id.starts_with('s') => {
                    if let Some(session) = s.sessions.get(index()) {
                        s.open_session(string(&session["name"]).to_owned())
                    }
                }
                _ if id.starts_with('g') => s.go(Group::ALL[index()]),
                _ if id.starts_with('a') => s.inspect(index()),
                _ if id.starts_with('t') => {
                    s.go(Group::Tools);
                    s.select(index());
                }
                _ => (),
            }
        },
    )
    .placeholder("Find a tool, session or command…")
    .mount(p, layers);
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.keyboard_focus_only();
    let p = Paint::from_cx(cx, s.dark, DensityProfile::Workspace);
    let (w, h) = cx.window_size();
    let mut layers = Vec::new();
    let show = s.sidebar.open && (s.screen != Screen::Welcome || !s.sessions.is_empty());
    let sidebar_width = s.sidebar.width.min(w - 620.);
    let mut root = row().w_full().h_full().fill(p.k.c.bg_deep).pr(7.).py(7.);
    if show {
        root = root.child(sidebar(s, p).w(sidebar_width - 7.)).child(
            el().w(7.)
                .h_full()
                .cursor(rune::Cursor::ResizeColumn)
                .hover_fill(p.accent().alpha(0.16))
                .on_drag(|s: &mut State, d, tx| {
                    tx.instant();
                    s.sidebar.drag(d);
                }),
        );
    } else {
        root = root.pl(7.);
    }
    let mut panel = col()
        .key("panel")
        .grow(1.)
        .min_w(0.)
        .h_full()
        .clip_rounded(10.)
        .child(panel_header(s, p, show))
        .child(rule(p));
    if let Some(e) = &s.error {
        panel = panel.child(
            row()
                .key("problem")
                .center_y()
                .gap(8.)
                .px(16.)
                .py(6.)
                .fill(p.danger().alpha(0.08))
                .child(icon(&ic::WARNING, 16.).color(p.danger()))
                .child(
                    text(e.clone())
                        .font(p.description())
                        .color(p.danger())
                        .grow(1.)
                        .wrap_anywhere()
                        .max_h(52.)
                        .clip_y()
                        .selectable(true),
                )
                .child(tool(p, "dismiss", &ic::CLOSE, "Dismiss error", |s, _| {
                    s.error = None
                })),
        );
    }
    let body = if s.screen == Screen::Work {
        work::view(
            s,
            p,
            w - if show { sidebar_width + 7. } else { 14. },
            h - 14. - TOP,
            &mut layers,
        )
    } else {
        onboarding::view(s, p)
    };
    root = root.child(surface::apply(
        panel.child(body),
        p,
        SurfaceLevel::Panel,
        10.,
    ));
    if s.screen == Screen::Work && !s.palette.is_open() && s.confirm.is_none() {
        json::completions(s, p, cx, &mut layers);
    }
    palette(s, p, &mut layers);
    if let Some(confirm) = &s.confirm {
        let dialog = ModalPanel::alert("warning", "Confirm request", ModalWidth::Narrow)
            .description(confirm.call.warning.as_deref().unwrap_or_default())
            .button(button(p, "Cancel", |s| s.confirm = None))
            .button(
                Button::new("Continue")
                    .tone(ButtonTone::Danger)
                    .on_press(|s: &mut State| {
                        if let Some(mut pending) = s.confirm.take() {
                            pending.call.warning = None;
                            s.start(pending.job, pending.call);
                        }
                    })
                    .build(p),
            )
            .build(p);
        ModalSheet::new("confirm", dialog)
            .bounds(ScrimBounds::Window)
            .click_outside(false)
            .on_close(|s: &mut State| s.confirm = None)
            .mount(p, &mut layers);
    }
    ToastOverlay::new(&s.toasts, |s: &mut State| &mut s.toasts).mount(p, cx, &mut layers);
    rune_kit::root(root, layers).on_window_focus(|s: &mut State, focused, _| {
        if focused {
            s.watch.check_now();
        }
    })
}
