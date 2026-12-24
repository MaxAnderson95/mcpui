use crate::{bridge, request::string};
use rune::{Tx, Waker};
use serde_json::Value;
use std::{
    sync::{atomic::AtomicBool, mpsc},
    thread,
};

const MIN: f64 = 0.5;
const MAX: f64 = 15.;
/// Long enough for a restarted bridge to connect to most servers.
const RESTART: f64 = 1.;

/// Keeps session statuses current by listing mcpc sessions in the background.
///
/// Listing also makes mcpc restart dropped bridges, at most once every ten
/// seconds per session, and the list that starts a restart reports the session
/// as reconnecting. Only a later list can show the outcome, so checks follow a
/// drop quickly and back off to `MAX`, which is also the pace for healthy sessions.
/// Each later restart gets one extra check, so a recovery never waits out the backoff.
pub struct Watch {
    delay: f64,
    due: Option<f64>,
    pending: Option<mpsc::Receiver<bridge::Reply>>,
    restarted: bool,
    /// Name and last connection attempt of each session that may still recover.
    unsettled: Vec<(String, String)>,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            delay: MIN,
            due: None,
            pending: None,
            restarted: false,
            unsettled: Vec::new(),
        }
    }
}

impl Watch {
    /// Makes the next `poll` check, and restarts the backoff.
    pub fn check_now(&mut self) {
        self.delay = MIN;
        self.due = Some(0.);
    }

    /// Ignores a check in flight, whose answer may predate a command that is
    /// about to run. The check itself continues: it may be restarting a bridge.
    pub fn discard(&mut self) {
        self.pending = None;
    }

    /// Paces the next check from the latest session list.
    pub fn observe(&mut self, sessions: &[Value]) {
        // mcpc needs a person to restart an expired session or fix a sign-in.
        let unsettled: Vec<_> = sessions
            .iter()
            .filter(|v| !matches!(string(&v["status"]), "live" | "expired" | "unauthorized"))
            .map(|v| {
                let attempt = string(&v["lastConnectionAttemptAt"]);
                (string(&v["name"]).to_owned(), attempt.to_owned())
            })
            .collect();
        let known = |name: &String| self.unsettled.iter().any(|(n, _)| n == name);
        self.restarted = false;
        if unsettled.is_empty() {
            self.delay = MAX;
        } else if !unsettled.iter().all(|(name, _)| known(name)) {
            self.delay = MIN;
        } else {
            self.restarted = unsettled.iter().any(|v| !self.unsettled.contains(v));
        }
        self.unsettled = unsettled;
        self.due = None;
    }

    /// Starts a check when one is due and returns mcpc's answer once it arrives.
    /// Call again after `observe` to schedule the next check.
    pub fn poll(&mut self, now: f64, wake: &Waker, tx: &mut Tx) -> Option<Value> {
        if let Some(rx) = &self.pending {
            let reply = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                reply => reply.ok(),
            };
            self.pending = None;
            if let Some(reply) = reply
                && reply.error.is_none()
            {
                return Some(reply.data);
            }
        }
        if self.is_due(now, tx) {
            let (send, rx) = mpsc::channel();
            let wake = wake.clone();
            self.pending = Some(rx);
            thread::spawn(move || {
                let reply = bridge::run(&[], None, &AtomicBool::new(false));
                if send.send(reply).is_ok() {
                    wake();
                }
            });
        }
        None
    }

    fn is_due(&mut self, now: f64, tx: &mut Tx) -> bool {
        let delay = if self.restarted {
            self.delay.min(RESTART)
        } else {
            self.delay
        };
        let due = *self.due.get_or_insert_with(|| {
            tx.wake_at(now + delay);
            now + delay
        });
        if now < due {
            return false;
        }
        self.due = None;
        if !std::mem::take(&mut self.restarted) {
            self.delay = (delay * 2.).min(MAX);
        }
        true
    }

    #[cfg(test)]
    pub fn checking(&self) -> bool {
        self.pending.is_some()
    }

    #[cfg(test)]
    pub fn due(&self) -> Option<f64> {
        self.due
    }

    #[cfg(test)]
    pub fn answer(&mut self, data: Value) {
        let (tx, rx) = mpsc::channel();
        tx.send(bridge::Reply {
            data,
            stderr: String::new(),
            error: None,
        })
        .unwrap();
        self.pending = Some(rx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sessions(statuses: &[&str]) -> Vec<Value> {
        statuses
            .iter()
            .enumerate()
            .map(|(i, status)| json!({"name": format!("@{i}"), "status": status}))
            .collect()
    }

    /// Seconds until the next check, starting it as `poll` would.
    fn wait(watch: &mut Watch) -> f64 {
        let mut tx = Tx::default();
        assert!(!watch.is_due(100., &mut tx));
        let due = watch.due.unwrap();
        assert!(!watch.is_due(due - 0.01, &mut tx));
        assert!(watch.is_due(due, &mut tx));
        due - 100.
    }

    #[test]
    fn backs_off_to_a_cap_while_a_session_stays_down() {
        let mut watch = Watch::default();
        let waits: Vec<_> = (0..8)
            .map(|_| {
                watch.observe(&sessions(&["live", "reconnecting"]));
                wait(&mut watch)
            })
            .collect();
        assert_eq!(waits, [0.5, 1., 2., 4., 8., 15., 15., 15.]);

        // A second drop gets quick checks even though the first is still down.
        watch.observe(&sessions(&["crashed", "reconnecting"]));
        assert_eq!(wait(&mut watch), 0.5);
        watch.observe(&sessions(&["live", "expired"]));
        assert_eq!(wait(&mut watch), 15.);
        watch.observe(&sessions(&["disconnected", "expired"]));
        assert_eq!(wait(&mut watch), 0.5);
    }

    #[test]
    fn each_restart_gets_one_quick_check_without_resetting_the_backoff() {
        let mut watch = Watch::default();
        let mut wait_after = |attempt: &str| {
            watch.observe(&[json!({
                "name": "@lab",
                "status": "reconnecting",
                "lastConnectionAttemptAt": attempt,
            })]);
            wait(&mut watch)
        };
        for expected in [0.5, 1., 2., 4., 8., 15.] {
            assert_eq!(wait_after("first"), expected);
        }
        assert_eq!(wait_after("second"), 1.);
        assert_eq!(wait_after("second"), 15.);
        assert_eq!(wait_after("third"), 1.);
        assert_eq!(wait_after("third"), 15.);
    }

    #[test]
    fn failed_checks_back_off_and_a_request_checks_at_once() {
        let mut watch = Watch::default();
        let waits: Vec<_> = (0..7).map(|_| wait(&mut watch)).collect();
        assert_eq!(waits, [0.5, 1., 2., 4., 8., 15., 15.]);
        watch.check_now();
        assert!(watch.is_due(100., &mut Tx::default()));
        assert_eq!(wait(&mut watch), 1.);
    }
}
