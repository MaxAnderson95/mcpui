use super::*;
use crate::connect::{Connection, LOGIN_OPTIONS};
use rune_kit::TextArea;
use serde_json::Value;

pub fn view(s: &State, p: Paint) -> El {
    match s.screen {
        Screen::Welcome => welcome(s, p),
        Screen::Manage => scroll(p, "manage", manage(s, p)),
        _ => scroll(p, "connect", connection(s, p)),
    }
}

fn page() -> El {
    col()
        .w_full()
        .max_w(580.)
        .self_center()
        .px(28.)
        .pt(28.)
        .pb(40.)
        .gap(18.)
}

fn heading(p: Paint, name: &str, description: &str) -> El {
    col()
        .gap(6.)
        .child(text(name.to_owned()).font(p.headline()).color(p.text()))
        .child(caption(p, description))
}

fn endpoint(session: &Value) -> String {
    if let Some(url) = session["server"]["url"].as_str() {
        url.split(['?', '#'])
            .next()
            .unwrap_or_default()
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .to_owned()
    } else {
        format!("stdio · {}", string(&session["server"]["command"]))
    }
}

fn mark(p: Paint) -> El {
    let mut art = row().gap(14.).center_y();
    for reverse in [false, true] {
        let mut grid = row().gap(4.).center_y();
        for n in 0..14 {
            let i = if reverse { 13 - n } else { n };
            let mut stripe = col().gap(4.);
            for j in 0..9 {
                let hot = [4, 4, 4, 4, 4, 4, 3, 2, 6, 4, 4, 4, 4, 4][i] == j;
                let color = if hot {
                    p.accent().alpha(0.15 + 0.06 * i as f32)
                } else {
                    p.faint().alpha(0.03 + 0.013 * i as f32)
                };
                stripe = stripe.child(el().size(3., 3.).radius(1.5).fill(color));
            }
            grid = grid.child(stripe);
        }
        art = art.child(grid);
        if !reverse {
            art = art.child(
                surface::apply(col().center().size(72., 72.), p, SurfaceLevel::Card, 20.)
                    .child(icon(&ic::MCP, 40.).color(p.text())),
            );
        }
    }
    art.a11y_hidden()
}

fn welcome(s: &State, p: Paint) -> El {
    let mut actions = row().center_y().gap(10.).child(
        Button::new("Connect a server")
            .key("connect")
            .icon(&ic::PLUS)
            .tone(ButtonTone::Primary)
            .disabled(s.busy())
            .on_press(|s: &mut State| s.navigate(Screen::Connect))
            .build(p),
    );
    if !s.sessions.iter().any(|v| v["name"] == "@mcpui-lab") {
        actions = actions.child(
            Button::new("Try the local lab")
                .key("lab")
                .icon(&ic::FLASK)
                .disabled(s.busy())
                .on_press(|s: &mut State| s.start(Job::Connect, Call::default()))
                .build(p),
        );
    }
    let mut content = col()
        .gap(12.)
        .items_center()
        .w_full()
        .max_w(460.)
        .self_center()
        .child(mark(p).mb(4.))
        .child(
            text("mcpui")
                .font(rune::TextStyle::new(32., 650.).tracking(-1.3).lh(40.))
                .color(p.text()),
        )
        .child(
            text("Explore a server and test your first request.")
                .font(p.row_title())
                .color(p.muted()),
        )
        .child(actions.mt(12.));
    if s.error.is_some() && s.sessions.is_empty() {
        content = content
            .child(caption(
                p,
                "Check your mcpc installation and Node.js 22.12 or newer.",
            ))
            .child(
                row()
                    .gap(12.)
                    .center_y()
                    .child(
                        text("npm install -g @apify/mcpc")
                            .font(p.mono())
                            .color(p.text())
                            .selectable(true),
                    )
                    .child(button(p, "Retry", State::inventory)),
            );
    } else if s.sessions.is_empty() {
        content =
            content.child(caption(p, "The lab runs locally on Node.js. No account needed.").mt(4.));
    } else {
        let mut list = col()
            .gap(2.)
            .mt(16.)
            .w_full()
            .max_w(390.)
            .child(caption(p, "Resume a session").px(10.).mb(6.));
        for (i, session) in s.sessions.iter().take(3).enumerate() {
            let name = string(&session["name"]).to_owned();
            list = list.child(
                row()
                    .key(format!("resume-{i}"))
                    .center_y()
                    .gap(8.)
                    .px(10.)
                    .h(34.)
                    .radius(7.)
                    .hover_fill(p.k.c.hover)
                    .focusable(true)
                    .keyboard_focus_only()
                    .focus_ring(1., 0., p.k.c.border_focus)
                    .role("button")
                    .label(format!("Open {name}"))
                    .child(p.dot(if session["status"] == "live" {
                        Tone::Success
                    } else {
                        Tone::Warning
                    }))
                    .child(title(p, &name).max_w(150.))
                    .child(
                        text(endpoint(session))
                            .font(p.description())
                            .color(p.muted())
                            .grow(1.)
                            .truncate_middle(),
                    )
                    .child(icon(&ic::CHEVRON_RIGHT, 14.).color(p.faint()))
                    .on_press(move |s: &mut State| s.open_session(name.clone())),
            );
        }
        content = content.child(list);
    }
    col().grow(1.).center().pb(36.).child(content)
}

