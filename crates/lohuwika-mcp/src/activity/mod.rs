// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Live activity stream and log (LoHuWiKa#026): what happens in KiCad, for the human
//! (`lohuwika-mcp watch`, owner token) and, only with `--share-activity`, for the AI (MCP
//! tools `activity_subscribe`, `activity_read`, level `read`). Event source: polling of
//! the PCB ([`poll`]). Optional day log ([`log`], `--log-activity`). Spec:
//! `docs/api/mcp.md`, section "Activity".

pub mod bus;
pub mod event;
pub mod kicad_pcb;
pub mod log;
pub mod poll;
pub mod watch;

use crate::control::{Commands, StreamBody, StreamOut};
use crate::error::McpError;
use crate::kicad::KicadClient;
use crate::lock;
use crate::server::Log;
use crate::tools::{Kind, Level, Param, Tool};
use bus::{Bus, Entry, CLIENT_BUFFER};
use poll::{Sink, Snapshot, Source};
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Answer of the AI tools while sharing is off.
pub const SHARE_OFF: &str = "activity sharing is off; start with --share-activity";
/// Answer of `activity_read` with `date` while the log is off.
pub const LOG_OFF: &str = "activity log is off; start with --log-activity";
/// Answer of `activity_read` with `date` before KiCad named the project.
pub const NO_LOG_FOLDER: &str = "activity log folder not known yet: open the board in KiCad";
/// Most `watch` streams at once (the control channel has 16 connections).
pub const MAX_WATCHERS: usize = 4;
/// Largest `limit` of `activity_read`.
pub const MAX_LIMIT: u64 = CLIENT_BUFFER as u64;
/// `limit` of `activity_read` when not given.
pub const DEFAULT_LIMIT: u64 = 100;

/// Settings of the activity stream.
#[derive(Clone)]
pub struct Config {
    /// `--share-activity`: the AI may read events.
    pub share: bool,
    /// `--log-activity`: write the day log.
    pub log: bool,
    /// KiCad to poll.
    pub kicad: KicadClient,
    /// Server log.
    pub server_log: Log,
    /// Poll interval ([`poll::INTERVAL`]).
    pub interval: Duration,
}

#[derive(Default)]
struct LogState {
    folder: Option<PathBuf>,
    /// Last file announced in the server log.
    file: Option<PathBuf>,
    /// Last warning; repeated only after a successful write.
    warned: Option<String>,
}

/// The activity stream of one server.
pub struct Activity {
    cfg: Config,
    bus: Bus,
    polling: AtomicBool,
    stop: AtomicBool,
    log: Mutex<LogState>,
    watchers: AtomicUsize,
}

impl Activity {
    /// New stream; polling starts with the first consumer ([`Self::ensure_polling`]).
    #[must_use]
    pub fn new(cfg: Config) -> Arc<Self> {
        Arc::new(Self {
            cfg,
            bus: Bus::new(),
            polling: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            log: Mutex::new(LogState::default()),
            watchers: AtomicUsize::new(0),
        })
    }

    /// The bus.
    #[must_use]
    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    /// Lines for the start log: sharing state, and the log state with the privacy note.
    #[must_use]
    pub fn start_lines(&self) -> Vec<String> {
        let mut v = vec![format!(
            "activity sharing with the AI: {}",
            if self.cfg.share {
                "on (--share-activity)"
            } else {
                "off"
            }
        )];
        if self.cfg.log {
            v.push(
                "activity log: ON, recording KiCad activity to \
                 <project>-lohuwika/activity/<date>.jsonl (local files only)"
                    .to_owned(),
            );
        }
        v
    }

    /// Start polling KiCad, once.
    pub fn ensure_polling(self: &Arc<Self>) {
        let src = poll_source(&self.cfg.kicad);
        self.start_with(src);
    }

