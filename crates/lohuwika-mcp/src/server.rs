// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! MCP dispatcher, independent of the transport: one JSON-RPC message in, at most one out.
//! Methods: `initialize`, `ping`, `tools/list`, `tools/call`; notifications are accepted
//! and not answered.

use crate::error::McpError;
use crate::kicad::{Edition, KicadClient, KicadStatus};
use crate::lock;
use crate::lohuwika::{self, LohuwikaStatus};
use crate::tools::{Component, Level, Levels, Tool};
use lohuwika_trace::Trace;
use serde_json::{json, Map, Value};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// MCP protocol versions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Log callback for one line on the server log (stderr). Never gets tokens or arguments.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// Settings of a server.
#[derive(Clone)]
pub struct Config {
    /// Permission levels of the session.
    pub levels: Levels,
    /// How to reach KiCad.
    pub kicad: KicadClient,
    /// `LOHUWIKA_BIN`.
    pub lohuwika_bin: Option<OsString>,
    /// `PATH` used to find `lohuwika`.
    pub path: Option<OsString>,
    /// Trace (LoHuWiKa#045); [`Trace::off`] by default.
    pub trace: Trace,
    /// Server log.
    pub log: Log,
}

impl Config {
    /// Levels `read`, KiCad and LoHuWiKa from the environment, trace off, no log.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            levels: Levels::default_read(),
            kicad: KicadClient::from_env(None),
            lohuwika_bin: std::env::var_os("LOHUWIKA_BIN"),
            path: std::env::var_os("PATH"),
            trace: Trace::off(),
            log: Arc::new(|_| {}),
        }
    }
}

/// What tools may use.
pub struct Context {
    /// KiCad client.
    pub kicad: KicadClient,
    /// Levels of the session.
    pub levels: Levels,
    lohuwika_bin: Option<OsString>,
    path: Option<OsString>,
    lohuwika: Mutex<Option<LohuwikaStatus>>,
}

impl Context {
    /// LoHuWiKa check. A good result is kept; otherwise (and with `refresh`) it runs again.
    pub fn lohuwika_status(&self, refresh: bool) -> LohuwikaStatus {
        let mut cached = lock(&self.lohuwika);
        if !refresh {
            if let Some(s @ LohuwikaStatus::Ok { .. }) = &*cached {
                return s.clone();
            }
        }
        let s = match lohuwika::find(self.lohuwika_bin.as_ref(), self.path.as_ref()) {
            Ok(bin) => lohuwika::check(&bin, VERSION),
            Err(t) => LohuwikaStatus::NotFound(t),
        };
        *cached = Some(s.clone());
        s
    }

    /// Path of a compatible `lohuwika`.
    ///
    /// # Errors
    /// The LoHuWiKa problem as tool error.
    pub fn lohuwika_bin(&self) -> Result<PathBuf, McpError> {
        match self.lohuwika_status(false) {
            LohuwikaStatus::Ok { path, .. } => Ok(path),
            LohuwikaStatus::NotFound(t) => Err(McpError::component_unavailable(t)),
            LohuwikaStatus::Incompatible { text, .. } => Err(McpError::component_incompatible(
                format!("component incompatible: {text}"),
            )),
            LohuwikaStatus::Error(t) => Err(McpError::lohuwika_error(t)),
        }
    }

    /// Fail unless `c` is usable.
    ///
    /// # Errors
    /// The problem of the component as tool error.
    pub fn require(&self, c: Component) -> Result<(), McpError> {
        match c {
            Component::Lohuwika => self.lohuwika_bin().map(|_| ()),
            Component::Kicad => match self.kicad.status() {
                KicadStatus::Ok { .. } => Ok(()),
                KicadStatus::NotRunning => {
                    Err(McpError::component_unavailable(crate::kicad::NOT_RUNNING))
                }
                KicadStatus::Unsupported(v) => Err(McpError::component_incompatible(format!(
                    "component incompatible: {}",
                    crate::kicad::unsupported_text(&v)
                ))),
                KicadStatus::Error(e) => Err(e.into()),
            },
        }
    }

