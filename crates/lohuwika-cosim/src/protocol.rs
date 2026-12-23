// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Messages of the co-simulation protocol (DRAFT section 9), engine view: the engine
//! builds `hello`, `pinmap`, `advance`, `edge`, `uart`, `value`, `checkpoint`, `restore`,
//! `bye`, and checks every message of the endpoint (field set, types, limits).
//!
//! Error texts follow DRAFT section 10; `P0010` reasons as in lohuwika-emu
//! (`bridge/src/protocol/message.rs`).

use crate::value::Value;

/// Protocol version range of this engine (DRAFT section 5: draft = version 0).
pub const PROTOCOL_MIN: u64 = 0;
/// See [`PROTOCOL_MIN`].
pub const PROTOCOL_MAX: u64 = 0;
/// Capabilities offered by the engine (R2 of LoHuWiKa#057).
pub const ENGINE_CAPABILITIES: [&str; 5] = ["pwm", "pulses", "uart", "sample", "checkpoint"];

/// Capabilities the engine offers an endpoint; `power` only when it is tied to a library
/// part (LoHuWiKa#106): the firmware would stop the engine for nothing else. A part without
/// `[[power_states]]` gets `power` too, so its messages give the "no power_states" notice.
#[must_use]
pub fn offered(power: bool) -> Vec<&'static str> {
    let mut list = ENGINE_CAPABILITIES.to_vec();
    if power {
        list.push("power");
    }
    list
}
/// Largest time on the wire, ps (2^63 - 1).
pub const MAX_TIME: u64 = i64::MAX as u64;

/// A protocol error: code `P00nn` and exact text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolError {
    pub code: &'static str,
    pub text: String,
}

impl ProtocolError {
    #[must_use]
    pub fn new(code: &'static str, text: impl Into<String>) -> Self {
        Self {
            code,
            text: text.into(),
        }
    }

    /// `P0004` `malformed frame: <detail>`.
    #[must_use]
    pub fn malformed(detail: &str) -> Self {
        Self::new("P0004", format!("malformed frame: {detail}"))
    }

    /// `P0010` `invalid value for '<field>' in '<type>': <reason>`.
    #[must_use]
    pub fn invalid(field: &str, ty: &str, reason: impl std::fmt::Display) -> Self {
        Self::new(
            "P0010",
            format!("invalid value for '{field}' in '{ty}': {reason}"),
        )
    }

    /// `P0008` `unexpected message '<type>' in state '<state>'`.
    #[must_use]
    pub fn unexpected(ty: &str, state: &str) -> Self {
        Self::new(
            "P0008",
            format!("unexpected message '{ty}' in state '{state}'"),
        )
    }
}

/// The 15 message types of DRAFT section 9.
pub const MESSAGE_TYPES: [&str; 15] = [
    "hello",
    "pinmap",
    "advance",
    "stopped",
    "edge",
    "pwm",
    "pulses",
    "sample",
    "value",
    "uart",
    "checkpoint",
    "restore",
    "bye",
    "power",
    "analog",
];

/// Capability a message needs (DRAFT section 5).
#[must_use]
pub fn capability_of(ty: &str) -> Option<&'static str> {
    match ty {
        "pwm" => Some("pwm"),
        "pulses" => Some("pulses"),
        "sample" | "value" => Some("sample"),
        "uart" => Some("uart"),
        "checkpoint" | "restore" => Some("checkpoint"),
        "power" => Some("power"),
        "analog" => Some("dac"),
        _ => None,
    }
}

/// Pin of a target in the endpoint `hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinInfo {
    pub name: String,
    pub modes: Vec<String>,
}

/// Target of the endpoint `hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetInfo {
    pub id: String,
    pub name: String,
    pub resolution_ps: u64,
    pub pins: Vec<PinInfo>,
}

/// The endpoint `hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointHello {
    pub protocol: (u64, u64),
    pub selected: u64,
    pub software: (String, String),
    pub capabilities: Vec<String>,
    pub targets: Vec<TargetInfo>,
}

/// A UART frame format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UartFormat {
    N1,
    E1,
    O1,
    N2,
}

impl UartFormat {
    /// `8N1`, `8E1`, `8O1`, `8N2`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "8N1" => Some(Self::N1),
            "8E1" => Some(Self::E1),
            "8O1" => Some(Self::O1),
            "8N2" => Some(Self::N2),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::N1 => "8N1",
            Self::E1 => "8E1",
            Self::O1 => "8O1",
            Self::N2 => "8N2",
        }
    }

    /// Bits per frame: start + 8 data + parity + stop (DRAFT section 7).
    #[must_use]
    pub fn frame_bits(self) -> u64 {
        match self {
            Self::N1 => 10,
            Self::E1 | Self::O1 | Self::N2 => 11,
        }
    }
}

/// A `uart` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uart {
    pub t: u64,
    pub pin: String,
    pub baud: u64,
    pub format: UartFormat,
    pub data: Vec<u8>,
}

/// A `pwm` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pwm {
    pub t: u64,
    pub channel: String,
    pub pin: String,
    pub pin_n: Option<String>,
    pub period_ps: u64,
    pub high_ps: u64,
    pub dead_ps: u64,
    pub active_high: bool,
}

