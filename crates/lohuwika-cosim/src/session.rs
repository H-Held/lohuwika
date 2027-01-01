// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Engine side of one connection (DRAFT sections 5 to 8): handshake, pin map, inputs,
//! `advance` with its output events and samples, `checkpoint`, `restore`, `bye`.
//!
//! Every protocol error the engine finds is answered with `bye` (code, exact text) and
//! ends the session (DRAFT section 10).

use std::time::{Duration, Instant};

use crate::config::{EndpointConfig, Mode};
use crate::error::{io_text, CosimError};
use crate::protocol::{
    self, capability_of, decode, message_type, EndpointHello, Incoming, ProtocolError, TargetInfo,
    Uart, PROTOCOL_MAX, PROTOCOL_MIN,
};
use crate::transport::{ReadError, Stream, Wire, T_HELLO};
use crate::value::Value;

/// Engine states (DRAFT section 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    HelloSent,
    Idle,
    Running,
    Saving,
    Restoring,
    Closed,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::HelloSent => "hello_sent",
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Saving => "saving",
            Self::Restoring => "restoring",
            Self::Closed => "closed",
        }
    }

    /// Messages the endpoint may send in this state.
    fn allows(self, ty: &str) -> bool {
        match self {
            Self::HelloSent => matches!(ty, "hello" | "bye"),
            Self::Running => matches!(
                ty,
                "edge"
                    | "pwm"
                    | "pulses"
                    | "uart"
                    | "power"
                    | "analog"
                    | "sample"
                    | "stopped"
                    | "bye"
            ),
            Self::Saving => matches!(ty, "checkpoint" | "bye"),
            Self::Restoring => matches!(ty, "restore" | "bye"),
            Self::Idle => ty == "bye",
            Self::Closed => false,
        }
    }
}

/// End of one `advance`.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    /// New `t_acc`, ps.
    pub at: u64,
    /// Early stop on output events (`reason: "event"`).
    pub event: bool,
    /// Output events in arrival order (`edge`, `pwm`, `pulses`, `uart`, `power`, `analog`).
    pub events: Vec<Incoming>,
}

/// One connected endpoint.
pub struct Session {
    pub name: String,
    wire: Wire,
    timeout: Duration,
    timeout_ms: u64,
    state: State,
    /// Agreed capabilities.
    pub agreed: Vec<String>,
    pub hello: EndpointHello,
    pub target: TargetInfo,
    /// Accepted time, ps.
    pub t_acc: u64,
    mapped: Vec<(String, Mode)>,
    /// Messages sent and received (tests, `--events` does not use it).
    pub log: Vec<String>,
}

fn version_range(min: u64, max: u64) -> String {
    format!("{min}..{max}")
}