    /// Answer of `get_status`: every component, fresh checks.
    #[must_use]
    pub fn status(&self) -> Value {
        let mut problems = Vec::new();
        let k = self.kicad.status();
        let kicad = match &k {
            KicadStatus::Ok { version, edition } => {
                let fork = match edition {
                    Edition::Fork(f) => json!({
                        "name": f.name,
                        "version": f.version,
                        "kicad_version": f.kicad_version,
                        "event_protocol": f.event_protocol,
                    }),
                    _ => Value::Null,
                };
                json!({
                    "status": "ok",
                    "message": k.message(),
                    "version": version.short(),
                    "full_version": version.full,
                    "fork": matches!(edition, Edition::Fork(_)),
                    "fork_info": fork,
                    "features": k.features(),
                })
            }
            KicadStatus::NotRunning => json!({
                "status": "not_running", "message": k.message(), "features": [],
            }),
            KicadStatus::Unsupported(v) => {
                problems.push(k.message());
                json!({
                    "status": "incompatible", "message": k.message(), "version": v.short(),
                    "full_version": v.full, "supported": crate::kicad::SUPPORTED_RANGE,
                    "features": [],
                })
            }
            KicadStatus::Error(_) => json!({
                "status": "error", "message": k.message(), "features": [],
            }),
        };
        let l = self.lohuwika_status(true);
        let lohuwika = match &l {
            LohuwikaStatus::Ok { version, api, .. } => json!({
                "status": "ok", "message": l.message(), "version": version, "api": api,
            }),
            LohuwikaStatus::NotFound(_) => json!({"status": "not_found", "message": l.message()}),
            LohuwikaStatus::Incompatible { version, api, .. } => {
                problems.push(l.message());
                json!({
                    "status": "incompatible", "message": l.message(), "version": version,
                    "api": api,
                })
            }
            LohuwikaStatus::Error(_) => json!({"status": "error", "message": l.message()}),
        };
        json!({
            "lohuwika_mcp": {
                "version": VERSION,
                "lohuwika_api": lohuwika::EXPECTED_API,
                "kicad_supported": crate::kicad::SUPPORTED_RANGE,
            },
            "kicad": kicad,
            "lohuwika": lohuwika,
            "studio": {"status": "not_checked", "message": "no version check yet (studio#007)"},
            "emu": {"status": "not_checked", "message": "no version check yet (emu#003)"},
            "events": if matches!(k, KicadStatus::Ok { .. }) {
                crate::activity::poll::SOURCE
            } else {
                "none (no supported KiCad running)"
            },
            "permissions": self.levels.list().iter().map(|l| l.as_str()).collect::<Vec<_>>(),
            "problems": problems,
        })
    }
}

/// The built-in tools of LoHuWiKa#021.
#[must_use]
pub fn builtin_tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "get_status",
            description: "Versions and state of KiCad, LoHuWiKa and lohuwika-mcp, available \
                          features, permission levels of this session and every compatibility \
                          problem. Works also when KiCad or LoHuWiKa is missing.",
            level: Level::Read,
            needs: &[],
            params: Vec::new(),
            handler: Arc::new(|ctx, _| Ok(ctx.status())),
        },
        Tool {
            name: "kicad_get_version",
            description: "Version of the running KiCad (IPC GetVersion).",
            level: Level::Read,
            needs: &[Component::Kicad],
            params: Vec::new(),
            handler: Arc::new(|ctx, _| {
                let v = ctx.kicad.version()?;
                Ok(json!({"version": v.short(), "full_version": v.full}))
            }),
        },
        Tool {
            name: "lohuwika_version",
            description: "Version numbers of the LoHuWiKa found (lohuwika --version --json).",
            level: Level::Read,
            needs: &[Component::Lohuwika],
            params: Vec::new(),
            handler: Arc::new(|ctx, _| match ctx.lohuwika_status(false) {
                LohuwikaStatus::Ok { version, api, .. } => Ok(json!({
                    "version": version, "api": api, "expected_api": lohuwika::EXPECTED_API,
                })),
                other => Err(McpError::lohuwika_error(other.message())),
            }),
        },
    ]
}