/// A `pulses` message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pulses {
    pub t: u64,
    pub channel: String,
    pub pin: String,
    pub items: Vec<(bool, u64)>,
    pub idle: bool,
}

/// A message of the endpoint, checked.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Hello(EndpointHello),
    Stopped {
        at: u64,
        event: bool,
    },
    Edge {
        t: u64,
        pin: String,
        level: bool,
    },
    Pwm(Pwm),
    Pulses(Pulses),
    Sample {
        id: u64,
        t: u64,
        pin: String,
    },
    Uart(Uart),
    Checkpoint {
        id: u64,
        at: u64,
    },
    Restore {
        id: u64,
        at: u64,
    },
    Power {
        t: u64,
        domain: String,
        state: String,
        clock_hz: Option<u64>,
    },
    /// Output of a `dac` pin; `volts` is `None` when it is off.
    Analog {
        t: u64,
        pin: String,
        volts: Option<f64>,
    },
    /// `None`: `done`; else code and text.
    Bye(Option<(String, String)>),
}

impl Incoming {
    /// Time of an output event (`edge`, `pwm`, `pulses`, `uart`, `power`, `analog`).
    #[must_use]
    pub fn event_time(&self) -> Option<u64> {
        match self {
            Self::Edge { t, .. } | Self::Power { t, .. } | Self::Analog { t, .. } => Some(*t),
            Self::Pwm(p) => Some(p.t),
            Self::Pulses(p) => Some(p.t),
            Self::Uart(u) => Some(u.t),
            _ => None,
        }
    }
}

/// Time `t` of an endpoint event inside the granted horizon `[t_acc, until]`.
///
/// # Errors
/// `P0003` before `t_acc`, `P0007` after `until`.
pub fn check_time(t: u64, t_acc: u64, until: u64) -> Result<(), ProtocolError> {
    if t < t_acc {
        return Err(ProtocolError::new(
            "P0003",
            format!("time {t} ps is before the start of the granted horizon {t_acc} ps"),
        ));
    }
    if t > until {
        return Err(ProtocolError::new(
            "P0007",
            format!("time {t} ps is after the end of the granted horizon {until} ps"),
        ));
    }
    Ok(())
}

/// Pin check of the `ty` message of the endpoint: `pin` is mapped with the mode `want`.
/// `mapped`: its mode in the `pinmap`, if any.
///
/// # Errors
/// `P0002` for a pin that is not mapped, `P0010` for another mode.
pub fn check_pin(
    ty: &str,
    pin: &str,
    mapped: Option<&str>,
    want: &str,
    target: &str,
) -> Result<(), ProtocolError> {
    match mapped {
        None => Err(ProtocolError::new(
            "P0002",
            format!("unknown pin '{pin}' for target '{target}'"),
        )),
        Some(m) if m == want => Ok(()),
        Some(m) => Err(ProtocolError::invalid(
            "pin",
            ty,
            format!("pin '{pin}' is mapped as '{m}'"),
        )),
    }
}

/// Agreed capabilities: offered by both sides, sorted (DRAFT section 5).
#[must_use]
pub fn agree(engine: &[&str], endpoint: &[String]) -> Vec<String> {
    let mut v: Vec<String> = engine
        .iter()
        .filter(|c| endpoint.iter().any(|h| h == *c))
        .map(|c| (*c).to_owned())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// `P0009` for a message whose capability was not agreed.
#[must_use]
pub fn not_agreed(ty: &str, cap: &str) -> ProtocolError {
    ProtocolError::new(
        "P0009",
        format!("message '{ty}' needs capability '{cap}', which was not agreed"),
    )
}

/// Type name of a message value: `Ok(type)` or the `P0004` error.
///
/// # Errors
/// `not a map`, `missing field 'type'`, `unknown message type '<type>'`.
pub fn message_type(v: &Value) -> Result<&str, ProtocolError> {
    let Value::Map(_) = v else {
        return Err(ProtocolError::malformed("not a map"));
    };
    match v.get("type") {
        None => Err(ProtocolError::malformed("missing field 'type'")),
        Some(Value::Text(t)) if MESSAGE_TYPES.contains(&t.as_str()) => Ok(t),
        Some(Value::Text(t)) => Err(ProtocolError::malformed(&format!(
            "unknown message type '{t}'"
        ))),
        Some(_) => Err(ProtocolError::malformed("field 'type' has wrong type")),
    }
}

/// Field access of one message map with the `P0004` and `P0010` texts.
struct Obj<'a> {
    ty: &'a str,
    map: &'a [(String, Value)],
}

impl<'a> Obj<'a> {
    fn get(&self, key: &str) -> Option<&'a Value> {
        self.map.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Every field in `allowed` (plus `type`), every `required` field present.
    fn keys(&self, allowed: &[&str], required: &[&str]) -> Result<(), ProtocolError> {
        for (k, _) in self.map {
            if k != "type" && !allowed.contains(&k.as_str()) {
                return Err(ProtocolError::malformed(&format!(
                    "unknown field '{k}' in '{}'",
                    self.ty
                )));
            }
        }
        for r in required {
            self.require(r)?;
        }
        Ok(())
    }