fn connection(s: &State, p: Paint) -> El {
    let c = &s.connection;
    let login = s.screen == Screen::Login;
    let mut body=page().child(if login {
        heading(p,"Sign in","mcpc saves the profile in your system keychain. For browser sign-in, return here after authorizing access.")
    }else{heading(p,"Connect a server","Use a remote endpoint or an existing MCP config. Sessions are shared with mcpc.")});
    if !login {
        body = body.child(
            Segmented::new("mode", &["HTTP", "Config file", "Discover"], Some(c.mode))
                .label("Connection type")
                .on_pick(|s: &mut State, i, _| {
                    if s.connection.mode != i {
                        s.connection.mode = i;
                        s.connection.server = TextEdit::default();
                        s.connection.headers = TextEdit::default();
                        s.connection.stdio = false;
                        s.connection.anonymous = false;
                        s.error = None;
                    }
                })
                .build(p),
        );
    }
    if login || c.mode != 2 {
        let config = !login && c.mode == 1;
        body = body.child(field(
            p,
            if config { "config-path" } else { "server" },
            if config {
                "Config file or entry"
            } else {
                "Server address"
            },
            if config {
                "~/.vscode/mcp.json:filesystem"
            } else {
                "https://example.com/mcp"
            },
            &c.server,
            |s| &mut s.connection.server,
        ));
        if !login {
            body = body.child(field(
                p,
                "name",
                "Session name",
                "Automatic, or @my-server",
                &c.name,
                |s| &mut s.connection.name,
            ));
        }
        if login || !c.anonymous {
            let mut profile = field(p, "profile", "OAuth profile", "default", &c.profile, |s| {
                &mut s.connection.profile
            });
            if !login && !config {
                profile = profile.child(
                    row()
                        .center_y()
                        .child(caption(p, "Need authorization?"))
                        .child(small(p, "Sign in", |s| s.navigate(Screen::Login))),
                );
            }
            body = body.child(profile);
        }
    } else {
        body=body.child(caption(p,"mcpc scans standard config locations in this directory and your home folder and connects the remote servers it finds."));
    }
    if login {
        body = body
            .child(
                Segmented::new(
                    "grant",
                    &["Browser", "Client credentials", "Enterprise SSO"],
                    Some(c.grant),
                )
                .label("Grant type")
                .on_pick(|s: &mut State, i, _| s.connection.grant = i)
                .build(p),
            )
            .child(field(
                p,
                "scopes",
                "Scopes",
                "Space-separated scopes",
                &c.scope,
                |s| &mut s.connection.scope,
            ))
            .child(field(
                p,
                "client",
                "Client ID",
                "Optional for dynamic registration",
                &c.client,
                |s| &mut s.connection.client,
            ));
        if c.grant > 0 {
            body=body.child(caption(p,"Use a signing key path in Advanced, or sign in with mcpc for secret-based credentials."));
        }
    } else if c.mode != 0 {
        body=body.child(switch(p,"Include stdio in bulk connections",c.stdio,|s,v|s.connection.stdio=v))
            .child(caption(p,"A named stdio entry runs its command even when bulk stdio is off. Leave the session name empty for a whole file."));
    }
    body = body.child(
        row().child(
            Button::new("Advanced")
                .tone(ButtonTone::GhostMuted)
                .icon(if c.advanced {
                    &ic::CHEVRON_DOWN
                } else {
                    &ic::CHEVRON_RIGHT
                })
                .on_press(|s: &mut State| s.connection.advanced = !s.connection.advanced)
                .build(p),
        ),
    );
    if c.advanced {
        body = body.child(field(
            p,
            "timeout",
            "Timeout in seconds",
            "60",
            &c.timeout,
            |s| &mut s.connection.timeout,
        ));
        if login {
            body = body
                .child(caption(
                    p,
                    format!(
                        "One option per line, name=value. Accepted: {}.",
                        LOGIN_OPTIONS.join(", ")
                    ),
                ))
                .child(
                    TextArea::new(&c.options)
                        .label("OAuth options")
                        .placeholder("callback-host=localhost")
                        .width(None)
                        .rows(4)
                        .return_inserts_newline(true)
                        .on_edit(|s: &mut State| &mut s.connection.options)
                        .build(p.k)
                        .key("login-options"),
                );
        } else {
            if c.mode == 0 {
                body=body.child(switch(p,"Connect anonymously",c.anonymous,|s,v|s.connection.anonymous=v))
                    .child(title(p,"HTTP headers"))
                    .child(TextArea::new(&c.headers).label("HTTP headers").width(None).rows(3).placeholder("Name: value").return_inserts_newline(true)
                        .on_edit(|s:&mut State|&mut s.connection.headers).build(p.k).key("headers"))
                    .child(caption(p,"One header per line. mcpui passes these to mcpc in a temporary config file. Use a trusted config for environment references."));
            }
            body = body
                .child(field(
                    p,
                    "version",
                    "Protocol version",
                    "Negotiate automatically",
                    &c.version,
                    |s| &mut s.connection.version,
                ))
                .child(field(
                    p,
                    "proxy",
                    "Proxy listener",
                    "Optional, e.g. 127.0.0.1:8080",
                    &c.proxy,
                    |s| &mut s.connection.proxy,
                ))
                .child(switch(p, "Skip TLS verification", c.insecure, |s, v| {
                    s.connection.insecure = v
                }));
        }
    }
    body.child(
        row()
            .center_y()
            .gap(8.)
            .child(small(p, "Cancel", move |s| {
                s.navigate(if login {
                    Screen::Connect
                } else {
                    Screen::Welcome
                })
            }))
            .child(spacer())
            .child(surface::mini_caps(p, "submit-keys", &[MOD, "↵"], 18.))
            .child(
                Button::new(if login {
                    "Sign in"
                } else if c.mode == 2 {
                    "Discover and connect"
                } else {
                    "Connect"
                })
                .key("submit")
                .tone(ButtonTone::Primary)
                .disabled(s.busy())
                .on_press(State::submit)
                .build(p),
            ),
    )
}