/// MCP server state shared by all transports.
pub struct Server {
    ctx: Context,
    tools: Vec<Tool>,
    trace: Trace,
    log: Log,
    client_name: Mutex<Option<String>>,
}

fn error_value(id: Value, e: &McpError) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": e.code, "message": e.message, "data": {"error": e.name}},
    })
}

impl Server {
    /// Server with the built-in tools.
    #[must_use]
    pub fn new(cfg: Config) -> Self {
        Self {
            ctx: Context {
                kicad: cfg.kicad,
                levels: cfg.levels,
                lohuwika_bin: cfg.lohuwika_bin,
                path: cfg.path,
                lohuwika: Mutex::new(None),
            },
            tools: builtin_tools(),
            trace: cfg.trace,
            log: cfg.log,
            client_name: Mutex::new(None),
        }
    }

    /// Add a tool; a tool with the same name is replaced.
    pub fn add_tool(&mut self, t: Tool) {
        self.tools.retain(|x| x.name != t.name);
        self.tools.push(t);
    }

    /// Context of the tools.
    #[must_use]
    pub fn context(&self) -> &Context {
        &self.ctx
    }

    /// Handle one message (JSON text). `None` for notifications and responses.
    #[must_use]
    pub fn handle(&self, text: &str) -> Option<String> {
        let out = match serde_json::from_str::<Value>(text) {
            Ok(v) => self.handle_value(v)?,
            Err(_) => error_value(Value::Null, &McpError::parse_error("parse error")),
        };
        Some(out.to_string())
    }