    fn require(&self, key: &str) -> Result<&'a Value, ProtocolError> {
        self.get(key).ok_or_else(|| self.missing(key))
    }

    fn missing(&self, path: &str) -> ProtocolError {
        ProtocolError::malformed(&format!("missing field '{path}' in '{}'", self.ty))
    }

    fn wrong(&self, path: &str) -> ProtocolError {
        ProtocolError::malformed(&format!("field '{path}' in '{}' has wrong type", self.ty))
    }

    fn uint(&self, key: &str) -> Result<u64, ProtocolError> {
        match self.require(key)? {
            Value::Uint(u) => Ok(*u),
            _ => Err(self.wrong(key)),
        }
    }

    fn text(&self, key: &str) -> Result<String, ProtocolError> {
        match self.require(key)? {
            Value::Text(s) => Ok(s.clone()),
            _ => Err(self.wrong(key)),
        }
    }

    fn bool(&self, key: &str) -> Result<bool, ProtocolError> {
        match self.require(key)? {
            Value::Bool(b) => Ok(*b),
            _ => Err(self.wrong(key)),
        }
    }

    /// A float; an integer form counts too (DRAFT section 4).
    fn float(&self, key: &str) -> Result<f64, ProtocolError> {
        match self.require(key)? {
            Value::Float(f) => Ok(*f),
            Value::Uint(u) => Ok(*u as f64),
            _ => Err(self.wrong(key)),
        }
    }

    fn list(&self, key: &str) -> Result<&'a [Value], ProtocolError> {
        match self.require(key)? {
            Value::List(l) => Ok(l),
            _ => Err(self.wrong(key)),
        }
    }

    fn invalid(&self, key: &str, reason: impl std::fmt::Display) -> ProtocolError {
        ProtocolError::invalid(key, self.ty, reason)
    }

    fn range(&self, key: &str, v: u64, min: u64, max: u64) -> Result<(), ProtocolError> {
        if v < min {
            return Err(self.invalid(key, format!("must be at least {min}")));
        }
        if v > max {
            return Err(self.invalid(key, format!("must be at most {max}")));
        }
        Ok(())
    }

    fn bit(&self, key: &str, v: u64) -> Result<bool, ProtocolError> {
        match v {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(self.invalid(key, "must be 0 or 1")),
        }
    }

    fn text_len(&self, key: &str, s: &str, min: usize, max: usize) -> Result<(), ProtocolError> {
        if s.len() < min {
            return Err(self.invalid(key, format!("must be at least {min} bytes")));
        }
        if s.len() > max {
            return Err(self.invalid(key, format!("must be at most {max} bytes")));
        }
        Ok(())
    }

    fn entries(&self, key: &str, n: usize, min: usize, max: usize) -> Result<(), ProtocolError> {
        if n < min || n > max {
            return Err(self.invalid(key, format!("must have {min} to {max} entries")));
        }
        Ok(())
    }
}

fn uint_item(obj: &Obj<'_>, path: &str, v: &Value) -> Result<u64, ProtocolError> {
    match v {
        Value::Uint(u) => Ok(*u),
        _ => Err(obj.wrong(path)),
    }
}

