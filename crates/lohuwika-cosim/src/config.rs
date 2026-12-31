// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Co-simulation config file (`--cosim <file.toml>`, R1 of LoHuWiKa#057). Format:
//! `docs/api/cosim.md`.

use lohuwika_libformat::toml::{self, Node, Pos, Table};

use crate::protocol::UartFormat;
use crate::transport::{Address, Encoding};

/// Default `T_REPLY` (DRAFT 3.3).
pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;
/// Default `t_edge`: 1 ns, about an MCU pin. An ideal step into a diode can leave Newton
/// without a solution (057: 3.3 V, 330 Ohm, LED failed at dt 1e-13 s).
pub const DEFAULT_T_EDGE: f64 = 1e-9;

/// Pin direction seen from the endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Endpoint drives the net.
    Out,
    /// Engine reports threshold crossings (or UART bytes).
    In,
    /// Endpoint samples the net voltage.
    Adc,
    /// Endpoint sets a free voltage (LoHuWiKa#243).
    Dac,
    /// Engine reports a touch: threshold crossings as for `In` (LoHuWiKa#243).
    Touch,
}

impl Mode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Out => "out",
            Self::In => "in",
            Self::Adc => "adc",
            Self::Dac => "dac",
            Self::Touch => "touch",
        }
    }

    /// The engine watches the net with thresholds and sends the crossings.
    #[must_use]
    pub fn has_thresholds(self) -> bool {
        matches!(self, Self::In | Self::Touch)
    }

    /// The endpoint drives the net.
    #[must_use]
    pub fn drives(self) -> bool {
        matches!(self, Self::Out | Self::Dac)
    }
}

/// One `[[endpoint.pin]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PinConfig {
    pub pin: String,
    pub net: String,
    pub mode: Mode,
    /// `out`: `v_low`, `v_high`; `out` and `dac`: `r_out`.
    pub v_low: f64,
    pub v_high: f64,
    pub r_out: f64,
    /// `out`, `dac`: length of a change in seconds (optional `t_edge`, default
    /// [`DEFAULT_T_EDGE`]).
    pub t_edge: f64,
    /// `in`, `touch`: hysteresis thresholds.
    pub threshold_low: f64,
    pub threshold_high: f64,
    /// `in`: decode UART at this baud rate instead of sending edges.
    pub uart_baud: Option<u64>,
    pub uart_format: UartFormat,
    /// Line of the `[[endpoint.pin]]` header.
    pub line: usize,
}

/// One `[[endpoint]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct EndpointConfig {
    pub name: String,
    pub address_text: String,
    pub address: Address,
    pub timeout_ms: u64,
    pub encoding: Encoding,
    pub target: Option<String>,
    /// Library part of the netlist whose supply current follows the `power` messages, lower
    /// case (LoHuWiKa#106).
    pub part: Option<String>,
    pub pins: Vec<PinConfig>,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub endpoints: Vec<EndpointConfig>,
}

/// Error with its position; shown as `<file>:<line>:<col>: <message>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

fn at(pos: Pos, message: String) -> ConfigError {
    ConfigError {
        line: pos.line,
        col: pos.col,
        message,
    }
}

const ENDPOINT_KEYS: [&str; 7] = [
    "name",
    "address",
    "timeout_ms",
    "encoding",
    "target",
    "part",
    "pin",
];
const PIN_KEYS: [&str; 11] = [
    "pin",
    "net",
    "mode",
    "v_high",
    "v_low",
    "r_out",
    "t_edge",
    "threshold_low",
    "threshold_high",
    "uart_baud",
    "uart_format",
];
/// Keys only for `mode = "out"`.
const LEVEL_KEYS: [&str; 2] = ["v_high", "v_low"];
/// Keys only for modes that drive the net.
const DRIVE_KEYS: [&str; 2] = ["r_out", "t_edge"];
/// Keys only for modes with thresholds.
const THRESHOLD_KEYS: [&str; 2] = ["threshold_low", "threshold_high"];
/// Keys only for `mode = "in"`.
const UART_KEYS: [&str; 2] = ["uart_baud", "uart_format"];

/// Key access of one table with positions.
struct Tab<'a> {
    t: &'a Table,
    what: &'a str,
}