    /// Handle one parsed message.
    #[must_use]
    pub fn handle_value(&self, msg: Value) -> Option<Value> {
        if let Some(w) = self.trace.take_warning() {
            (self.log)(&format!("warning: {w}"));
        }
        let invalid = || {
            Some(error_value(
                Value::Null,
                &McpError::invalid_request("invalid request"),
            ))
        };
        let Some(obj) = msg.as_object() else {
            return invalid();
        };
        let id = obj.get("id").cloned();
        if obj.get("jsonrpc") != Some(&json!("2.0")) {
            return invalid();
        }
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            // A response of the client, or garbage with an id.
            return if obj.contains_key("result") || obj.contains_key("error") {
                None
            } else {
                invalid()
            };
        };
        let Some(id) = id else {
            return None; // notification
        };
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return invalid();
        }
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        let result = if method == "tools/call" {
            self.call_tool(&params)
        } else {
            let mut g = self.trace.call(method, &params);
            self.with_client(&mut g);
            let r = self.method(method, &params);
            match &r {
                Ok(v) => g.result(&v.to_string()),
                Err(e) => g.error(e.name, &e.message),
            }
            r
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => error_value(id, &e),
        })
    }

    fn with_client(&self, g: &mut lohuwika_trace::Guard) {
        if let Some(n) = lock(&self.client_name).as_deref() {
            g.client(n);
        }
    }

    fn method(&self, method: &str, params: &Value) -> Result<Value, McpError> {
        match method {
            "initialize" => {
                if let Some(n) = params
                    .pointer("/clientInfo/name")
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                {
                    *lock(&self.client_name) = Some(n.chars().take(100).collect());
                }
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                let version = asked
                    .filter(|v| PROTOCOL_VERSIONS.contains(v))
                    .unwrap_or(PROTOCOL_VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "lohuwika-mcp", "version": VERSION},
                    "instructions": "LoHuWiKa MCP server. Call get_status first: it shows \
                                     which components work and which tools this session \
                                     may use.",
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => {
                let tools: Vec<Value> = self.tools.iter().map(Tool::describe).collect();
                Ok(json!({"tools": tools}))
            }
            m => Err(McpError::method_not_found(format!("method not found: {m}"))),
        }
    }

    fn call_tool(&self, params: &Value) -> Result<Value, McpError> {
        let name = params.get("name").and_then(Value::as_str);
        let empty = Map::new();
        let args = match params.get("arguments") {
            None | Some(Value::Null) => Ok(&empty),
            Some(Value::Object(m)) => Ok(m),
            Some(_) => Err(McpError::invalid_params("arguments must be an object")),
        };
        let mut g = self.trace.call(
            name.unwrap_or("tools/call"),
            &args
                .as_ref()
                .map_or(Value::Null, |a| Value::Object((*a).clone())),
        );
        self.with_client(&mut g);
        let r = self.run_tool(name, args);
        // Only names of known tools go into the log: client text could forge log lines.
        let shown = name
            .filter(|n| self.tools.iter().any(|t| t.name == *n))
            .unwrap_or("?");
        match &r {
            Ok(v) => {
                let (v, images) = crate::tools::split_images(v);
                let (text, v) = crate::tools::split_verbatim(&v);
                g.result(&text);
                (self.log)(&format!("tool {shown}: ok"));
                let mut out = json!({
                    "content": [{"type": "text", "text": text}],
                    "isError": false,
                });
                if let Some(content) = out["content"].as_array_mut() {
                    content.extend(images);
                }
                if v.is_object() {
                    out["structuredContent"] = v.clone();
                }
                Ok(out)
            }
            Err(e) => {
                g.error(e.name, &e.message);
                (self.log)(&format!("tool {shown}: error {}", e.name));
                Err(e.clone())
            }
        }
    }

    fn run_tool(
        &self,
        name: Option<&str>,
        args: Result<&Map<String, Value>, McpError>,
    ) -> Result<Value, McpError> {
        let name = name.ok_or_else(|| McpError::invalid_params("missing parameter 'name'"))?;
        let tool = self
            .tools
            .iter()
            .find(|t| t.name == name)
            .ok_or_else(|| McpError::invalid_params(format!("unknown tool '{name}'")))?;
        if !self.ctx.levels.allows(tool.level) {
            return Err(McpError::permission_denied(format!(
                "permission denied: tool {} needs level {}, session has {}",
                tool.name, tool.level, self.ctx.levels
            )));
        }
        let args = args?;
        tool.check_args(args)?;
        for c in tool.needs {
            self.ctx.require(*c)?;
        }
        // A panicking tool must not take the server down or keep an HTTP slot.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (tool.handler)(&self.ctx, args)
        }))
        .unwrap_or_else(|_| {
            Err(McpError::internal(format!(
                "internal error: tool {} failed",
                tool.name
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle(msg: Value) -> Option<Value> {
        Server::new(Config::from_env()).handle_value(msg)
    }

    #[test]
    fn notifications_and_responses_get_no_answer() {
        for msg in [
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 1, "result": {}}),
            json!({"jsonrpc": "2.0", "id": 1, "error": {}}),
        ] {
            assert_eq!(handle(msg.clone()), None, "{msg}");
        }
    }

    #[test]
    fn an_id_is_a_text_or_a_whole_number() {
        let ping = |id: Value| handle(json!({"jsonrpc": "2.0", "id": id, "method": "ping"}));
        for id in [json!("a"), json!(-3)] {
            let want = json!({"jsonrpc": "2.0", "id": id, "result": {}});
            assert_eq!(ping(id), Some(want));
        }
        let invalid = json!({"jsonrpc": "2.0", "id": null, "error": {
            "code": -32600, "message": "invalid request", "data": {"error": "invalid_request"}}});
        for id in [json!(1.5), json!(true), json!({}), json!(null)] {
            assert_eq!(ping(id.clone()), Some(invalid.clone()), "{id}");
        }
        assert_eq!(handle(json!({"jsonrpc": "2.0", "id": 1})), Some(invalid));
    }

    /// The list of docs/api/mcp.md.
    #[test]
    fn every_documented_protocol_version_is_answered_as_asked() {
        for v in ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"] {
            let a = handle(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": v}}));
            let got = a.map(|a| a["result"]["protocolVersion"].clone());
            assert_eq!(got, Some(json!(v)), "{v}");
        }
    }
}
