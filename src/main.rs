#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod bridge;
mod completion;
mod connect;
mod request;
#[cfg(debug_assertions)]
mod scenes;
mod state;
mod ui;
#[cfg(target_os = "macos")]
mod updater;
mod watch;

use rune::{App, AppSpec, Chrome, Key, KeyEvent, Tx, WindowOptions};
use state::{Screen, State};

const MIN: (f32, f32) = (860., 580.);

fn shortcut(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.confirm.is_some() || ev.mods.alt {
        return false;
    }
    if ev.is_command('k') {
        s.palette.toggle();
        tx.instant();
        return true;
    }
    if s.palette.is_open() {
        return false;
    }
    if ev.key == Key::Escape && s.editor.collapse(tx) {
        return true;
    }
    if ev.is_command('n') {
        s.navigate(Screen::Connect);
    } else if ev.is_command('b') {
        s.sidebar.toggle();
    } else if ev.is_command('r') {
        s.refresh();
    } else if ev.is_command('f') && s.screen == Screen::Work {
        tx.focus_in("filter", "input", false);
    } else if ev.key == Key::Enter && ev.mods.primary() {
        s.submit();
    } else if let Key::Command(c @ '1'..='8') = ev.key
        && !s.session.is_empty()
    {
        s.go(request::Group::ALL[c as usize - '1' as usize]);
    } else {
        return false;
    }
    true
}

fn app() -> App<State> {
    let spec = AppSpec {
        min_size: Some(MIN),
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        setup: Some(State::setup),
        poll: Some(State::poll),
        #[cfg(debug_assertions)]
        scenes: scenes::SCENES,
        ..AppSpec::new("mcpui", (1240., 800.), State::default, ui::view)
    };
    let app = App::new(spec)
        .on_key_capture(shortcut)
        .window_options(WindowOptions::default().min_size(MIN).resizable(true));
    #[cfg(target_os = "macos")]
    let app = if updater::Updater::configured() {
        app.menu_item(
            rune::MenuItem::new("Check for Updates…", |s: &mut State, _| {
                s.check_for_updates()
            })
            .id("check-for-updates"),
        )
    } else {
        app
    };
    if cfg!(target_os = "macos") {
        app.chrome(Chrome {
            full_size_content: true,
            traffic_lights: Some((23., 23.)),
            drag_regions: true,
        })
    } else {
        app
    }
}
fn main() {
    app().run();
}