impl<'a> Tab<'a> {
    fn check_keys(&self, allowed: &[&str]) -> Result<(), ConfigError> {
        for e in &self.t.entries {
            if !allowed.contains(&e.key.as_str()) {
                return Err(at(
                    e.key_span.start,
                    format!("unknown key '{}' in {}", e.key, self.what),
                ));
            }
        }
        Ok(())
    }

    fn node(&self, key: &str) -> Result<&'a Node, ConfigError> {
        self.t.get(key).ok_or_else(|| {
            at(
                self.t.span.start,
                format!("missing key '{key}' in {}", self.what),
            )
        })
    }

    fn wrong(&self, n: &Node, key: &str, want: &str) -> ConfigError {
        at(
            n.span.start,
            format!("'{key}' must be {want}, got {}", n.type_name()),
        )
    }

    fn text(&self, key: &str) -> Result<String, ConfigError> {
        let n = self.node(key)?;
        n.as_str()
            .map(str::to_owned)
            .ok_or_else(|| self.wrong(n, key, "a string"))
    }

    fn opt_text(&self, key: &str) -> Result<Option<String>, ConfigError> {
        self.t.get(key).map(|_| self.text(key)).transpose()
    }

    fn float(&self, key: &str) -> Result<f64, ConfigError> {
        let n = self.node(key)?;
        let v = n.as_f64().ok_or_else(|| self.wrong(n, key, "a number"))?;
        if !v.is_finite() {
            return Err(at(n.span.start, format!("'{key}' must be finite")));
        }
        Ok(v)
    }

    fn uint(&self, key: &str, min: u64, max: u64) -> Result<u64, ConfigError> {
        let n = self.node(key)?;
        let v = n
            .as_i64()
            .filter(|_| n.is_integer())
            .ok_or_else(|| self.wrong(n, key, "an integer"))?;
        match u64::try_from(v) {
            Ok(u) if (min..=max).contains(&u) => Ok(u),
            _ => Err(at(
                n.span.start,
                format!("'{key}' must be {min} to {max}, got {v}"),
            )),
        }
    }

    fn pos(&self, key: &str) -> Pos {
        self.t.get(key).map_or(self.t.span.start, |n| n.span.start)
    }

    fn only_for(&self, keys: &[&str], mode: Mode) -> Result<(), ConfigError> {
        for k in keys {
            if let Some(e) = self.t.entry(k) {
                return Err(at(
                    e.key_span.start,
                    format!("key '{k}' is not allowed for mode '{}'", mode.as_str()),
                ));
            }
        }
        Ok(())
    }
}

fn tables<'a>(node: &'a Node, key: &str) -> Result<Vec<&'a Table>, ConfigError> {
    let wrong = || {
        at(
            node.span.start,
            format!("'{key}' must be an array of tables [[{key}]]"),
        )
    };
    let items = node.as_array().ok_or_else(wrong)?;
    items
        .iter()
        .map(|n| n.as_table().ok_or_else(wrong))
        .collect()
}