/// Check the fields of an endpoint message of type `ty` (already known, state and
/// capability already checked).
///
/// # Errors
/// `P0004` (fields, types) or `P0010` (limits).
pub fn decode(ty: &str, v: &Value) -> Result<Incoming, ProtocolError> {
    let Value::Map(map) = v else {
        return Err(ProtocolError::malformed("not a map"));
    };
    let obj = Obj { ty, map };
    match ty {
        "hello" => decode_hello(&obj),
        "stopped" => {
            obj.keys(&["at", "reason"], &["at", "reason"])?;
            let at = obj.uint("at")?;
            let reason = obj.text("reason")?;
            obj.range("at", at, 0, MAX_TIME)?;
            let event = match reason.as_str() {
                "event" => true,
                "horizon" => false,
                _ => return Err(obj.invalid("reason", "must be 'event' or 'horizon'")),
            };
            Ok(Incoming::Stopped { at, event })
        }
        "edge" => {
            obj.keys(&["t", "pin", "level"], &["t", "pin", "level"])?;
            let t = obj.uint("t")?;
            let pin = obj.text("pin")?;
            let level = obj.uint("level")?;
            obj.range("t", t, 0, MAX_TIME)?;
            obj.text_len("pin", &pin, 0, 256)?;
            let level = obj.bit("level", level)?;
            Ok(Incoming::Edge { t, pin, level })
        }
        "pwm" => decode_pwm(&obj),
        "pulses" => decode_pulses(&obj),
        "sample" => {
            obj.keys(&["id", "t", "pin"], &["id", "t", "pin"])?;
            let id = obj.uint("id")?;
            let t = obj.uint("t")?;
            let pin = obj.text("pin")?;
            obj.range("id", id, 0, u64::from(u32::MAX))?;
            obj.range("t", t, 0, MAX_TIME)?;
            obj.text_len("pin", &pin, 0, 256)?;
            Ok(Incoming::Sample { id, t, pin })
        }
        "uart" => decode_uart(&obj).map(Incoming::Uart),
        "checkpoint" | "restore" => {
            obj.keys(&["id", "at"], &["id", "at"])?;
            let id = obj.uint("id")?;
            let at = obj.uint("at")?;
            obj.range("id", id, 0, u64::from(u32::MAX))?;
            obj.range("at", at, 0, MAX_TIME)?;
            Ok(if ty == "checkpoint" {
                Incoming::Checkpoint { id, at }
            } else {
                Incoming::Restore { id, at }
            })
        }
        "power" => {
            obj.keys(
                &["t", "domain", "state", "clock_hz", "detail"],
                &["t", "domain", "state"],
            )?;
            let t = obj.uint("t")?;
            let domain = obj.text("domain")?;
            let state = obj.text("state")?;
            let clock = obj
                .get("clock_hz")
                .map(|_| obj.uint("clock_hz"))
                .transpose()?;
            let detail = obj.get("detail").map(|_| obj.text("detail")).transpose()?;
            for (k, s) in [("domain", &domain), ("state", &state)] {
                if s.is_empty() {
                    return Err(obj.invalid(k, "must not be empty"));
                }
                obj.text_len(k, s, 1, 32)?;
            }
            if clock == Some(0) {
                return Err(obj.invalid("clock_hz", "must be greater than 0"));
            }
            if let Some(d) = &detail {
                obj.text_len("detail", d, 0, 64)?;
            }
            obj.range("t", t, 0, MAX_TIME)?;
            Ok(Incoming::Power {
                t,
                domain,
                state,
                clock_hz: clock,
            })
        }
        "analog" => decode_analog(&obj),
        "bye" => decode_bye(&obj),
        // Types only the engine sends: the caller's state check rejects them first.
        other => Err(ProtocolError::unexpected(other, "running")),
    }
}

fn decode_analog(obj: &Obj<'_>) -> Result<Incoming, ProtocolError> {
    obj.keys(&["t", "pin", "on", "volts"], &["t", "pin", "on"])?;
    let t = obj.uint("t")?;
    let pin = obj.text("pin")?;
    let volts = if obj.bool("on")? {
        Some(obj.float("volts")?)
    } else if obj.get("volts").is_some() {
        return Err(ProtocolError::malformed(
            "unknown field 'volts' in 'analog'",
        ));
    } else {
        None
    };
    obj.range("t", t, 0, MAX_TIME)?;
    obj.text_len("pin", &pin, 0, 256)?;
    if volts.is_some_and(|v| !v.is_finite()) {
        return Err(obj.invalid("volts", "must be finite"));
    }
    Ok(Incoming::Analog { t, pin, volts })
}