impl Session {
    /// Connect, handshake, check the pins, send `pinmap`.
    ///
    /// # Errors
    /// E1020 (connect), E1021 (version), E1022 (no `hello` within `T_HELLO`), E1023
    /// (endpoint `bye`), E1024 (unknown pin), E1028 (protocol error), E1029 (target,
    /// mode or capability missing).
    pub fn open(cfg: &EndpointConfig, version: &str) -> Result<Self, CosimError> {
        let stream = Stream::connect(&cfg.address).map_err(|e| {
            CosimError::new(
                "E1020",
                format!(
                    "endpoint {}: cannot connect to {}: {}",
                    cfg.name,
                    cfg.address_text,
                    io_text(&e)
                ),
            )
        })?;
        let mut s = Self {
            name: cfg.name.clone(),
            wire: Wire::new(stream, cfg.encoding),
            timeout: Duration::from_millis(cfg.timeout_ms),
            timeout_ms: cfg.timeout_ms,
            state: State::HelloSent,
            agreed: Vec::new(),
            hello: EndpointHello {
                protocol: (0, 0),
                selected: 0,
                software: (String::new(), String::new()),
                capabilities: Vec::new(),
                targets: Vec::new(),
            },
            target: TargetInfo {
                id: String::new(),
                name: String::new(),
                resolution_ps: 1,
                pins: Vec::new(),
            },
            t_acc: 0,
            mapped: Vec::new(),
            log: Vec::new(),
        };
        let mut offered = protocol::offered(cfg.part.is_some());
        // Only with such a pin: without it the messages stay as before (LoHuWiKa#243).
        for mode in [Mode::Dac, Mode::Touch] {
            if cfg.pins.iter().any(|p| p.mode == mode) {
                offered.push(mode.as_str());
            }
        }
        s.send(&protocol::hello(version, cfg.timeout_ms, &offered))?;
        let hello = match s.recv(Some(Instant::now() + T_HELLO), "hello")? {
            Incoming::Hello(h) => h,
            other => {
                return Err(s.fail(ProtocolError::unexpected(
                    &format!("{other:?}"),
                    "hello_sent",
                )))
            }
        };
        let (min, max) = hello.protocol;
        // PROTOCOL_MIN and PROTOCOL_MAX are both 0 today; the bounds stay for later versions.
        #[allow(clippy::unnecessary_min_or_max)]
        let low = min.max(PROTOCOL_MIN);
        #[allow(clippy::unnecessary_min_or_max)]
        let high = max.min(PROTOCOL_MAX);
        if low > high {
            let e = ProtocolError::new(
                "P0001",
                format!(
                    "no common protocol version: engine supports {}, endpoint supports {}",
                    version_range(PROTOCOL_MIN, PROTOCOL_MAX),
                    version_range(min, max)
                ),
            );
            s.bye_error(&e);
            let found = if min == max {
                min.to_string()
            } else {
                version_range(min, max)
            };
            let list = if PROTOCOL_MIN == PROTOCOL_MAX {
                PROTOCOL_MIN.to_string()
            } else {
                version_range(PROTOCOL_MIN, PROTOCOL_MAX)
            };
            return Err(CosimError::new(
                "E1021",
                format!(
                    "endpoint {}: protocol {found} not supported, engine supports {list}",
                    cfg.name
                ),
            ));
        }
        if hello.selected != high {
            return Err(s.fail(ProtocolError::invalid(
                "selected",
                "hello",
                format!("must equal {high}"),
            )));
        }
        s.agreed = protocol::agree(&offered, &hello.capabilities);
        let target = match &cfg.target {
            Some(id) => hello.targets.iter().find(|t| &t.id == id),
            None => hello.targets.first(),
        };
        let Some(target) = target.cloned() else {
            let offered: Vec<&str> = hello.targets.iter().map(|t| t.id.as_str()).collect();
            let text = format!(
                "unknown target '{}', endpoint offers {}",
                cfg.target.as_deref().unwrap_or(""),
                offered.join(", ")
            );
            return Err(s.refuse("E1029", &text));
        };
        s.hello = hello;
        for p in &cfg.pins {
            let Some(info) = target.pins.iter().find(|i| i.name == p.pin) else {
                return Err(s.refuse("E1024", &format!("unknown pin '{}'", p.pin)));
            };
            if !info.modes.iter().any(|m| m == p.mode.as_str()) {
                let mode = p.mode.as_str();
                let text = format!("pin '{}' does not offer mode '{mode}'", p.pin);
                return Err(s.refuse("E1029", &text));
            }
            let needs = match p.mode {
                Mode::In if p.uart_baud.is_some() => Some("uart"),
                Mode::Adc => Some("sample"),
                Mode::Dac | Mode::Touch => Some(p.mode.as_str()),
                _ => None,
            };
            if let Some(cap) = needs {
                if !s.agreed(cap) {
                    let text = format!(
                        "pin '{}' needs capability '{cap}', which the endpoint does not offer",
                        p.pin
                    );
                    return Err(s.refuse("E1029", &text));
                }
            }
        }
        let entries: Vec<protocol::PinmapEntry> = cfg
            .pins
            .iter()
            .map(|p| {
                (
                    p.pin.clone(),
                    p.net.clone(),
                    p.mode.as_str().to_owned(),
                    p.mode
                        .has_thresholds()
                        .then_some((p.threshold_low, p.threshold_high)),
                )
            })
            .collect();
        s.send(&protocol::pinmap(&target.id, &entries))?;
        s.mapped = cfg.pins.iter().map(|p| (p.pin.clone(), p.mode)).collect();
        s.target = target;
        s.state = State::Idle;
        Ok(s)
    }

    /// Whether capability `cap` was agreed.
    #[must_use]
    pub fn agreed(&self, cap: &str) -> bool {
        self.agreed.iter().any(|a| a == cap)
    }

    /// Time this side waited for the endpoint so far.
    #[must_use]
    pub fn waited(&self) -> Duration {
        self.wire.waited
    }

    fn send(&mut self, v: &Value) -> Result<(), CosimError> {
        self.log.push(format!("> {}", crate::value::to_json(v)));
        let Err(e) = self.wire.send(v) else {
            return Ok(());
        };
        // An endpoint may send `bye` and close at any time: then the `bye` is the reason,
        // not the failed send (DRAFT 9.13, LoHuWiKa#147).
        if let Some(b) = self.unread_bye() {
            return Err(self.stopped(&b));
        }
        self.state = State::Closed;
        self.wire.stream.shutdown();
        Err(CosimError::new(
            "E1028",
            format!("endpoint {}: connection lost: {}", self.name, io_text(&e)),
        ))
    }

