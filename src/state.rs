use crate::{
    bridge::{self, Reply},
    connect::{Connection, Lab},
    request::*,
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

struct Running {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<ResultData>,
    handle: thread::JoinHandle<()>,
    job: Job,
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
    pub copy: rune_kit::CopyButtonState,
    pub split: f32,
    pub drag_start: f32,
    pub follow: bool,
    pub loaded: bool,
    pub wrap: bool,
    pub expanded: bool,
    pub offline: bool,
    running: Option<Running>,
    wake: Option<Waker>,
    drafts: HashMap<(Group, usize), Draft>,
    next_logs: f64,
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
        self.wake = Some(wake);
        if self.offline {
            return;
        }
        self.wrap = true;
        self.sidebar.set_width(214.);
        self.inventory();
    }
    pub fn busy(&self) -> bool {
        self.running.is_some()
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
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let (tx, rx) = mpsc::channel();
        let is_run = matches!(job, Job::Run);
        let lab = matches!(job, Job::Connect) && call.args.is_empty();
        let handle = thread::spawn(move || {
            let start = Instant::now();
            let reply = if lab {
                match Lab::create() {
                    Ok((_guard, config)) => bridge::run(&config.args, None, &signal),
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
            record,
        });
    }
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = self.toasts.tick(now, tx) | self.copy.poll(now);
        if let Some(result) = self.running.as_ref().map(|job| job.rx.try_recv()) {
            match result {
                Ok(result) => {
                    let job = self.running.take().unwrap();
                    self.finish(job, result, tx);
                    changed = true;
                    if self.follow {
                        self.next_logs = now + 1.5;
                        tx.wake_after(Duration::from_millis(1500));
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
                    }
                    return;
                }
                let mut data = reply.data;
                match job.job {
                    Job::Inventory => {
                        let Some(sessions) = data["sessions"].as_array() else {
                            self.error = Some(
                                "Unexpected mcpc output. Install @apify/mcpc 0.8.0 or newer."
                                    .into(),
                            );
                            return;
                        };
                        self.sessions = sessions.clone();
                        self.profiles = data["profiles"].as_array().cloned().unwrap_or_default();
                        if self.current().is_none() {
                            self.reset_session(String::new());
                            if self.screen == Screen::Work {
                                self.screen = Screen::Welcome;
                            }
                        } else if self.screen == Screen::Work {
                            self.go(self.group);
                        }
                    }
                    Job::List(group) => {
                        let list = if group == Group::Tasks {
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
        }
        self.go(self.group);
    }
    pub fn navigate(&mut self, screen: Screen) {
        if self.busy() {
            return;
        }
        if screen == Screen::Work && self.item().is_none() {
            self.go(self.group);
            return;
        }
        self.error = None;
        self.follow = false;
        self.screen = screen;
    }
    pub fn refresh(&mut self) {
        if self.busy() {
            return;
        }
        if self.screen == Screen::Work {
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