    /// Start polling `source`, unless polling already runs.
    pub fn start_with(self: &Arc<Self>, mut source: Box<dyn Source>) {
        if self.polling.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            poll::run(source.as_mut(), &*me, &me.stop, me.cfg.interval);
        });
    }

    /// Stop polling (tests, server end).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn write_log(&self, snap: &Snapshot, t_ms: i64, ev: &Value) {
        let mut st = lock(&self.log);
        let folder = snap.project.as_ref().map(|p| log::folder(&p.dir, &p.name));
        st.folder.clone_from(&folder);
        let result = match &folder {
            Some(f) => log::append(f, t_ms, ev),
            None => Err(format!(
                "cannot write activity log for {}: KiCad names no project folder",
                snap.board
            )),
        };
        match result {
            Ok(path) => {
                st.warned = None;
                if st.file.as_ref() != Some(&path) {
                    (self.cfg.server_log)(&format!("activity log file: {}", path.display()));
                    st.file = Some(path);
                }
            }
            Err(w) => {
                if st.warned.as_ref() != Some(&w) {
                    (self.cfg.server_log)(&format!("warning: {w}"));
                    st.warned = Some(w);
                }
            }
        }
    }

    fn share_on(&self) -> Result<(), McpError> {
        if self.cfg.share {
            Ok(())
        } else {
            Err(McpError::activity_off(SHARE_OFF))
        }
    }

    fn subscribe(self: &Arc<Self>) -> Result<Value, McpError> {
        self.share_on()?;
        self.ensure_polling();
        Ok(json!({
            "next": self.bus.next(),
            "buffer": CLIENT_BUFFER,
            "events": poll::SOURCE,
            "poll_ms": self.cfg.interval.as_millis() as u64,
        }))
    }

    fn read(self: &Arc<Self>, args: &Map<String, Value>) -> Result<Value, McpError> {
        self.share_on()?;
        let int = |name: &str, min: u64, max: u64| -> Result<Option<u64>, McpError> {
            match args.get(name) {
                None => Ok(None),
                Some(v) => match v.as_u64().filter(|n| (min..=max).contains(n)) {
                    Some(n) => Ok(Some(n)),
                    None if max == u64::MAX => Err(McpError::invalid_params(format!(
                        "argument '{name}' must be at least {min}"
                    ))),
                    None => Err(McpError::invalid_params(format!(
                        "argument '{name}' must be between {min} and {max}"
                    ))),
                },
            }
        };
        let since = int("since", 0, u64::MAX)?;
        let limit = int("limit", 1, MAX_LIMIT)?.unwrap_or(DEFAULT_LIMIT);
        let limit = usize::try_from(limit).unwrap_or(CLIENT_BUFFER);
        let Some(date) = args.get("date").and_then(Value::as_str) else {
            self.ensure_polling();
            let (entries, next) = self.bus.read(since.unwrap_or(self.bus.oldest()), limit);
            let events: Vec<Value> = entries
                .into_iter()
                .filter_map(|e| match e {
                    Entry::Event(v) => Some(v),
                    Entry::End(_) => None,
                })
                .collect();
            return Ok(json!({"events": events, "next": next, "source": "stream"}));
        };
        if !log::is_date(date) {
            return Err(McpError::invalid_params(
                "argument 'date' must be a date YYYY-MM-DD",
            ));
        }
        if !self.cfg.log {
            return Err(McpError::activity_off(LOG_OFF));
        }
        let folder = lock(&self.log).folder.clone();
        let Some(folder) = folder else {
            return Err(McpError::activity_off(NO_LOG_FOLDER));
        };
        let file = folder.join(format!("{date}.jsonl"));
        let r = log::read(&file, since.unwrap_or(0), limit).map_err(McpError::activity_off)?;
        for w in &r.warnings {
            (self.cfg.server_log)(&format!("warning: {w}"));
        }
        Ok(json!({
            "events": r.events, "next": r.next, "source": "log",
            "file": file.display().to_string(), "warnings": r.warnings,
        }))
    }

    /// MCP tools `activity_subscribe` and `activity_read` (level `read`).
    #[must_use]
    pub fn tools(self: &Arc<Self>) -> Vec<Tool> {
        let (a, b) = (Arc::clone(self), Arc::clone(self));
        vec![
            Tool {
                name: "activity_subscribe",
                description: "Start following what happens in KiCad (PCB only: selection, \
                              add, move, modify, delete; polled every 200 ms, `by` is \
                              unknown). Answers the cursor `next` for activity_read. Needs \
                              the user to start lohuwika-mcp with --share-activity.",
                level: Level::Read,
                needs: &[],
                params: Vec::new(),
                handler: Arc::new(move |_, _| a.subscribe()),
            },
            Tool {
                name: "activity_read",
                description: "Read activity events after the cursor `since` (the `next` of \
                              activity_subscribe or of the last read), at most `limit`. A \
                              client more than 1000 events behind gets a `dropped` event with \
                              the count first. With `date` (YYYY-MM-DD, UTC) it reads that \
                              day's activity log instead; `since` is then the number of lines \
                              already read. Needs --share-activity.",
                level: Level::Read,
                needs: &[],
                params: vec![
                    Param {
                        name: "since",
                        kind: Kind::Int,
                        required: false,
                        description: "Cursor: `next` of the previous answer. Default: oldest \
                                      kept event.",
                    },
                    Param {
                        name: "limit",
                        kind: Kind::Int,
                        required: false,
                        description: "Most events in the answer, 1 to 1000. Default 100.",
                    },
                    Param {
                        name: "date",
                        kind: Kind::Str,
                        required: false,
                        description: "Read the activity log of this UTC day (YYYY-MM-DD); \
                                      needs --log-activity.",
                    },
                ],
                handler: Arc::new(move |_, args| b.read(args)),
            },
        ]
    }

    /// Owner command `watch` on the control channel: a stream of JSON lines
    /// `{"event": {...}}`, ended by `{"end": "<text>"}` when KiCad closes.
    pub fn add_commands(self: &Arc<Self>, commands: &mut Commands) {
        let me = Arc::clone(self);
        commands.add_stream(
            "watch",
            Arc::new(move |_args| {
                let guard = WatchSlot::take(&me)?;
                me.ensure_polling();
                let first = json!({
                    "events": poll::SOURCE,
                    "kicad": me.cfg.kicad.status().message(),
                    "buffer": CLIENT_BUFFER,
                });
                let me2 = Arc::clone(&me);
                let start = me.bus.next();
                let body: StreamBody = Box::new(move |out: &mut StreamOut| {
                    let _guard = guard;
                    me2.stream(start, out);
                });
                Ok((first, body))
            }),
        );
    }

    fn stream(&self, mut cursor: u64, out: &mut StreamOut) {
        while !self.stop.load(Ordering::SeqCst) {
            if !self.bus.wait(cursor, Duration::from_millis(500)) {
                if out.peer_closed() {
                    return;
                }
                continue;
            }
            let (entries, next) = self.bus.read(cursor, 100);
            cursor = next;
            for e in entries {
                match e {
                    Entry::Event(v) => {
                        if !out.send(&json!({ "event": v })) {
                            return;
                        }
                    }
                    Entry::End(t) => {
                        let _ = out.send(&json!({ "end": t }));
                        return;
                    }
                }
            }
        }
    }
}