/// Parse the text of a config file.
///
/// # Errors
/// First problem with its position.
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let root = toml::parse(text).map_err(|e| at(e.pos, e.message))?;
    let top = Tab {
        t: &root,
        what: "the file",
    };
    top.check_keys(&["endpoint"])?;
    let Some(list) = root.get("endpoint") else {
        return Err(at(
            Pos { line: 1, col: 1 },
            "no [[endpoint]] in the file".into(),
        ));
    };
    let mut endpoints: Vec<EndpointConfig> = Vec::new();
    for t in tables(list, "endpoint")? {
        let e = Tab {
            t,
            what: "[[endpoint]]",
        };
        e.check_keys(&ENDPOINT_KEYS)?;
        let name = e.text("name")?;
        if name.is_empty() {
            return Err(at(e.pos("name"), "'name' must not be empty".into()));
        }
        if endpoints.iter().any(|x| x.name == name) {
            return Err(at(
                e.pos("name"),
                format!("endpoint name '{name}' used twice"),
            ));
        }
        let address_text = e.text("address")?;
        let address = Address::parse(&address_text).map_err(|m| at(e.pos("address"), m))?;
        let timeout_ms = if t.contains("timeout_ms") {
            e.uint("timeout_ms", 100, 3_600_000)?
        } else {
            DEFAULT_TIMEOUT_MS
        };
        let encoding = match e.opt_text("encoding")? {
            None => Encoding::Cbor,
            Some(s) => Encoding::parse(&s).ok_or_else(|| {
                at(
                    e.pos("encoding"),
                    format!("'encoding' must be 'cbor' or 'json', got '{s}'"),
                )
            })?,
        };
        let target = e.opt_text("target")?;
        let part = e.opt_text("part")?.map(|p| p.to_ascii_lowercase());
        if part.is_some() && endpoints.iter().any(|x| x.part == part) {
            return Err(at(
                e.pos("part"),
                "'part' is tied to another endpoint already".into(),
            ));
        }
        let mut pins: Vec<PinConfig> = Vec::new();
        let pin_tables = match t.get("pin") {
            Some(n) => tables(n, "endpoint.pin")?,
            None => Vec::new(),
        };
        if pin_tables.is_empty() {
            return Err(at(
                t.span.start,
                format!("endpoint '{name}' has no [[endpoint.pin]]"),
            ));
        }
        if pin_tables.len() > 1024 {
            return Err(at(
                t.span.start,
                format!("endpoint '{name}' has more than 1024 pins"),
            ));
        }
        for pt in pin_tables {
            let p = Tab {
                t: pt,
                what: "[[endpoint.pin]]",
            };
            p.check_keys(&PIN_KEYS)?;
            let pin = p.text("pin")?;
            if pins.iter().any(|x| x.pin == pin) {
                return Err(at(
                    p.pos("pin"),
                    format!("pin '{pin}' mapped twice in endpoint '{name}'"),
                ));
            }
            let net = p.text("net")?;
            let mode_text = p.text("mode")?;
            let mode = match mode_text.as_str() {
                "out" => Mode::Out,
                "in" => Mode::In,
                "adc" => Mode::Adc,
                "dac" => Mode::Dac,
                "touch" => Mode::Touch,
                other => {
                    return Err(at(
                        p.pos("mode"),
                        format!(
                            "'mode' must be 'out', 'in', 'adc', 'dac' or 'touch', got '{other}'"
                        ),
                    ))
                }
            };
            let mut cfg = PinConfig {
                pin,
                net,
                mode,
                v_low: 0.0,
                v_high: 0.0,
                r_out: 0.0,
                t_edge: DEFAULT_T_EDGE,
                threshold_low: 0.0,
                threshold_high: 0.0,
                uart_baud: None,
                uart_format: UartFormat::N1,
                line: pt.span.start.line,
            };
            if mode != Mode::Out {
                p.only_for(&LEVEL_KEYS, mode)?;
            }
            if !mode.drives() {
                p.only_for(&DRIVE_KEYS, mode)?;
            }
            if !mode.has_thresholds() {
                p.only_for(&THRESHOLD_KEYS, mode)?;
            }
            if mode != Mode::In {
                p.only_for(&UART_KEYS, mode)?;
            }
            if mode == Mode::Out {
                cfg.v_high = p.float("v_high")?;
                cfg.v_low = p.float("v_low")?;
            }
            if mode.drives() {
                cfg.r_out = p.float("r_out")?;
                if cfg.r_out <= 0.0 {
                    return Err(at(p.pos("r_out"), "'r_out' must be greater than 0".into()));
                }
                if pt.contains("t_edge") {
                    cfg.t_edge = p.float("t_edge")?;
                    if cfg.t_edge < 0.0 {
                        return Err(at(p.pos("t_edge"), "'t_edge' must be at least 0".into()));
                    }
                }
            }
            if mode.has_thresholds() {
                cfg.threshold_low = p.float("threshold_low")?;
                cfg.threshold_high = p.float("threshold_high")?;
                if cfg.threshold_low >= cfg.threshold_high {
                    return Err(at(
                        p.pos("threshold_high"),
                        "'threshold_low' must be less than 'threshold_high'".into(),
                    ));
                }
            }
            if pt.contains("uart_baud") {
                cfg.uart_baud = Some(p.uint("uart_baud", 1, 100_000_000)?);
            }
            if let Some(f) = p.opt_text("uart_format")? {
                if cfg.uart_baud.is_none() {
                    return Err(at(
                        p.pos("uart_format"),
                        "'uart_format' needs 'uart_baud'".into(),
                    ));
                }
                cfg.uart_format = UartFormat::parse(&f).ok_or_else(|| {
                    at(
                        p.pos("uart_format"),
                        format!("'uart_format' must be '8N1', '8E1', '8O1' or '8N2', got '{f}'"),
                    )
                })?;
            }
            pins.push(cfg);
        }
        endpoints.push(EndpointConfig {
            name,
            address_text,
            address,
            timeout_ms,
            encoding,
            target,
            part,
            pins,
        });
    }
    if endpoints.is_empty() {
        return Err(at(list.span.start, "no [[endpoint]] in the file".into()));
    }
    Ok(Config { endpoints })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
