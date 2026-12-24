use crate::{
    bridge::{self, Reply},
    connect::{Connection, TempConfig},
    request::*,
    watch::Watch,
};
use anomaly_rune_ui::{PaletteState, PickerState, SidebarState, Toast, ToastHost};
use rune::{TextEdit, Tx, Waker};
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Welcome,
    Work,
    Connect,
    Login,
    Manage,
}

#[derive(Default, Clone)]
pub struct Output {
    pub json: String,
    pub content: String,
    pub diagnostic: String,
    pub elapsed: u128,
    pub error: Option<String>,
    pub command: String,
}

impl Output {
    pub fn new(reply: Reply, elapsed: u128, command: String) -> Self {
        let data = &reply.data;
        let mut content = String::new();
        if let Some(structured) = data.get("structuredContent") {
            content = pretty(structured);
        } else if let Some(parts) = ["content", "contents", "messages"]
            .iter()
            .find_map(|key| data[key].as_array())
        {
            for part in parts {
                let part = part.get("content").unwrap_or(part);
                if !content.is_empty() {
                    content.push_str("\n\n");
                }
                if let Some(t) = part["text"].as_str() {
                    content.push_str(t);
                } else {
                    content.push_str(&pretty(part));
                }
            }
        }
        Self {
            json: pretty(data),
            content,
            diagnostic: reply.stderr,
            error: reply.error,
            elapsed,
            command,
        }
    }
    pub fn bytes(&self) -> usize {
        self.json.len() + self.content.len() + self.diagnostic.len() + self.command.len()
    }
}

#[derive(Clone)]
pub struct Record {
    pub item: Item,
    pub draft: Draft,
    pub output: Arc<Output>,
    pub session: String,
    pub group: Group,
}

pub enum Job {
    Inventory,
    List(Group),
    Run,
    Connect,
    Login,
    Manage,
}

pub struct Pending {
    pub job: Job,
    pub call: Call,
}

enum ResultData {
    Reply(Reply),
    Output(Arc<Output>),
}

enum Progress {
    Started,
    Waiting(f64),
    Visible,
}

struct Running {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<ResultData>,
    handle: thread::JoinHandle<()>,
    job: Job,
    progress: Progress,
    record: Option<Record>,
}

#[derive(Default)]
pub struct State {
    pub screen: Screen,
    pub sidebar: SidebarState,
    pub dark: Option<bool>,
    pub sessions: Vec<Value>,
    pub profiles: Vec<Value>,
    pub session: String,
    pub group: Group,
    pub catalog: HashMap<Group, Vec<Item>>,
    pub filter: TextEdit,
    pub filtered: Vec<usize>,
    pub selected: Option<usize>,
    pub draft: Draft,
    pub output: Option<Arc<Output>>,
    pub editor: crate::ui::JsonEditor,
    pub output_tab: usize,
    pub request_tab: usize,
    pub history: VecDeque<Record>,
    pub connection: Connection,
    pub manage_result: String,
    pub error: Option<String>,
    pub confirm: Option<Pending>,
    pub palette: PaletteState,
    pub toasts: ToastHost,
    pub picker: PickerState,
    pub actions: anomaly_rune_ui::MenuState,
    pub response_page: usize,
    pub split: f32,
    pub drag_start: f32,
    pub follow: bool,
    pub loaded: bool,
    #[cfg(target_os = "macos")]
    pub updater: Option<crate::updater::Updater>,
    pub wrap: bool,
    pub expanded: bool,
    pub offline: bool,
    pub watch: Watch,
    running: Option<Running>,
    wake: Option<Waker>,
    drafts: HashMap<(Group, usize), Draft>,
    next_logs: f64,
    file_result: Option<mpsc::Receiver<Result<Option<String>, String>>>,
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = self.running.take() {
            job.cancel.store(true, Ordering::Release);
            let _ = job.handle.join();
        }
    }
}