fn decode_hello(obj: &Obj<'_>) -> Result<Incoming, ProtocolError> {
    obj.keys(
        &[
            "role",
            "protocol",
            "software",
            "capabilities",
            "selected",
            "targets",
            "timeout_ms",
        ],
        &["role", "protocol", "software", "capabilities"],
    )?;
    if obj.get("timeout_ms").is_some() {
        return Err(ProtocolError::malformed(
            "unknown field 'timeout_ms' in 'hello'",
        ));
    }
    obj.require("selected")?;
    obj.require("targets")?;
    let role = obj.text("role")?;
    let Some(Value::Map(protocol)) = obj.get("protocol") else {
        return Err(obj.wrong("protocol"));
    };
    let p = Obj {
        ty: "hello",
        map: protocol,
    };
    let (min, max) = (
        p.get("min")
            .map(|v| uint_item(obj, "protocol.min", v))
            .transpose()?
            .ok_or_else(|| obj.missing("protocol.min"))?,
        p.get("max")
            .map(|v| uint_item(obj, "protocol.max", v))
            .transpose()?
            .ok_or_else(|| obj.missing("protocol.max"))?,
    );
    let Some(Value::Map(software)) = obj.get("software") else {
        return Err(obj.wrong("software"));
    };
    let text_of = |m: &[(String, Value)], k: &str| -> Result<String, ProtocolError> {
        match m.iter().find(|(key, _)| key == k).map(|(_, v)| v) {
            Some(Value::Text(s)) => Ok(s.clone()),
            Some(_) => Err(obj.wrong(&format!("software.{k}"))),
            None => Err(obj.missing(&format!("software.{k}"))),
        }
    };
    let software = (text_of(software, "name")?, text_of(software, "version")?);
    let capabilities = obj
        .list("capabilities")?
        .iter()
        .enumerate()
        .map(|(i, c)| match c {
            Value::Text(s) => Ok(s.clone()),
            _ => Err(obj.wrong(&format!("capabilities[{i}]"))),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let selected = obj.uint("selected")?;
    let mut targets = Vec::new();
    for (i, t) in obj.list("targets")?.iter().enumerate() {
        let Value::Map(tm) = t else {
            return Err(obj.wrong(&format!("targets[{i}]")));
        };
        let to = Obj {
            ty: "hello",
            map: tm,
        };
        let field = |k: &str| format!("targets[{i}].{k}");
        let text = |k: &str| match to.get(k) {
            Some(Value::Text(s)) => Ok(s.clone()),
            Some(_) => Err(obj.wrong(&field(k))),
            None => Err(obj.missing(&field(k))),
        };
        let id = text("id")?;
        let name = text("name")?;
        let resolution_ps = match to.get("resolution_ps") {
            Some(Value::Uint(u)) => *u,
            Some(_) => return Err(obj.wrong(&field("resolution_ps"))),
            None => return Err(obj.missing(&field("resolution_ps"))),
        };
        let Some(Value::List(pins)) = to.get("pins") else {
            return Err(obj.wrong(&field("pins")));
        };
        let mut pin_infos = Vec::new();
        for (j, pin) in pins.iter().enumerate() {
            let path = format!("targets[{i}].pins[{j}]");
            let (Some(Value::Text(name)), Some(Value::List(modes))) =
                (pin.get("name"), pin.get("modes"))
            else {
                return Err(obj.wrong(&path));
            };
            let modes = modes
                .iter()
                .map(|m| match m {
                    Value::Text(s)
                        if matches!(s.as_str(), "out" | "in" | "adc" | "dac" | "touch") =>
                    {
                        Ok(s.clone())
                    }
                    _ => Err(obj.invalid(
                        &format!("{path}.modes"),
                        "must be 'out', 'in', 'adc', 'dac' or 'touch'",
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?;
            pin_infos.push(PinInfo {
                name: name.clone(),
                modes,
            });
        }
        if resolution_ps == 0 {
            return Err(obj.invalid(&field("resolution_ps"), "must be at least 1"));
        }
        obj.entries(&field("pins"), pin_infos.len(), 1, 1024)?;
        targets.push(TargetInfo {
            id,
            name,
            resolution_ps,
            pins: pin_infos,
        });
    }
    if role != "endpoint" {
        return Err(obj.invalid("role", "must equal 'endpoint'"));
    }
    if min > max {
        return Err(obj.invalid("protocol.min", format!("must be at most {max}")));
    }
    obj.entries("capabilities", capabilities.len(), 0, 32)?;
    obj.entries("targets", targets.len(), 1, 256)?;
    Ok(Incoming::Hello(EndpointHello {
        protocol: (min, max),
        selected,
        software,
        capabilities,
        targets,
    }))
}

fn decode_pwm(obj: &Obj<'_>) -> Result<Incoming, ProtocolError> {
    obj.keys(
        &[
            "t",
            "channel",
            "pin",
            "pin_n",
            "period_ps",
            "high_ps",
            "dead_ps",
            "polarity",
        ],
        &["t", "channel", "pin", "period_ps", "high_ps", "polarity"],
    )?;
    let t = obj.uint("t")?;
    let channel = obj.text("channel")?;
    let pin = obj.text("pin")?;
    let pin_n = obj.get("pin_n").map(|_| obj.text("pin_n")).transpose()?;
    let period_ps = obj.uint("period_ps")?;
    let high_ps = obj.uint("high_ps")?;
    let dead_ps = obj
        .get("dead_ps")
        .map(|_| obj.uint("dead_ps"))
        .transpose()?;
    let polarity = obj.text("polarity")?;
    obj.range("t", t, 0, MAX_TIME)?;
    obj.text_len("channel", &channel, 1, 64)?;
    obj.text_len("pin", &pin, 0, 256)?;
    if pin_n.as_ref() == Some(&pin) {
        return Err(obj.invalid("pin_n", "must differ from 'pin'"));
    }
    obj.range("period_ps", period_ps, 1, MAX_TIME)?;
    obj.range("high_ps", high_ps, 0, period_ps)?;
    let dead_ps = dead_ps.unwrap_or(0);
    obj.range("dead_ps", dead_ps, 0, period_ps / 2)?;
    let active_high = match polarity.as_str() {
        "high" => true,
        "low" => false,
        _ => return Err(obj.invalid("polarity", "must be 'high' or 'low'")),
    };
    Ok(Incoming::Pwm(Pwm {
        t,
        channel,
        pin,
        pin_n,
        period_ps,
        high_ps,
        dead_ps,
        active_high,
    }))
}

fn decode_pulses(obj: &Obj<'_>) -> Result<Incoming, ProtocolError> {
    let fields = ["t", "channel", "pin", "items", "idle"];
    obj.keys(&fields, &fields)?;
    let t = obj.uint("t")?;
    let channel = obj.text("channel")?;
    let pin = obj.text("pin")?;
    let mut raw = Vec::new();
    for (i, item) in obj.list("items")?.iter().enumerate() {
        let path = format!("items[{i}]");
        match item {
            Value::List(pair) if pair.len() == 2 => raw.push((
                uint_item(obj, &format!("{path}[0]"), &pair[0])?,
                uint_item(obj, &format!("{path}[1]"), &pair[1])?,
            )),
            _ => return Err(obj.wrong(&path)),
        }
    }
    let idle = obj.uint("idle")?;
    obj.range("t", t, 0, MAX_TIME)?;
    obj.text_len("channel", &channel, 1, 64)?;
    obj.text_len("pin", &pin, 0, 256)?;
    obj.entries("items", raw.len(), 1, 65_536)?;
    let mut items = Vec::with_capacity(raw.len());
    for (i, (level, d)) in raw.into_iter().enumerate() {
        let level = obj.bit(&format!("items[{i}][0]"), level)?;
        obj.range(&format!("items[{i}][1]"), d, 1, MAX_TIME)?;
        items.push((level, d));
    }
    let idle = obj.bit("idle", idle)?;
    Ok(Incoming::Pulses(Pulses {
        t,
        channel,
        pin,
        items,
        idle,
    }))
}

fn decode_uart(obj: &Obj<'_>) -> Result<Uart, ProtocolError> {
    let fields = ["t", "pin", "baud", "format", "data"];
    obj.keys(&fields, &fields)?;
    let t = obj.uint("t")?;
    let pin = obj.text("pin")?;
    let baud = obj.uint("baud")?;
    let format = obj.text("format")?;
    let data = obj
        .list("data")?
        .iter()
        .enumerate()
        .map(|(i, v)| uint_item(obj, &format!("data[{i}]"), v))
        .collect::<Result<Vec<_>, _>>()?;
    obj.range("t", t, 0, MAX_TIME)?;
    obj.text_len("pin", &pin, 0, 256)?;
    obj.range("baud", baud, 1, 100_000_000)?;
    let Some(format) = UartFormat::parse(&format) else {
        return Err(obj.invalid("format", "must be '8N1', '8E1', '8O1' or '8N2'"));
    };
    obj.entries("data", data.len(), 1, 4096)?;
    let mut bytes = Vec::with_capacity(data.len());
    for (i, d) in data.into_iter().enumerate() {
        obj.range(&format!("data[{i}]"), d, 0, 255)?;
        bytes.push(d as u8);
    }
    Ok(Uart {
        t,
        pin,
        baud,
        format,
        data: bytes,
    })
}

/// `P0014` text template check (DRAFT 9.13): `endpoint error: <code>: <message>`.
fn endpoint_error_text_ok(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("endpoint error: ") else {
        return false;
    };
    let Some((code, message)) = rest.split_once(": ") else {
        return false;
    };
    !code.is_empty()
        && !code.contains(':')
        && !code.chars().any(char::is_whitespace)
        && !message.is_empty()
}

fn decode_bye(obj: &Obj<'_>) -> Result<Incoming, ProtocolError> {
    obj.keys(&["reason", "code", "text"], &["reason"])?;
    let reason = obj.text("reason")?;
    match reason.as_str() {
        "done" => {
            for k in ["code", "text"] {
                if obj.get(k).is_some() {
                    return Err(ProtocolError::malformed(&format!(
                        "unknown field '{k}' in 'bye'"
                    )));
                }
            }
            Ok(Incoming::Bye(None))
        }
        "error" => {
            obj.require("code")?;
            obj.require("text")?;
            let code = obj.text("code")?;
            let text = obj.text("text")?;
            let known = code.len() == 5
                && code.starts_with("P00")
                && code[3..]
                    .parse::<u32>()
                    .is_ok_and(|n| (1..=14).contains(&n));
            if !known {
                return Err(obj.invalid("code", "must be a code P0001 to P0014"));
            }
            obj.text_len("text", &text, 0, 1024)?;
            if code == "P0014" && !endpoint_error_text_ok(&text) {
                return Err(obj.invalid(
                    "text",
                    "must match 'endpoint error: <endpoint code>: <message>'",
                ));
            }
            Ok(Incoming::Bye(Some((code, text))))
        }
        _ => Err(obj.invalid("reason", "must be 'done' or 'error'")),
    }
}

// ------------------------------------------------------------------- engine messages

/// Engine `hello`.
#[must_use]
pub fn hello(version: &str, timeout_ms: u64, capabilities: &[&str]) -> Value {
    Value::map(vec![
        ("type", Value::text("hello")),
        ("role", Value::text("engine")),
        (
            "protocol",
            Value::map(vec![
                ("min", Value::Uint(PROTOCOL_MIN)),
                ("max", Value::Uint(PROTOCOL_MAX)),
            ]),
        ),
        (
            "software",
            Value::map(vec![
                ("name", Value::text("lohuwika")),
                ("version", Value::text(version)),
            ]),
        ),
        (
            "capabilities",
            Value::List(capabilities.iter().map(|c| Value::text(c)).collect()),
        ),
        ("timeout_ms", Value::Uint(timeout_ms)),
    ])
}

/// One pin of `pinmap`: `(pin, node, mode, Some((v_il, v_ih)) for in and touch)`.
pub type PinmapEntry = (String, String, String, Option<(f64, f64)>);

/// `pinmap`.
#[must_use]
pub fn pinmap(target: &str, pins: &[PinmapEntry]) -> Value {
    let pins = pins
        .iter()
        .map(|(pin, node, mode, th)| {
            let mut m = vec![
                ("pin", Value::text(pin)),
                ("node", Value::text(node)),
                ("mode", Value::text(mode)),
            ];
            if let Some((lo, hi)) = th {
                m.push(("v_il", Value::Float(*lo)));
                m.push(("v_ih", Value::Float(*hi)));
            }
            Value::map(m)
        })
        .collect();
    Value::map(vec![
        ("type", Value::text("pinmap")),
        ("target", Value::text(target)),
        ("pins", Value::List(pins)),
    ])
}

/// `advance`.
#[must_use]
pub fn advance(until: u64) -> Value {
    Value::map(vec![
        ("type", Value::text("advance")),
        ("until", Value::Uint(until)),
    ])
}

/// Engine `edge` (input).
#[must_use]
pub fn edge(t: u64, pin: &str, level: bool) -> Value {
    Value::map(vec![
        ("type", Value::text("edge")),
        ("t", Value::Uint(t)),
        ("pin", Value::text(pin)),
        ("level", Value::Uint(u64::from(level))),
    ])
}

/// Engine `uart` (input).
#[must_use]
pub fn uart(u: &Uart) -> Value {
    Value::map(vec![
        ("type", Value::text("uart")),
        ("t", Value::Uint(u.t)),
        ("pin", Value::text(&u.pin)),
        ("baud", Value::Uint(u.baud)),
        ("format", Value::text(u.format.as_str())),
        (
            "data",
            Value::List(u.data.iter().map(|&b| Value::Uint(u64::from(b))).collect()),
        ),
    ])
}

/// `value` (answer to `sample`).
#[must_use]
pub fn value(id: u64, t: u64, pin: &str, volts: f64) -> Value {
    Value::map(vec![
        ("type", Value::text("value")),
        ("id", Value::Uint(id)),
        ("t", Value::Uint(t)),
        ("pin", Value::text(pin)),
        ("volts", Value::Float(volts)),
    ])
}

/// `checkpoint` or `restore` request.
#[must_use]
pub fn request(ty: &str, id: u64) -> Value {
    Value::map(vec![("type", Value::text(ty)), ("id", Value::Uint(id))])
}

/// `bye` `done`.
#[must_use]
pub fn bye_done() -> Value {
    Value::map(vec![
        ("type", Value::text("bye")),
        ("reason", Value::text("done")),
    ])
}

/// `bye` `error`.
#[must_use]
pub fn bye_error(e: &ProtocolError) -> Value {
    Value::map(vec![
        ("type", Value::text("bye")),
        ("reason", Value::text("error")),
        ("code", Value::text(e.code)),
        ("text", Value::text(&e.text)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::from_json;

    fn msg(json: &str) -> Result<Incoming, ProtocolError> {
        let v = from_json(json.as_bytes()).map_err(ProtocolError::malformed)?;
        let ty = message_type(&v)?.to_owned();
        decode(&ty, &v)
    }

    fn err(json: &str) -> String {
        match msg(json) {
            Err(e) => format!("{} {}", e.code, e.text),
            Ok(m) => format!("accepted {m:?}"),
        }
    }

    #[test]
    fn draft_examples_decode() {
        assert_eq!(
            msg(r#"{"type":"edge","t":250000000,"pin":"PB5","level":1}"#),
            Ok(Incoming::Edge {
                t: 250_000_000,
                pin: "PB5".into(),
                level: true
            })
        );
        assert_eq!(
            msg(r#"{"type":"stopped","at":250000000,"reason":"event"}"#),
            Ok(Incoming::Stopped {
                at: 250_000_000,
                event: true
            })
        );
        let hello = msg(
            r#"{"type":"hello","role":"endpoint","protocol":{"min":0,"max":0},"selected":0,"software":{"name":"lohuwika-emu","version":"0.2.0"},"capabilities":["pwm","sample","uart"],"targets":[{"id":"scripted","name":"Scripted test microcontroller","resolution_ps":62500,"pins":[{"name":"PB5","modes":["out"]},{"name":"PD2","modes":["in"]},{"name":"PC0","modes":["adc","in"]}]}]}"#,
        );
        let Ok(Incoming::Hello(h)) = hello else {
            panic!("{hello:?}")
        };
        assert_eq!(h.targets[0].pins[2].modes, ["adc", "in"]);
        assert_eq!(h.targets[0].resolution_ps, 62500);
        assert!(matches!(
            msg(
                r#"{"type":"pwm","t":500000000,"channel":"timer1_a","pin":"PB5","period_ps":40000000,"high_ps":10000000,"polarity":"high"}"#
            ),
            Ok(Incoming::Pwm(_))
        ));
        assert!(matches!(
            msg(
                r#"{"type":"pulses","t":750000000,"channel":"rmt0","pin":"PB5","items":[[1,400000],[0,850000],[1,800000],[0,450000]],"idle":0}"#
            ),
            Ok(Incoming::Pulses(_))
        ));
        assert!(matches!(
            msg(
                r#"{"type":"uart","t":800000000,"pin":"PB5","baud":115200,"format":"8N1","data":[72,105,10]}"#
            ),
            Ok(Incoming::Uart(_))
        ));
        assert_eq!(
            msg(
                r#"{"type":"bye","reason":"error","code":"P0014","text":"endpoint error: EMU012: ADC channel 0 has no mapped node"}"#
            ),
            Ok(Incoming::Bye(Some((
                "P0014".into(),
                "endpoint error: EMU012: ADC channel 0 has no mapped node".into()
            ))))
        );
    }

    // Texts of DRAFT section 10 and 9.13.
    #[test]
    fn faults_give_the_draft_texts() {
        assert_eq!(
            err(r#"{"type":"edge","t":300000000,"pin":"PB5"}"#),
            "P0004 malformed frame: missing field 'level' in 'edge'"
        );
        assert_eq!(
            err(r#"{"type":"edge","t":300000000,"pin":"PB5","level":2}"#),
            "P0010 invalid value for 'level' in 'edge': must be 0 or 1"
        );
        assert_eq!(
            err(r#"{"type":"edge","t":3.5,"pin":"PB5","level":1}"#),
            "P0004 malformed frame: field 't' in 'edge' has wrong type"
        );
        assert_eq!(
            err(r#"{"type":"edge","t":3,"pin":"PB5","level":1,"x":1}"#),
            "P0004 malformed frame: unknown field 'x' in 'edge'"
        );
        assert_eq!(err(r#"[1]"#), "P0004 malformed frame: not a map");
        assert_eq!(
            err(r#"{"t":1}"#),
            "P0004 malformed frame: missing field 'type'"
        );
        assert_eq!(
            err(r#"{"type":"jump"}"#),
            "P0004 malformed frame: unknown message type 'jump'"
        );
        assert_eq!(
            err(r#"{"type":"bye","reason":"error","code":"P0014","text":"endpoint error: EMU012"}"#),
            "P0010 invalid value for 'text' in 'bye': must match 'endpoint error: <endpoint code>: <message>'"
        );
        assert_eq!(
            err(r#"{"type":"bye","reason":"error","code":"P0014"}"#),
            "P0004 malformed frame: missing field 'text' in 'bye'"
        );
        assert_eq!(
            err(r#"{"type":"bye","reason":"error","code":"P0099","text":"x"}"#),
            "P0010 invalid value for 'code' in 'bye': must be a code P0001 to P0014"
        );
        assert_eq!(
            err(r#"{"type":"stopped","at":5,"reason":"tired"}"#),
            "P0010 invalid value for 'reason' in 'stopped': must be 'event' or 'horizon'"
        );
        assert_eq!(
            err(r#"{"type":"power","t":1000,"domain":"","state":"active"}"#),
            "P0010 invalid value for 'domain' in 'power': must not be empty"
        );
        assert_eq!(
            err(r#"{"type":"power","t":1000,"domain":"cpu","state":"active","clock_hz":0}"#),
            "P0010 invalid value for 'clock_hz' in 'power': must be greater than 0"
        );
        assert_eq!(
            err(r#"{"type":"uart","t":1,"pin":"TX","baud":0,"format":"8N1","data":[1]}"#),
            "P0010 invalid value for 'baud' in 'uart': must be at least 1"
        );
        assert_eq!(
            err(r#"{"type":"uart","t":1,"pin":"TX","baud":9600,"format":"7N1","data":[1]}"#),
            "P0010 invalid value for 'format' in 'uart': must be '8N1', '8E1', '8O1' or '8N2'"
        );
        assert_eq!(
            err(
                r#"{"type":"pwm","t":1,"channel":"c","pin":"A","period_ps":10,"high_ps":11,"polarity":"high"}"#
            ),
            "P0010 invalid value for 'high_ps' in 'pwm': must be at most 10"
        );
        assert_eq!(
            err(
                r#"{"type":"hello","role":"engine","protocol":{"min":0,"max":0},"selected":0,"software":{"name":"x","version":"1"},"capabilities":[],"targets":[{"id":"a","name":"A","resolution_ps":1,"pins":[{"name":"P","modes":["out"]}]}]}"#
            ),
            "P0010 invalid value for 'role' in 'hello': must equal 'endpoint'"
        );
        assert_eq!(
            err(
                r#"{"type":"hello","role":"endpoint","protocol":{"min":0,"max":0},"software":{"name":"x","version":"1"},"capabilities":[],"targets":[]}"#
            ),
            "P0004 malformed frame: missing field 'selected' in 'hello'"
        );
    }

    #[test]
    fn engine_messages_have_the_draft_form() {
        assert_eq!(
            crate::value::to_json(&hello("0.4.0", 10000, &offered(false))),
            r#"{"capabilities":["pwm","pulses","uart","sample","checkpoint"],"protocol":{"max":0,"min":0},"role":"engine","software":{"name":"lohuwika","version":"0.4.0"},"timeout_ms":10000,"type":"hello"}"#
        );
        assert_eq!(
            crate::value::to_json(&pinmap(
                "scripted",
                &[
                    ("PB5".into(), "led_anode".into(), "out".into(), None),
                    ("PD2".into(), "button".into(), "in".into(), Some((1.5, 3.0)))
                ]
            )),
            r#"{"pins":[{"mode":"out","node":"led_anode","pin":"PB5"},{"mode":"in","node":"button","pin":"PD2","v_ih":3.0,"v_il":1.5}],"target":"scripted","type":"pinmap"}"#
        );
    }
}