[[endpoint]]
name = "u1"
address = "tcp:127.0.0.1:4000"
timeout_ms = 500
encoding = "json"

[[endpoint.pin]]
pin = "PB5"
net = "led"
mode = "out"
v_high = 3.3
v_low = 0
r_out = 25

[[endpoint.pin]]
pin = "PD0"
net = "rx"
mode = "in"
threshold_low = 1.0
threshold_high = 2.3
uart_baud = 115200
"#;

    #[test]
    fn good_file() {
        let c = parse(GOOD).unwrap_or_else(|e| panic!("{e:?}"));
        let e = &c.endpoints[0];
        assert_eq!(e.name, "u1");
        assert_eq!(e.timeout_ms, 500);
        assert_eq!(e.encoding, Encoding::Json);
        assert_eq!(e.pins[0].r_out, 25.0);
        assert_eq!(e.pins[0].t_edge, DEFAULT_T_EDGE);
        let c = parse(&GOOD.replace("r_out = 25", "r_out = 25\nt_edge = 0")).expect("t_edge 0");
        assert_eq!(c.endpoints[0].pins[0].t_edge, 0.0);
        assert_eq!(e.pins[0].line, 8);
        assert_eq!(e.pins[1].uart_baud, Some(115_200));
        assert_eq!(e.pins[1].uart_format, UartFormat::N1);
    }

    fn fault(text: &str) -> String {
        match parse(text) {
            Ok(_) => "accepted".into(),
            Err(e) => format!("{}:{}: {}", e.line, e.col, e.message),
        }
    }

    #[test]
    fn faults_name_line_and_key() {
        assert_eq!(
            fault(&GOOD.replace("address = \"tcp:127.0.0.1:4000\"\n", "")),
            "2:1: missing key 'address' in [[endpoint]]"
        );
        assert_eq!(
            fault(&GOOD.replace("r_out = 25", "")),
            "8:1: missing key 'r_out' in [[endpoint.pin]]"
        );
        assert_eq!(
            fault(&GOOD.replace("r_out = 25", "r_out = 0")),
            "14:9: 'r_out' must be greater than 0"
        );
        assert_eq!(
            fault(&GOOD.replace("r_out = 25", "r_out = 25\nt_edge = -1e-9")),
            "15:10: 't_edge' must be at least 0"
        );
        assert_eq!(
            fault(&GOOD.replace("timeout_ms = 500", "timeout_ms = 50")),
            "5:14: 'timeout_ms' must be 100 to 3600000, got 50"
        );
        // TC-243-1: LoHuWiKa#243 R4 adds the modes `dac` and `touch`.
        assert_eq!(
            fault(&GOOD.replace("mode = \"out\"", "mode = \"bidir\"")),
            "11:8: 'mode' must be 'out', 'in', 'adc', 'dac' or 'touch', got 'bidir'"
        );
        assert_eq!(
            fault(&GOOD.replace("threshold_low = 1.0", "threshold_low = 2.5")),
            "21:18: 'threshold_low' must be less than 'threshold_high'"
        );
        assert_eq!(
            fault(&GOOD.replace("r_out = 25", "r_out = 25\nuart_baud = 9600")),
            "15:1: key 'uart_baud' is not allowed for mode 'out'"
        );
        assert_eq!(
            fault(&GOOD.replace("encoding = \"json\"", "colour = 1")),
            "6:1: unknown key 'colour' in [[endpoint]]"
        );
        assert_eq!(
            fault(&GOOD.replace("tcp:127.0.0.1:4000", "tcp:192.0.2.1:4000")),
            "4:11: address 'tcp:192.0.2.1:4000': only loopback hosts 127.0.0.1, [::1] and localhost"
        );
        assert_eq!(fault(""), "1:1: no [[endpoint]] in the file");
        assert_eq!(
            fault("[[endpoint]]\nname = \"u1\"\naddress = \"unix:/x\"\n"),
            "1:1: endpoint 'u1' has no [[endpoint.pin]]"
        );
        assert_eq!(
            fault(&GOOD.replace("pin = \"PD0\"", "pin = \"PB5\"")),
            "17:7: pin 'PB5' mapped twice in endpoint 'u1'"
        );
        assert_eq!(
            fault(&GOOD.replace("v_high = 3.3", "v_high = \"3.3\"")),
            "12:10: 'v_high' must be a number, got a string"
        );
        assert!(
            fault("[[endpoint]\n").starts_with("1:"),
            "{}",
            fault("[[endpoint]\n")
        );
    }

    #[test]
    fn integer_limits_are_part_of_the_range() {
        for ms in ["100", "3600000"] {
            let c = parse(&GOOD.replace("timeout_ms = 500", &format!("timeout_ms = {ms}")));
            assert_eq!(c.expect(ms).endpoints[0].timeout_ms.to_string(), ms);
        }
        for (from, to, want) in [
            (
                "timeout_ms = 500",
                "timeout_ms = 3600001",
                "5:14: 'timeout_ms' must be 100 to 3600000, got 3600001",
            ),
            (
                "timeout_ms = 500",
                "timeout_ms = 500.5",
                "5:14: 'timeout_ms' must be an integer, got a float",
            ),
            (
                "uart_baud = 115200",
                "uart_baud = 0",
                "22:13: 'uart_baud' must be 1 to 100000000, got 0",
            ),
        ] {
            assert_eq!(fault(&GOOD.replace(from, to)), want, "{to}");
        }
    }

    #[test]
    fn a_wrong_value_is_named_with_its_place() {
        for (from, to, want) in [
            (
                "name = \"u1\"",
                "name = \"\"",
                "3:8: 'name' must not be empty",
            ),
            (
                "encoding = \"json\"",
                "encoding = \"xml\"",
                "6:12: 'encoding' must be 'cbor' or 'json', got 'xml'",
            ),
            (
                "v_high = 3.3",
                "v_high = inf",
                "12:10: 'v_high' must be finite",
            ),
            (
                "uart_baud = 115200",
                "uart_format = \"8N1\"",
                "22:15: 'uart_format' needs 'uart_baud'",
            ),
            (
                "uart_baud = 115200",
                "uart_baud = 9600\nuart_format = \"7N1\"",
                "23:15: 'uart_format' must be '8N1', '8E1', '8O1' or '8N2', got '7N1'",
            ),
        ] {
            assert_eq!(fault(&GOOD.replace(from, to)), want, "{to}");
        }
    }

    #[test]
    fn equal_thresholds_are_refused() {
        assert_eq!(
            fault(&GOOD.replace("threshold_low = 1.0", "threshold_low = 2.3")),
            "21:18: 'threshold_low' must be less than 'threshold_high'"
        );
    }

    #[test]
    fn two_endpoints_need_their_own_name_and_part() {
        let one = |name: &str, part: &str| {
            format!(
                "[[endpoint]]\nname = \"{name}\"\naddress = \"unix:/x\"\npart = \"{part}\"\n\
                 [[endpoint.pin]]\npin = \"A\"\nnet = \"a\"\nmode = \"adc\"\n"
            )
        };
        let c = parse(&(one("a", "U1") + &one("b", "U2"))).expect("two");
        // The part name is kept in lower case.
        assert_eq!(c.endpoints[1].part.as_deref(), Some("u2"));
        assert_eq!(
            fault(&(one("a", "U1") + &one("a", "U2"))),
            "10:8: endpoint name 'a' used twice"
        );
        assert_eq!(
            fault(&(one("a", "U1") + &one("b", "u1"))),
            "12:8: 'part' is tied to another endpoint already"
        );
    }

    #[test]
    fn an_endpoint_takes_1024_pins_and_no_more() {
        let file = |n: usize| {
            let mut s = "[[endpoint]]\nname = \"a\"\naddress = \"unix:/x\"\n".to_owned();
            for i in 0..n {
                s += &format!("[[endpoint.pin]]\npin = \"P{i}\"\nnet = \"n\"\nmode = \"adc\"\n");
            }
            s
        };
        assert_eq!(
            parse(&file(1024)).expect("1024").endpoints[0].pins.len(),
            1024
        );
        assert_eq!(
            fault(&file(1025)),
            "1:1: endpoint 'a' has more than 1024 pins"
        );
    }
}