impl State {
    pub fn setup(&mut self, wake: Waker) {
        #[cfg(target_os = "macos")]
        if !self.offline {
            self.updater = crate::updater::Updater::start(wake.clone());
        }
        self.wake = Some(wake);
        if self.offline {
            return;
        }
        self.wrap = true;
        self.sidebar.set_width(214.);
        self.inventory();
    }
    #[cfg(target_os = "macos")]
    pub fn check_for_updates(&mut self) {
        if let Some(updater) = &self.updater {
            updater.check();
        }
    }
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }
    pub fn show_progress(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| matches!(r.progress, Progress::Visible))
    }
    pub fn busy_label(&self) -> &'static str {
        match self.running.as_ref().map(|j| &j.job) {
            Some(Job::Run) => "Running request…",
            Some(Job::Connect) => "Connecting…",
            Some(Job::Login) => "Signing in…",
            Some(Job::Manage) => "Updating…",
            _ => "Loading…",
        }
    }
    pub fn stop(&mut self) {
        self.follow = false;
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Release);
        }
    }
    pub fn inventory(&mut self) {
        self.start(Job::Inventory, Call::default());
    }

    pub fn transfer(&mut self, path: std::path::PathBuf, save: Option<String>) {
        use std::io::{Read, Write};
        let Some(wake) = self.wake.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.file_result = Some(rx);
        std::thread::spawn(move || {
            let result = (|| -> std::io::Result<Option<String>> {
                if let Some(content) = save {
                    let mut options = std::fs::OpenOptions::new();
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt;
                        options.mode(0o600);
                    }
                    let mut file = options.create(true).write(true).truncate(true).open(path)?;
                    file.write_all(content.as_bytes())?;
                    file.flush()?;
                    return Ok(None);
                }
                let mut source = String::new();
                const MAX: u64 = 1024 * 1024;
                std::fs::File::open(path)?
                    .take(MAX + 1)
                    .read_to_string(&mut source)?;
                if source.len() as u64 > MAX {
                    return Err(std::io::Error::other(
                        "Choose an arguments file smaller than 1 MiB.",
                    ));
                }
                let value: Value = serde_json::from_str(&source)?;
                if !value.is_object() {
                    return Err(std::io::Error::other("Arguments must be a JSON object."));
                }
                Ok(Some(pretty(&value)))
            })()
            .map_err(|e| e.to_string());
            if tx.send(result).is_ok() {
                wake();
            }
        });
    }

    pub fn start(&mut self, job: Job, call: Call) {
        if self.busy() || self.offline {
            return;
        }
        self.error = None;
        if call.warning.is_some() {
            self.confirm = Some(Pending { job, call });
            return;
        }
        let Some(wake) = self.wake.clone() else {
            return;
        };
        let record = if matches!(job, Job::Run) {
            let group = if self.group == Group::History {
                self.history[self.selected.unwrap()].group
            } else {
                self.group
            };
            self.item().map(|item| Record {
                item: item.clone(),
                session: self.session.clone(),
                group,
                draft: self.draft.clone(),
                output: Arc::default(),
            })
        } else {
            None
        };
        self.watch.discard();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let (tx, rx) = mpsc::channel();
        let is_run = matches!(job, Job::Run);
        let connect = matches!(job, Job::Connect);
        let headers = if connect && self.connection.mode == 0 {
            self.connection.headers.text.clone()
        } else {
            String::new()
        };
        let handle = thread::spawn(move || {
            let start = Instant::now();
            let mut call = call;
            let reply = if connect {
                match TempConfig::prepare(&mut call.args, &headers) {
                    Ok(_guard) => bridge::run(&call.args, None, &signal),
                    Err(e) => Reply {
                        data: Value::Null,
                        error: Some(e.to_string()),
                        stderr: String::new(),
                    },
                }
            } else {
                bridge::run(&call.args, call.input.as_deref(), &signal)
            };
            let result = if is_run {
                ResultData::Output(Arc::new(Output::new(
                    reply,
                    start.elapsed().as_millis(),
                    call.command_line(),
                )))
            } else {
                ResultData::Reply(reply)
            };
            if tx.send(result).is_ok() {
                wake();
            }
        });
        self.running = Some(Running {
            cancel,
            rx,
            handle,
            job,
            progress: Progress::Started,
            record,
        });
    }
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = self.toasts.tick(now, tx);
        #[cfg(target_os = "macos")]
        if self.updater.as_ref().is_some_and(|u| u.take_changed()) {
            changed = true;
        }
        if let Some(rx) = &self.file_result
            && let Ok(result) = rx.try_recv()
        {
            self.file_result = None;
            changed = true;
            match result {
                Err(e) => self.error = Some(e),
                Ok(None) => {
                    self.toasts.push(Toast::success("Saved to disk"), tx);
                }
                Ok(Some(body)) => {
                    self.editor = Default::default();
                    self.draft.raw = true;
                    self.draft.body = TextEdit::new(body);
                    self.request_tab = 0;
                    self.error = None;
                }
            }
        }
        if let Some(running) = &self.running {
            match running.rx.try_recv() {
                Ok(result) => {
                    let job = self.running.take().unwrap();
                    let listed = matches!(job.job, Job::Inventory);
                    self.finish(job, result, tx);
                    changed = true;
                    if self.follow {
                        self.next_logs = now + 1.5;
                        tx.wake_after(Duration::from_millis(1500));
                    } else if !listed {
                        // mcpc restarts a dropped bridge to serve a request.
                        self.watch.check_now();
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.running = None;
                    self.error = Some("The mcpc worker stopped unexpectedly.".into());
                    self.follow = false;
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if self.follow && !self.busy() && now >= self.next_logs {
            self.submit();
            changed = true;
        }
        // A request may be restarting its own bridge. Listing sessions then could
        // make mcpc start a second one. Poll again after an answer to schedule the
        // next check, since an idle app has no other frame to do it.
        while !self.busy()
            && !self.offline
            && let Some(wake) = &self.wake
            && let Some(data) = self.watch.poll(now, wake, tx)
        {
            changed |= self.apply_inventory(data, false);
        }
        // Arm the delay after any follow-up job starts. Fast reads should never
        // flash the progress label, even when logs refresh automatically.
        if let Some(job) = &mut self.running {
            match job.progress {
                Progress::Started => {
                    let due = now + 0.15;
                    job.progress = Progress::Waiting(due);
                    tx.wake_at(due);
                }
                Progress::Waiting(due) if now >= due => {
                    job.progress = Progress::Visible;
                    changed = true;
                }
                _ => (),
            }
        }
        changed
    }
    fn finish(&mut self, job: Running, result: ResultData, tx: &mut Tx) {
        match result {
            ResultData::Output(output) => {
                let Some(mut record) = job.record else {
                    return;
                };
                record.output = output.clone();
                if output.error.is_some() {
                    self.follow = false;
                }
                if !self.follow
                    || !self
                        .history
                        .front()
                        .is_some_and(|r| r.output.command == output.command)
                {
                    self.history.push_front(record);
                } else {
                    self.history[0] = record;
                }
                while self.history.len() > 40
                    || (self.history.len() > 1
                        && self.history.iter().map(|r| r.output.bytes()).sum::<usize>()
                            > 16 * 1024 * 1024)
                {
                    self.history.pop_back();
                }
                self.output = Some(output);
                self.response_page = 0;
                if self.group == Group::History {
                    self.filter = TextEdit::default();
                    self.reindex();
                    self.selected = Some(0);
                }
                if !self.follow {
                    self.output_tab = 0;
                }
            }
            ResultData::Reply(reply) => {
                if matches!(job.job, Job::Inventory) {
                    self.loaded = true;
                }
                if let Some(error) = reply.error {
                    self.error = Some(error);
                    if matches!(job.job, Job::Connect) && reply.data.is_array() {
                        self.manage_result = pretty(&reply.data);
                        self.screen = Screen::Manage;
                        self.toasts.push(
                            Toast::warning("Some servers failed to connect")
                                .description("See Last update for details."),
                            tx,
                        );
                        self.inventory();
                    }
                    return;
                }
                let mut data = reply.data;
                match job.job {
                    Job::Inventory => {
                        if !self.apply_inventory(data, true) {
                            self.error = Some(
                                "Unexpected mcpc output. Install @apify/mcpc 0.8.0 or newer."
                                    .into(),
                            );
                        }
                    }
                    Job::List(group) => {
                        let list = if group == Group::Tasks && data.is_object() {
                            data["tasks"].take()
                        } else {
                            data
                        };
                        let Value::Array(items) = list else {
                            self.error = Some("Expected a list from mcpc.".into());
                            return;
                        };
                        self.catalog.insert(
                            group,
                            items
                                .into_iter()
                                .filter_map(|item| Item::from_list(group, item))
                                .collect(),
                        );
                        self.reindex();
                        if !self.filtered.is_empty() {
                            self.select(self.filtered[0]);
                        }
                    }
                    Job::Connect => {
                        let name = data.as_array().and_then(|entries| {
                            entries.iter().find_map(|v| {
                                v["_mcpc"]["sessionName"].as_str().filter(|_| {
                                    matches!(string(&v["_mcpc"]["status"]), "active" | "created")
                                })
                            })
                        });
                        self.manage_result = pretty(&data);
                        if let Some(name) = name {
                            self.reset_session(name.into());
                            self.connection = Connection::default();
                            self.screen = Screen::Work;
                            self.toasts
                                .push(Toast::success(format!("Connected to {name}")), tx);
                        } else {
                            self.screen = Screen::Manage;
                            self.toasts.push(Toast::new("No sessions connected"), tx);
                        }
                        self.inventory();
                    }
                    Job::Login => {
                        self.screen = Screen::Connect;
                        self.connection.anonymous = false;
                        self.toasts
                            .push(Toast::success("Profile saved by mcpc"), tx);
                        self.inventory();
                    }
                    Job::Manage => {
                        self.manage_result = pretty(&data);
                        self.catalog.clear();
                        self.drafts.clear();
                        self.clear_selection();
                        self.inventory();
                    }
                    Job::Run => unreachable!(),
                }
            }
        }
    }

    /// Takes a session list from mcpc, or returns false if `data` is not one.
    /// A background list (`requested` false) leaves the open request alone unless
    /// its session is gone.
    fn apply_inventory(&mut self, mut data: Value, requested: bool) -> bool {
        let Value::Array(sessions) = data["sessions"].take() else {
            return false;
        };
        let was_live = self.is_live();
        self.watch.observe(&sessions);
        self.sessions = sessions;
        self.profiles = data["profiles"].as_array().cloned().unwrap_or_default();
        let before = self.history.len();
        self.history
            .retain(|record| self.sessions.iter().any(|v| v["name"] == record.session));
        let history_changed = self.group == Group::History && before != self.history.len();
        if history_changed {
            self.clear_selection();
        }
        // A list that failed while the server was away can load now.
        let recovered = !was_live
            && self.is_live()
            && self.group.list().is_some()
            && !self.catalog.contains_key(&self.group);
        if self.current().is_none() {
            // A background list may find the same session missing every time.
            if requested || !self.session.is_empty() {
                self.reset_session(String::new());
            }
            if self.screen == Screen::Work {
                self.screen = Screen::Welcome;
            }
        } else if self.screen == Screen::Work
            && self.item().is_none()
            && (requested || history_changed || recovered)
        {
            if self.group == Group::Tools {
                self.group = self.landing_group();
            }
            self.go(self.group);
        }
        true
    }

    fn is_live(&self) -> bool {
        self.current().is_some_and(|v| v["status"] == "live")
    }

    pub fn current(&self) -> Option<&Value> {
        self.sessions.iter().find(|v| v["name"] == self.session)
    }
    fn reset_session(&mut self, name: String) {
        self.session = name;
        self.group = Group::Tools;
        self.catalog.clear();
        self.drafts.clear();
        self.clear_selection();
    }
    pub fn open_session(&mut self, name: String) {
        if self.busy() {
            return;
        }
        if self.session != name {
            self.reset_session(name);
            self.group = self.landing_group();
        }
        self.go(self.group);
    }

    fn landing_group(&self) -> Group {
        let Some(caps) = self.current().and_then(|v| v["capabilities"].as_object()) else {
            return Group::Tools;
        };
        if caps.contains_key("tools") {
            Group::Tools
        } else if caps.contains_key("prompts") {
            Group::Prompts
        } else if caps.contains_key("resources") {
            Group::Resources
        } else {
            Group::Inspect
        }
    }
    pub fn navigate(&mut self, screen: Screen) {
        if self.busy() {
            return;
        }
        if screen == Screen::Work && self.item().is_none() {
            self.go(self.group);
            return;
        }
        self.editor = Default::default();
        self.actions.close();
        self.picker.close();
        self.error = None;
        self.follow = false;
        self.screen = screen;
    }
    pub fn refresh(&mut self) {
        if self.busy() {
            return;
        }
        if self.screen == Screen::Work && self.group == Group::Inspect {
            // The Server list is static. Refresh may repeat a read, never a
            // mutation such as cancelling a task or writing a resource file.
            if matches!(
                self.draft.command,
                "" | "ping" | "logs" | "server-discover" | "grep"
            ) {
                self.submit();
            } else {
                self.inventory();
            }
        } else if self.screen == Screen::Work {
            self.catalog.remove(&self.group);
            self.drafts.retain(|(g, _), _| *g != self.group);
            self.selected = None;
            self.go(self.group);
        } else {
            self.inventory();
        }
    }
    fn remember(&mut self) {
        if self.group != Group::History
            && let Some(i) = self.selected
        {
            self.drafts
                .insert((self.group, i), std::mem::take(&mut self.draft));
        }
    }
    fn clear_selection(&mut self) {
        self.editor = Default::default();
        self.actions.close();
        self.file_result = None;
        self.selected = None;
        self.output = None;
        self.error = None;
        self.filter = TextEdit::default();
        self.filtered.clear();
        self.expanded = false;
        self.follow = false;
        self.picker.close();
    }
    pub fn go(&mut self, group: Group) {
        if self.busy() {
            return;
        }
        self.remember();
        self.clear_selection();
        self.screen = Screen::Work;
        self.group = group;
        if group == Group::Inspect {
            self.catalog
                .entry(group)
                .or_insert_with(|| ACTIONS.iter().copied().map(Item::action).collect());
        }
        if let Some(verb) = group.list()
            && !self.catalog.contains_key(&group)
        {
            self.start(
                Job::List(group),
                Call {
                    args: vec![self.session.clone(), verb.into()],
                    ..Default::default()
                },
            );
        } else {
            self.reindex();
            if let Some(&i) = self.filtered.first() {
                self.select(i);
            }
        }
    }
    pub fn reindex(&mut self) {
        let q = self.filter.text.trim().to_lowercase();
        let count = if self.group == Group::History {
            self.history.len()
        } else {
            self.catalog.get(&self.group).map_or(0, Vec::len)
        };
        self.filtered = (0..count)
            .filter(|&i| {
                self.at(i).is_some_and(|item| item.matches(&q))
                    && (self.group != Group::History || self.history[i].session == self.session)
            })
            .collect();
    }
    pub fn at(&self, index: usize) -> Option<&Item> {
        if self.group == Group::History {
            return self.history.get(index).map(|r| &r.item);
        }
        self.catalog.get(&self.group)?.get(index)
    }
    pub fn item(&self) -> Option<&Item> {
        self.at(self.selected?)
    }
    pub fn select(&mut self, index: usize) {
        if self.busy() || self.at(index).is_none() {
            return;
        }
        self.remember();
        self.editor = Default::default();
        self.actions.close();
        self.file_result = None;
        self.response_page = 0;
        self.selected = Some(index);
        self.draft = if self.group == Group::History {
            self.history[index].draft.clone()
        } else {
            self.drafts
                .remove(&(self.group, index))
                .unwrap_or_else(|| Draft::new(self.item().unwrap()))
        };
        self.request_tab = 0;
        self.error = None;
        self.follow = false;
        self.expanded = false;
        self.output_tab = 0;
        self.picker.close();
        self.output = if self.group == Group::History {
            Some(self.history[index].output.clone())
        } else {
            self.history
                .iter()
                .find(|r| {
                    r.session == self.session
                        && r.group == self.group
                        && r.item.target == self.item().unwrap().target
                        && r.item.name == self.item().unwrap().name
                })
                .map(|r| r.output.clone())
        };
    }
    pub fn inspect(&mut self, index: usize) {
        if self.busy() {
            return;
        }
        self.go(Group::Inspect);
        self.select(index);
    }
    pub fn submit(&mut self) {
        if self.busy() || self.confirm.is_some() {
            return;
        }
        let (job, result) = match self.screen {
            Screen::Work if self.item().is_some() => (Job::Run, self.draft.build(&self.session)),
            Screen::Connect => (Job::Connect, self.connection.build(false)),
            Screen::Login => (Job::Login, self.connection.build(true)),
            _ => return,
        };
        match result {
            Err(e) => {
                self.error = Some(e);
                self.follow = false;
            }
            Ok(mut call) => {
                self.editor = Default::default();
                if self.screen == Screen::Work
                    && self
                        .item()
                        .is_some_and(|i| i.schema["annotations"]["destructiveHint"] == true)
                {
                    call.warning=Some("The server marks this tool as destructive. Review its arguments before continuing.".into());
                }
                self.start(job, call);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_targets_stay_put_while_a_request_is_pending() {
        let mut rt = crate::app()
            .init(|| {
                let mut s = State::default();
                s.offline = true;
                s.session = "@lab".into();
                s.sessions
                    .push(serde_json::json!({"name":"@lab","status":"live"}));
                s.catalog.insert(
                    Group::Tools,
                    vec![
                        Item::from_list(
                            Group::Tools,
                            serde_json::json!({"name":"echo","description":"Previous tool"}),
                        )
                        .unwrap(),
                    ],
                );
                s.go(Group::Tools);
                s
            })
            .headless_runtime(crate::MIN, rune::Env::new(true, 1.));
        rt.frame(0.);
        let positions =
            |rt: &rune::Runtime<State>| ["ping", "logs", "refresh"].map(|key| rt.find(key));
        let idle = positions(&rt);
        let (x, y) = idle[0].unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        assert_eq!(rt.state.draft.command, "ping");
        assert!(
            !rt.elements()
                .iter()
                .any(|e| e.exiting && e.text.as_deref() == Some("Previous tool"))
        );

        // Keep the job pending across frames without launching a real CLI.
        let (_sender, rx) = mpsc::channel();
        rt.update(move |s, _| {
            s.running = Some(Running {
                cancel: Arc::default(),
                rx,
                handle: thread::spawn(|| ()),
                job: Job::Run,
                record: None,
                progress: Progress::Started,
            });
        });
        for frame in 0..20 {
            rt.frame(1. / 60.);
            assert_eq!(positions(&rt), idle);
            if frame < 8 {
                assert!(rt.find("Stop").is_none());
            }
        }
        let (x, y) = rt.find("Stop").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        assert!(
            rt.state
                .running
                .as_ref()
                .unwrap()
                .cancel
                .load(Ordering::Acquire)
        );
        rt.update(|s, _| s.running = None);
        rt.frame(1. / 60.);
        assert_eq!(positions(&rt), idle);
        assert!(
            !rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some("Stop"))
        );
    }

    #[test]
    fn background_checks_update_status_without_touching_the_open_request() {
        let list = |status: &str| serde_json::json!({"sessions":[{"name":"@lab","status":status}]});
        let mut s = State::default();
        s.session = "@lab".into();
        s.screen = Screen::Work;
        assert!(s.apply_inventory(list("reconnecting"), false));
        s.catalog.insert(
            Group::Tools,
            vec![Item::from_list(Group::Tools, serde_json::json!({"name":"echo"})).unwrap()],
        );
        s.go(Group::Tools);
        s.draft.body = TextEdit::new("typed");
        s.error = Some("shown".into());
        s.filter = TextEdit::new("no match");
        assert!(s.apply_inventory(list("live"), false));
        assert_eq!(s.current().unwrap()["status"], "live");
        assert_eq!(s.draft.body.text, "typed");
        assert_eq!(s.filter.text, "no match");
        assert_eq!(s.error.as_deref(), Some("shown"));

        // Without a loaded list, coming back retries it and clears the old error.
        s.apply_inventory(list("crashed"), false);
        s.catalog.clear();
        s.selected = None;
        s.apply_inventory(list("reconnecting"), false);
        assert_eq!(s.error.as_deref(), Some("shown"));
        s.apply_inventory(list("live"), false);
        assert!(s.error.is_none());

        s.apply_inventory(serde_json::json!({"sessions":[]}), false);
        assert!(s.session.is_empty());
        assert!(s.screen == Screen::Welcome);
        s.error = Some("shown".into());
        s.apply_inventory(serde_json::json!({"sessions":[]}), false);
        assert_eq!(s.error.as_deref(), Some("shown"));
    }

    #[test]
    fn focusing_the_window_checks_sessions() {
        let mut rt = crate::app()
            .init(|| {
                let mut s = State::default();
                s.offline = true;
                s
            })
            .headless_runtime(crate::MIN, rune::Env::new(true, 1.));
        rt.frame(0.);
        rt.window_focus(false);
        rt.frame(1. / 60.);
        assert_eq!(rt.state.watch.due(), None);
        rt.window_focus(true);
        rt.frame(1. / 60.);
        assert_eq!(rt.state.watch.due(), Some(0.));
    }

    #[test]
    fn an_answered_check_schedules_the_next_one_without_another_frame() {
        let mut s = State::default();
        s.wake = Some(Arc::new(|| ()));
        for (status, due) in [("live", 115.), ("reconnecting", 100.5)] {
            s.watch
                .answer(serde_json::json!({"sessions":[{"name":"@lab","status":status}]}));
            assert!(s.poll(100., &mut Tx::default()));
            assert_eq!(s.watch.due(), Some(due));
        }
    }

    #[test]
    fn refresh_keeps_the_current_server_action_and_log_filters() {
        let mut s = State::default();
        s.session = "@lab".into();
        s.inspect(4);
        s.draft.target = TextEdit::new("37");
        s.draft.extra = TextEdit::new("15m");
        s.refresh();
        assert_eq!(s.draft.command, "logs");
        assert_eq!(
            s.draft.build(&s.session).unwrap().args,
            ["@lab", "logs", "-n", "37", "--since=15m"]
        );
    }

    #[test]
    #[ignore = "requires mcpc and Node.js; creates an isolated local session"]
    fn lab_round_trip() {
        // Isolate mcpc itself, including the detached bridge and its log files.
        // Changing the parent test process environment would race other tests.
        if std::env::var_os("MCPUI_TEST_CHILD").is_none() {
            let home = std::env::temp_dir().join(format!("mcpui-smoke-{}", std::process::id()));
            std::fs::create_dir(&home).unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .env("MCPC_HOME_DIR", &home)
                .env("MCPUI_TEST_CHILD", "1")
                .args([
                    "--ignored",
                    "--exact",
                    "state::tests::lab_round_trip",
                    "--nocapture",
                ])
                .status();
            std::fs::remove_dir_all(home).unwrap();
            assert!(result.unwrap().success());
            return;
        }
        let home = std::env::var("MCPC_HOME_DIR").unwrap();
        assert!(
            std::path::Path::new(&home)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("mcpui-smoke-")
        );
        struct CloseLab;
        impl Drop for CloseLab {
            fn drop(&mut self) {
                bridge::run(
                    &["close".into(), "@mcpui-lab".into()],
                    None,
                    &AtomicBool::new(false),
                );
            }
        }
        let (tx, rx) = mpsc::channel();
        let mut state = State::default();
        state.setup(Arc::new(move || {
            let _ = tx.send(());
        }));
        let settle = |s: &mut State| {
            while s.busy() || s.file_result.is_some() || s.watch.checking() {
                rx.recv_timeout(Duration::from_secs(20)).unwrap();
                s.poll(0., &mut Tx::default());
                assert!(s.error.is_none(), "{:?}", s.error);
            }
        };
        settle(&mut state);
        assert!(state.sessions.is_empty());
        let _guard = CloseLab;
        state.start(Job::Connect, Call::default());
        settle(&mut state);
        assert_eq!(state.session, "@mcpui-lab");
        assert_eq!(state.filtered.len(), 4);
        // A finished request replaces a stale status without a refresh.
        state.sessions[0]["status"] = "reconnecting".into();
        state.submit();
        settle(&mut state);
        assert!(state.output.as_ref().unwrap().content.contains("69.8"));
        assert_eq!(state.current().unwrap()["status"], "live");
        let file = std::path::Path::new(&home).join("arguments.json");
        state.transfer(file.clone(), Some(r#"{"value":32,"unit":"F"}"#.into()));
        settle(&mut state);
        state.transfer(file, None);
        settle(&mut state);
        state.submit();
        settle(&mut state);
        assert_eq!(
            state.output.as_ref().unwrap().content,
            pretty(&serde_json::json!({"value":0,"unit":"C"}))
        );
        state.select(1);
        let metadata = serde_json::json!({"filter":{"names":["a","b"],"active":true},"limit":42});
        state
            .draft
            .fields
            .iter_mut()
            .find(|f| f.name == "metadata")
            .unwrap()
            .value = TextEdit::new(pretty(&metadata));
        state.submit();
        settle(&mut state);
        let reply: Value = serde_json::from_str(&state.output.as_ref().unwrap().json).unwrap();
        assert_eq!(reply["structuredContent"]["metadata"], metadata);
        state.select(3);
        state.submit();
        settle(&mut state);
        assert!(state.output.as_ref().unwrap().error.is_some());
        state.go(Group::Prompts);
        settle(&mut state);
        state.draft.fields[0].value = TextEdit::new("Ada");
        state.submit();
        settle(&mut state);
        assert_eq!(state.output.as_ref().unwrap().content, "Hello, Ada!");
        state.go(Group::Resources);
        settle(&mut state);
        state.submit();
        settle(&mut state);
        assert!(
            state
                .output
                .as_ref()
                .unwrap()
                .content
                .starts_with("Topic: start")
        );
        state.go(Group::History);
        state.select(1);
        state.submit();
        settle(&mut state);
        assert_eq!(state.item().unwrap().name, "greet");
        assert_eq!(state.output.as_ref().unwrap().content, "Hello, Ada!");
        state.inspect(1);
        state.submit();
        settle(&mut state);
        assert!(state.output.as_ref().unwrap().error.is_none());
        state.inspect(4);
        state.draft.target = TextEdit::new("10");
        state.refresh();
        settle(&mut state);
        let logs = state.output.as_ref().unwrap();
        assert!(logs.error.is_none());
        let records: Vec<Value> = serde_json::from_str(&logs.json).unwrap();
        assert!(records.len() <= 10);
        state.inspect(3);
        state.draft.global = true;
        state.draft.target = TextEdit::new("temperature");
        state.submit();
        settle(&mut state);
        assert!(
            state
                .output
                .as_ref()
                .unwrap()
                .json
                .contains("convert_temperature")
        );
        state.inspect(15);
        state.draft.target = TextEdit::new("greet");
        state.draft.body = TextEdit::new(r#"{"name":"A"}"#);
        state.submit();
        settle(&mut state);
        assert!(state.output.as_ref().unwrap().json.contains("Ada"));
    }
}