    /// After a failed send: the `bye` the endpoint sent before it closed. `None`: no valid
    /// `bye`, or a broken or unexpected message before it.
    fn unread_bye(&mut self) -> Option<Option<(String, String)>> {
        loop {
            let v = self.wire.read_rest().ok()?;
            self.log.push(format!("< {}", crate::value::to_json(&v)));
            let ty = message_type(&v).ok()?;
            if !self.state.allows(ty) {
                return None;
            }
            if let Incoming::Bye(b) = decode(ty, &v).ok()? {
                return Some(b);
            }
        }
    }

    /// The endpoint sent `bye`: close, and give the E1023 error.
    fn stopped(&mut self, bye: &Option<(String, String)>) -> CosimError {
        self.state = State::Closed;
        self.wire.stream.shutdown();
        let text = match bye {
            Some((code, text)) => format!("{code} {text}"),
            None => "done".to_owned(),
        };
        CosimError::new("E1023", format!("endpoint {} stopped: {text}", self.name))
    }

    /// Send `bye` with `e`, close, and give the E1028 error.
    fn fail(&mut self, e: ProtocolError) -> CosimError {
        self.bye_error(&e);
        CosimError::new(
            "E1028",
            format!("endpoint {}: error {}: {}", self.name, e.code, e.text),
        )
    }

    /// End the session with `bye` `done` because the config does not fit the endpoint.
    fn refuse(&mut self, code: &'static str, text: &str) -> CosimError {
        self.bye_done();
        CosimError::new(code, format!("endpoint {}: {text}", self.name))
    }

    /// Send the `bye` message `v` (if the connection is open) and close.
    fn bye(&mut self, v: &Value) {
        if self.state != State::Closed {
            self.log.push(format!("> {}", crate::value::to_json(v)));
            let _ = self.wire.send(v);
            self.wire.close_after_bye();
            self.state = State::Closed;
        }
    }

    /// Send `bye` `error` (if the connection is open) and close.
    fn bye_error(&mut self, e: &ProtocolError) {
        self.bye(&protocol::bye_error(e));
    }

    /// End the session normally: `bye` `done`, wait `T_BYE` for the close.
    pub fn bye_done(&mut self) {
        self.bye(&protocol::bye_done());
    }

    /// Read and check one message. `what`: the message whose reply is due (`P0006`).
    fn recv(&mut self, deadline: Option<Instant>, what: &str) -> Result<Incoming, CosimError> {
        let v = match self.wire.read(deadline) {
            Ok(v) => v,
            Err(ReadError::Timeout) => {
                let (ms, what_text) = if what == "hello" {
                    (T_HELLO.as_millis() as u64, "hello".to_owned())
                } else {
                    (self.timeout_ms, format!("reply to '{what}'"))
                };
                self.bye_error(&ProtocolError::new(
                    "P0006",
                    format!("timeout: no {what_text} within {ms} ms"),
                ));
                return Err(CosimError::new(
                    "E1022",
                    format!("endpoint {}: no reply within {ms} ms", self.name),
                ));
            }
            Err(ReadError::FrameTimeout) => {
                return Err(self.fail(ProtocolError::new(
                    "P0006",
                    "timeout: no complete frame within 1000 ms",
                )))
            }
            Err(ReadError::Malformed(Some(d))) => {
                return Err(self.fail(ProtocolError::malformed(&d)))
            }
            Err(ReadError::Malformed(None)) => {
                return Err(self.fail(ProtocolError::new(
                    "P0005",
                    "frame exceeds the maximum of 1048576 bytes",
                )))
            }
            Err(ReadError::Closed(_)) | Err(ReadError::Io(_)) => {
                self.state = State::Closed;
                self.wire.stream.shutdown();
                return Err(CosimError::new(
                    "E1028",
                    format!(
                        "endpoint {}: connection lost while waiting for a reply to '{what}'",
                        self.name
                    ),
                ));
            }
        };
        self.log.push(format!("< {}", crate::value::to_json(&v)));
        let ty = match message_type(&v) {
            Ok(t) => t.to_owned(),
            Err(e) => return Err(self.fail(e)),
        };
        if !self.state.allows(&ty) {
            let e = ProtocolError::unexpected(&ty, self.state.as_str());
            return Err(self.fail(e));
        }
        if self.state != State::HelloSent {
            if let Some(cap) = capability_of(&ty) {
                if !self.agreed(cap) {
                    return Err(self.fail(protocol::not_agreed(&ty, cap)));
                }
            }
        }
        let m = match decode(&ty, &v) {
            Ok(m) => m,
            Err(e) => return Err(self.fail(e)),
        };
        if let Incoming::Bye(b) = &m {
            return Err(self.stopped(b));
        }
        Ok(m)
    }