/// One of [`MAX_WATCHERS`] stream slots; freed when dropped.
struct WatchSlot(Arc<Activity>);

impl WatchSlot {
    fn take(a: &Arc<Activity>) -> Result<Self, String> {
        if a.watchers.fetch_add(1, Ordering::SeqCst) >= MAX_WATCHERS {
            a.watchers.fetch_sub(1, Ordering::SeqCst);
            return Err(format!("too many watchers (maximum {MAX_WATCHERS})"));
        }
        Ok(Self(Arc::clone(a)))
    }
}

impl Drop for WatchSlot {
    fn drop(&mut self) {
        self.0.watchers.fetch_sub(1, Ordering::SeqCst);
    }
}

fn poll_source(kicad: &KicadClient) -> Box<dyn Source> {
    Box::new(kicad_pcb::KicadPcb::new(kicad.clone()))
}

impl Sink for Activity {
    fn events(&self, snap: &Snapshot, events: Vec<Value>) {
        if self.cfg.log {
            let folder = snap.project.as_ref().map(|p| log::folder(&p.dir, &p.name));
            lock(&self.log).folder = folder;
        }
        for ev in events {
            if self.cfg.log {
                let t_ms = ev
                    .get("t")
                    .and_then(Value::as_str)
                    .and_then(lohuwika_trace::time::parse_utc_ms)
                    .unwrap_or_else(lohuwika_trace::time::now_ms);
                self.write_log(snap, t_ms, &ev);
            }
            self.bus.publish(ev);
        }
    }

    fn ended(&self) {
        (self.cfg.server_log)(poll::KICAD_CLOSED);
        self.bus.end(poll::KICAD_CLOSED);
    }

    fn warn(&self, text: &str) {
        (self.cfg.server_log)(&format!("warning: {text}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(log: bool) -> Arc<Activity> {
        Activity::new(Config {
            share: true,
            log,
            kicad: KicadClient::from_env(None),
            server_log: Arc::new(|_| {}),
            interval: poll::INTERVAL,
        })
    }

    #[test]
    fn a_day_log_is_not_readable_before_the_project_is_known() {
        let mut args = Map::new();
        args.insert("date".to_owned(), json!("2026-01-31"));
        let e = activity(true).read(&args).map_err(|e| e.message);
        assert_eq!(e, Err(NO_LOG_FOLDER.to_owned()));
    }

    #[test]
    fn a_watch_slot_is_free_again_after_its_drop() {
        let a = activity(false);
        let mut slots: Vec<_> = (0..MAX_WATCHERS)
            .map(|_| WatchSlot::take(&a).ok())
            .collect();
        assert!(slots.iter().all(Option::is_some));
        assert_eq!(
            WatchSlot::take(&a).err(),
            Some("too many watchers (maximum 4)".to_owned())
        );
        slots.pop();
        assert!(WatchSlot::take(&a).is_ok());
    }
}