fn manage(s: &State, p: Paint) -> El {
    let mut body = page().child(
        row()
            .center_y()
            .gap(8.)
            .child(title(p, "Sessions"))
            .child(spacer())
            .child(button(p, "Connect", |s| s.navigate(Screen::Connect))),
    );
    for (i, session) in s.sessions.iter().enumerate() {
        let name = string(&session["name"]).to_string();
        let mut line = row()
            .key(format!("session-{i}"))
            .center_y()
            .gap(6.)
            .child(
                col().grow(1.).gap(3.).child(title(p, &name)).child(
                    text(endpoint(session))
                        .font(p.description())
                        .color(p.muted())
                        .truncate_middle(),
                ),
            )
            .child(status(p, session));
        for (cmd, image, desc) in [
            ("restart", &ic::REFRESH, "Restart and discard server state"),
            ("close", &ic::CLOSE, "Close session"),
        ] {
            let name = name.clone();
            line = line.child(tool(p, &format!("{cmd}-{i}"), image, desc, move |s, _| {
                s.start(
                    Job::Manage,
                    Call {
                        args: vec![cmd.into(), name.clone()],
                        warning: Some(format!(
                            "{desc}: {name}? This also affects other mcpc clients."
                        )),
                        input: None,
                    },
                )
            }));
        }
        body = body.child(line);
    }
    if s.sessions.is_empty() {
        body = body.child(caption(
            p,
            "No sessions. Connect a server to start testing.",
        ));
    }
    body = body.child(rule(p)).child(
        row()
            .center_y()
            .child(title(p, "OAuth profiles"))
            .child(spacer())
            .child(button(p, "Sign in", |s| {
                s.connection = Connection::default();
                s.navigate(Screen::Login);
            })),
    );
    for (i, profile) in s.profiles.iter().enumerate() {
        let name = string(&profile["name"]).to_owned();
        let url = string(&profile["serverUrl"]).to_owned();
        let target = url.clone();
        let key = name.clone();
        body = body.child(
            row()
                .key(format!("profile-{i}"))
                .center_y()
                .gap(6.)
                .child(
                    col().grow(1.).child(title(p, &name)).child(
                        text(url.clone())
                            .font(p.description())
                            .color(p.muted())
                            .truncate_middle(),
                    ),
                )
                .child(small(p, "Use profile", move |s| {
                    s.connection = Connection {
                        profile: TextEdit::new(&key),
                        server: TextEdit::new(&target),
                        ..Default::default()
                    };
                    s.navigate(Screen::Connect);
                }))
                .child(small(p, "Sign out", move |s| {
                    s.start(
                        Job::Manage,
                        Call {
                            args: vec!["logout".into(), url.clone(), format!("--profile={name}")],
                            input: None,
                            warning: Some(format!("Delete the {name} profile for {url}?")),
                        },
                    )
                })),
        );
    }
    if s.profiles.is_empty() {
        body = body.child(caption(p, "Sign in to save credentials with mcpc."));
    }
    #[cfg(target_os = "macos")]
    if let Some(updater) = &s.updater {
        body = updates(p, updater, body.child(rule(p)));
    }
    body = body
        .child(rule(p))
        .child(title(p, "Clean up mcpc"))
        .child(caption(p, "Changes apply to the whole mcpc installation."));
    let mut buttons = row().gap(6.).flex_wrap();
    for (target, what) in [
        ("", "Stale data"),
        ("logs", "Logs"),
        ("sessions", "Sessions"),
        ("profiles", "Profiles"),
        ("all", "All data"),
    ] {
        buttons=buttons.child(button(p,what,move|s|{
            let mut args=vec!["clean".into()];
            if !target.is_empty(){args.push(target.into());}
            s.start(Job::Manage,Call{args,warning:Some(format!("Remove {} across mcpc? Removing sessions stops bridges. Removing profiles deletes saved sign-ins. This cannot be undone.",what.to_lowercase())),input:None});
        }));
    }
    body = body.child(buttons);
    if !s.manage_result.is_empty() {
        body = body.child(title(p, "Last update")).child(code(
            p,
            "update",
            &s.manage_result,
            190.,
            true,
            true,
        ));
    }
    body
}

#[cfg(target_os = "macos")]
fn updates(p: Paint, updater: &crate::updater::Updater, body: El) -> El {
    use crate::updater::Updater;
    let checks = updater.checks_automatically();
    let installed = format!("mcpui {} is installed.", Updater::version());
    body.child(
        row()
            .center_y()
            .child(title(p, "Updates"))
            .child(spacer())
            .child(
                Button::new("Check now")
                    .key("check-updates")
                    .disabled(!updater.can_check())
                    .on_press(State::check_for_updates)
                    .build(p),
            ),
    )
    .child(caption(
        p,
        match updater.pending_version() {
            Some(version) => format!("{installed} Version {version} is ready."),
            None => installed,
        },
    ))
    .child(switch(
        p,
        "Check for updates automatically",
        checks,
        |s, on| {
            if let Some(u) = &s.updater {
                u.set_checks_automatically(on);
            }
        },
    ))
    .child(
        SettingsRow::new("install-updates", "Install updates automatically")
            .description("Download updates in the background and install them when mcpui quits.")
            .disabled(!checks)
            .switch(updater.installs_automatically(), |s: &mut State, on| {
                if let Some(u) = &s.updater {
                    u.set_installs_automatically(on);
                }
            })
            .build(p),
    )
}