    fn mode_of(&self, pin: &str) -> Option<Mode> {
        self.mapped.iter().find(|(p, _)| p == pin).map(|(_, m)| *m)
    }

    /// Pin check of a message of the endpoint: mapped (`P0002`), mode (`P0010`).
    fn check_pin(&self, ty: &str, pin: &str, want: Mode) -> Result<(), ProtocolError> {
        let mapped = self.mode_of(pin).map(Mode::as_str);
        protocol::check_pin(ty, pin, mapped, want.as_str(), &self.target.id)
    }

    fn check_time(&self, t: u64, until: u64) -> Result<(), ProtocolError> {
        protocol::check_time(t, self.t_acc, until)
    }

    /// Send an input `edge` (state `idle`, pin mode `in` or `touch`, `t >= t_acc`).
    ///
    /// # Errors
    /// E1023 (endpoint `bye`), E1028 when the connection is lost.
    pub fn input_edge(&mut self, t: u64, pin: &str, level: bool) -> Result<(), CosimError> {
        debug_assert!(self.state == State::Idle && t >= self.t_acc);
        self.send(&protocol::edge(t, pin, level))
    }

    /// Send an input `uart` (state `idle`, pin mode `in`, `t >= t_acc`).
    ///
    /// # Errors
    /// E1023 (endpoint `bye`), E1028 when the connection is lost.
    pub fn input_uart(&mut self, u: &Uart) -> Result<(), CosimError> {
        debug_assert!(self.state == State::Idle && u.t >= self.t_acc);
        self.send(&protocol::uart(u))
    }

    /// Grant `[t_acc, until]` and collect the output events up to `stopped`. `sample` is
    /// answered with `volts(t, pin)`.
    ///
    /// # Errors
    /// E1022 (no reply within `timeout_ms`), E1023 (endpoint `bye`), E1028 (protocol
    /// error; `bye` sent).
    pub fn advance(
        &mut self,
        until: u64,
        volts: &mut dyn FnMut(u64, &str) -> f64,
    ) -> Result<Stop, CosimError> {
        debug_assert!(until > self.t_acc);
        self.send(&protocol::advance(until))?;
        self.state = State::Running;
        let mut events: Vec<Incoming> = Vec::new();
        loop {
            // The timer restarts on every message (DRAFT 3.3).
            let m = self.recv(Some(Instant::now() + self.timeout), "advance")?;
            let check = match &m {
                Incoming::Edge { t, pin, .. } => self
                    .check_pin("edge", pin, Mode::Out)
                    .and_then(|()| self.check_time(*t, until)),
                Incoming::Pwm(p) => self
                    .check_pin("pwm", &p.pin, Mode::Out)
                    .and_then(|()| match &p.pin_n {
                        Some(n) => self.check_pin("pwm", n, Mode::Out),
                        None => Ok(()),
                    })
                    .and_then(|()| self.check_time(p.t, until)),
                Incoming::Pulses(p) => self
                    .check_pin("pulses", &p.pin, Mode::Out)
                    .and_then(|()| self.check_time(p.t, until)),
                Incoming::Uart(u) => self
                    .check_pin("uart", &u.pin, Mode::Out)
                    .and_then(|()| self.check_time(u.t, until)),
                Incoming::Power { t, .. } => self.check_time(*t, until),
                Incoming::Analog { t, pin, .. } => self
                    .check_pin("analog", pin, Mode::Dac)
                    .and_then(|()| self.check_time(*t, until)),
                Incoming::Sample { t, pin, .. } => self
                    .check_pin("sample", pin, Mode::Adc)
                    .and_then(|()| self.check_time(*t, until)),
                _ => Ok(()),
            };
            if let Err(e) = check {
                return Err(self.fail(e));
            }
            if let Some(t) = m.event_time() {
                let ty = match &m {
                    Incoming::Edge { .. } => "edge",
                    Incoming::Pwm(_) => "pwm",
                    Incoming::Pulses(_) => "pulses",
                    Incoming::Uart(_) => "uart",
                    Incoming::Analog { .. } => "analog",
                    _ => "power",
                };
                if let Some(prev) = events.last().and_then(Incoming::event_time) {
                    if t != prev {
                        // All output events of one advance lie at t_e (DRAFT section 7).
                        return Err(self.fail(ProtocolError::invalid(
                            "t",
                            ty,
                            format!("must equal {prev}, the time of the first output event"),
                        )));
                    }
                }
                events.push(m);
                continue;
            }
            match m {
                Incoming::Sample { id, t, pin } => {
                    let v = volts(t, &pin);
                    self.send(&protocol::value(id, t, &pin, v))?;
                }
                Incoming::Stopped { at, event } => {
                    let first = events.first().and_then(Incoming::event_time);
                    let fault = match (event, first) {
                        (true, None) => Some(ProtocolError::invalid(
                            "reason",
                            "stopped",
                            "must be 'horizon' without output events",
                        )),
                        (false, Some(_)) => Some(ProtocolError::invalid(
                            "reason",
                            "stopped",
                            "must be 'event' after output events",
                        )),
                        (true, Some(te)) if at != te => Some(ProtocolError::invalid(
                            "at",
                            "stopped",
                            format!("must equal {te}"),
                        )),
                        (false, None) if at != until => Some(ProtocolError::invalid(
                            "at",
                            "stopped",
                            format!("must equal {until}"),
                        )),
                        _ => None,
                    };
                    if let Some(e) = fault {
                        return Err(self.fail(e));
                    }
                    self.t_acc = at;
                    self.state = State::Idle;
                    return Ok(Stop { at, event, events });
                }
                other => {
                    let e = ProtocolError::unexpected(&format!("{other:?}"), "running");
                    return Err(self.fail(e));
                }
            }
        }
    }

    /// `checkpoint {id}`; returns `at`.
    ///
    /// # Errors
    /// As [`advance`](Self::advance); `P0010` when `id` or `at` do not match.
    pub fn checkpoint(&mut self, id: u64) -> Result<u64, CosimError> {
        self.request("checkpoint", id, State::Saving)
    }

    /// `restore {id}`; returns the new `t_acc`.
    ///
    /// # Errors
    /// As [`checkpoint`](Self::checkpoint).
    pub fn restore(&mut self, id: u64, expect_at: u64) -> Result<u64, CosimError> {
        let at = self.request("restore", id, State::Restoring)?;
        if at != expect_at {
            return Err(self.fail(ProtocolError::invalid(
                "at",
                "restore",
                format!("must equal {expect_at}"),
            )));
        }
        self.t_acc = at;
        Ok(at)
    }

    fn request(&mut self, ty: &str, id: u64, state: State) -> Result<u64, CosimError> {
        self.send(&protocol::request(ty, id))?;
        self.state = state;
        let m = self.recv(Some(Instant::now() + self.timeout), ty)?;
        let (rid, at) = match m {
            Incoming::Checkpoint { id, at } | Incoming::Restore { id, at } => (id, at),
            _ => return Err(self.fail(ProtocolError::unexpected(ty, state.as_str()))),
        };
        if rid != id {
            return Err(self.fail(ProtocolError::invalid("id", ty, format!("must equal {id}"))));
        }
        if ty == "checkpoint" && at != self.t_acc {
            return Err(self.fail(ProtocolError::invalid(
                "at",
                ty,
                format!("must equal {}", self.t_acc),
            )));
        }
        self.state = State::Idle;
        Ok(at)
    }
}

impl Drop for Session {
    /// R8: every session ends with `bye`, also on an early return.
    fn drop(&mut self) {
        self.bye_done();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATES: [State; 6] = [
        State::HelloSent,
        State::Idle,
        State::Running,
        State::Saving,
        State::Restoring,
        State::Closed,
    ];

    #[test]
    fn each_state_allows_exactly_its_messages() {
        // DRAFT section 8: `bye` in every open state, each reply only where it is due.
        let all = [
            "hello",
            "edge",
            "pwm",
            "pulses",
            "uart",
            "power",
            "analog",
            "sample",
            "stopped",
            "checkpoint",
            "restore",
            "bye",
        ];
        for state in STATES {
            let want: &[&str] = match state {
                State::HelloSent => &["hello", "bye"],
                State::Idle => &["bye"],
                State::Running => &[
                    "edge", "pwm", "pulses", "uart", "power", "analog", "sample", "stopped", "bye",
                ],
                State::Saving => &["checkpoint", "bye"],
                State::Restoring => &["restore", "bye"],
                State::Closed => &[],
            };
            let got: Vec<&str> = all.into_iter().filter(|t| state.allows(t)).collect();
            assert_eq!(got, want, "{}", state.as_str());
        }
    }

    #[test]
    fn a_version_range_is_shown_with_both_ends() {
        assert_eq!(version_range(1, 3), "1..3");
    }
}
