// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Layout analysis tools (LoHuWiKa#042): `layout_loops`, `layout_decoupling`,
//! `layout_crossings`, `layout_dc` (level `read`) on a copy of the live board, and
//! `layout_config_set` (level `edit`) for `lohuwika-layout.toml`.
//!
//! - The analysis is `lohuwika_layout::run`, the same function as `lohuwika layout <tool>
//!   --json`. The answer is its JSON text byte for byte.
//! - Board: copy of the live board by IPC `SaveCopyOfDocument` into a private temporary
//!   folder (as LoHuWiKa#024). Config and baselines: the project folder of the board, so CLI
//!   and MCP share them.
//! - The board is never written. `layout_config_set` writes only the config file.
//!
//! Spec: `docs/api/mcp.md`, "Tools of LoHuWiKa#042".

use crate::checks::{self, OpenDocument, TempDir, NO_DOCUMENT};
use crate::error::McpError;
use crate::kicad::KicadClient;
use crate::server::Context;
use crate::tools::{verbatim, Component, Kind, Level, Param, Tool};
use lohuwika_layout::config::{DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_layout::{Detail, LayoutError, Options, BASELINE_DIR};
use lohuwika_libformat::toml;
use serde_json::{json, Map, Value};
use std::ffi::OsStr;
use std::path::{Component as PathPart, Path, PathBuf};
use std::sync::Arc;

/// Settings of the layout tools.
#[derive(Clone, Debug)]
pub struct LayoutConfig {
    /// Folder for the private temporary folders.
    pub temp_root: PathBuf,
}

impl LayoutConfig {
    /// The temporary folder of the environment.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            temp_root: std::env::temp_dir(),
        }
    }
}

/// Analysis tools: MCP name, `lohuwika layout` tool.
pub const ANALYSIS_TOOLS: [(&str, &str); 4] = [
    ("layout_loops", "loops"),
    ("layout_decoupling", "decoupling"),
    ("layout_crossings", "crossings"),
    ("layout_dc", "dc"),
];

/// Kinds of `layout_config_set`: name, TOML table, keys that identify an entry.
const KINDS: [(&str, &str, &[&str]); 3] = [
    ("loop", "loop", &["name"]),
    ("decoupling", "decoupling", &["ic", "cap", "caps"]),
    ("crossings_class", "crossings.class", &["name"]),
];

fn param(name: &'static str, kind: Kind, description: &'static str) -> Param {
    Param {
        name,
        kind,
        required: false,
        description,
    }
}

fn common_params() -> Vec<Param> {
    vec![
        param(
            "group",
            Kind::Str,
            "Only the entries of this [[group]] of the config (--group).",
        ),
        param(
            "detail",
            Kind::Str,
            "summary (default for MCP): totals, findings and the worst 10 entries of every \
             list; full: everything, no size limit.",
        ),
        param(
            "save_baseline",
            Kind::Bool,
            "Save the full answer as baseline in .lohuwika-layout/ of the project folder \
             (--save-baseline).",
        ),
        param(
            "compare",
            Kind::Bool,
            "Compare with the saved baseline: every number gets baseline, now, delta, \
             delta_percent and trend (--compare).",
        ),
    ]
}

fn extra_params(tool: &str) -> Vec<Param> {
    match tool {
        "loops" => vec![
            param(
                "sim",
                Kind::Str,
                "CSV of `lohuwika run` with the loop currents, path relative to the project \
                 folder (--sim).",
            ),
            param(
                "suggest",
                Kind::Bool,
                "List the pads of `nets` per part instead of the check (--suggest).",
            ),
            param("nets", Kind::StrList, "Nets for `suggest` (--nets)."),
        ],
        "decoupling" => vec![
            param(
                "assign",
                Kind::Str,
                "More entries for this run, CAP:IC,CAP:IC (--assign). Not saved: use \
                 layout_config_set.",
            ),
            param(
                "reference",
                Kind::Bool,
                "Compare with the reference layout of the library part of the IC (--reference).",
            ),
        ],
        "dc" => vec![
            param(
                "ipc_check",
                Kind::Bool,
                "Compare every track width with IPC-2221 (--ipc-check).",
            ),
            param(
                "delta_t",
                Kind::Num,
                "Temperature rise in K for ipc_check, above 0, at most 100; default 10 \
                 (--delta-t).",
            ),
        ],
        _ => Vec::new(),
    }
}

fn description(tool: &str) -> &'static str {
    match tool {
        "loops" => {
            "Current loops of the [[loop]] entries of lohuwika-layout.toml on the board open \
             in KiCad, with unsaved changes: area, length, inductance (lohuwika layout loops)."
        }
        "decoupling" => {
            "Decoupling capacitors at their IC ([[decoupling]] entries) on the board open in \
             KiCad: distance, loop area, rating (lohuwika layout decoupling)."
        }
        "crossings" => {
            "Straight connections between pads of different nets that would cross or come too \
             close, on the board open in KiCad (lohuwika layout crossings)."
        }
        _ => {
            "DC current in the copper of the board open in KiCad from the [dc] items of the \
             config: voltage drop, current density, losses (lohuwika layout dc)."
        }
    }
}

/// The layout tools.
#[must_use]
pub fn tools(cfg: &LayoutConfig) -> Vec<Tool> {
    let mut out = Vec::new();
    for (name, tool) in ANALYSIS_TOOLS {
        let c = cfg.clone();
        let mut params = common_params();
        params.extend(extra_params(tool));
        out.push(Tool {
            name,
            description: description(tool),
            level: Level::Read,
            // KiCad is checked in the handler: the argument check comes first.
            needs: &[],
            params,
            handler: Arc::new(move |ctx, args| analyse(&c, tool, ctx, args)),
        });
    }
    let c = cfg.clone();
    out.push(Tool {
        name: "layout_config_set",
        description: "Add an entry to lohuwika-layout.toml in the project folder of the board \
                      open in KiCad, or change the entry with the same name (loop, \
                      crossings_class) or the same ic and cap or caps (decoupling). The \
                      config is checked against the live board first; a bad entry changes \
                      nothing. Never edits the board.",
        level: Level::Edit,
        needs: &[],
        params: vec![
            Param {
                name: "kind",
                kind: Kind::Str,
                required: true,
                description: "loop ([[loop]]), decoupling ([[decoupling]]) or crossings_class \
                              ([[crossings.class]]).",
            },
            Param {
                name: "entry",
                kind: Kind::Object,
                required: true,
                description: "Keys of the entry as in docs/api/layout.md, for example \
                              {\"name\": \"hot\", \"pads\": [\"C1.1\", \"Q1.D\", \"C1.2\"], \
                              \"max_area_mm2\": 40}. Values: string, number, boolean or a \
                              list of strings or numbers.",
            },
        ],
        handler: Arc::new(move |ctx, args| config_set(&c, ctx, args)),
    });
    out
}

// ---------------------------------------------------------------------------------------
// Live board.

/// Copy of the live board in a private temporary folder.
struct LiveBoard {
    tmp: TempDir,
    copy: PathBuf,
    /// Project folder of the board.
    project: PathBuf,
}

impl LiveBoard {
    /// `SaveCopyOfDocument` of the first open board (`include_project` as in LoHuWiKa#024).
    fn save(cfg: &LayoutConfig, ctx: &Context) -> Result<Self, McpError> {
        ctx.require(Component::Kicad)?;
        let k: &KicadClient = &ctx.kicad;
        let doc: OpenDocument = checks::open_documents(k, checks::DOCTYPE_PCB)?
            .into_iter()
            .next()
            .ok_or_else(|| McpError::no_document(NO_DOCUMENT))?;
        // Only a plain file name: KiCad's text must not steer the copy out of the folder.
        let file_name = Path::new(&doc.file_name)
            .file_name()
            .filter(|n| Path::new(n).extension() == Some(OsStr::new("kicad_pcb")))
            .ok_or_else(|| McpError::no_document(NO_DOCUMENT))?
            .to_owned();
        if doc.project_dir.is_empty() {
            return Err(McpError::no_document(NO_DOCUMENT));
        }
        let project = PathBuf::from(&doc.project_dir);
        let tmp = TempDir::new(&cfg.temp_root)?;
        let copy = tmp.0.join(&file_name);
        if copy == project.join(&file_name) {
            // KiCad saves the original for its own path: never ask for that.
            return Err(McpError::check_failed(
                "board copy would replace the original",
            ));
        }
        let copy_text = copy
            .to_str()
            .ok_or_else(|| McpError::check_failed("temporary folder path is not UTF-8"))?;
        k.request(
            "kiapi.common.commands.SaveCopyOfDocument",
            &checks::encode_save_copy(&doc.raw, copy_text),
        )?;
        if !copy.is_file() {
            return Err(McpError::check_failed(format!(
                "KiCad did not write the board copy {copy_text}"
            )));
        }
        Ok(Self { tmp, copy, project })
    }

    /// The board in the project folder (same file name as the copy).
    fn original(&self) -> PathBuf {
        self.project.join(self.copy.file_name().unwrap_or_default())
    }

    /// A layout error as MCP error: code and text of the CLI, temporary paths shown as the
    /// paths in the project folder.
    fn error(&self, e: &LayoutError) -> McpError {
        let tmp = self.tmp.0.to_string_lossy();
        let text = e
            .to_string()
            .replace(&*tmp, &self.project.to_string_lossy());
        McpError::layout_error(text)
    }
}

/// The config file of the project: `lohuwika-layout.toml`, or the old name if only that
/// exists (as `lohuwika layout`).
fn config_path(project: &Path) -> PathBuf {
    let new = project.join(DEFAULT_NAME);
    let old = project.join(OLD_DEFAULT_NAME);
    if !new.is_file() && old.is_file() {
        old
    } else {
        new
    }
}

// ---------------------------------------------------------------------------------------
// Analysis tools.

fn flag(args: &Map<String, Value>, name: &str) -> bool {
    args.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn text(args: &Map<String, Value>, name: &str) -> Option<String> {
    args.get(name).and_then(Value::as_str).map(str::to_owned)
}

/// Options of `lohuwika layout <tool>` from the arguments; `sim` is resolved later.
fn options(tool: &str, args: &Map<String, Value>) -> Result<Options, McpError> {
    let mut o = Options::new(tool, "");
    o.json = true;
    o.detail = match args.get("detail").and_then(Value::as_str) {
        None | Some("summary") => Detail::Summary,
        Some("full") => Detail::Full,
        Some(_) => {
            return Err(McpError::invalid_params(
                "detail must be one of summary, full",
            ))
        }
    };
    o.group = text(args, "group");
    o.save_baseline = flag(args, "save_baseline");
    o.compare = flag(args, "compare");
    o.suggest = flag(args, "suggest");
    o.reference = flag(args, "reference");
    o.assign = text(args, "assign");
    if let Some(Value::Array(nets)) = args.get("nets") {
        o.nets = nets
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    let delta_t = args.get("delta_t").and_then(Value::as_f64);
    if delta_t.is_some() && !flag(args, "ipc_check") {
        return Err(McpError::invalid_params("delta_t needs ipc_check"));
    }
    if flag(args, "ipc_check") {
        o.ipc_check = Some(delta_t.unwrap_or(lohuwika_layout::dc::ipc::DEFAULT_DELTA_T));
    }
    if let Some(sim) = text(args, "sim") {
        let p = Path::new(&sim);
        let inside = !sim.is_empty()
            && p.components()
                .all(|c| matches!(c, PathPart::Normal(_) | PathPart::CurDir));
        if !inside {
            return Err(McpError::invalid_params(
                "sim must be a relative path inside the project folder",
            ));
        }
        o.sim = Some(PathBuf::from(sim));
    }
    Ok(o)
}

/// `sim` below the project folder; a link out of it is refused.
fn resolve_sim(project: &Path, sim: &Path) -> Result<PathBuf, McpError> {
    let p = project.join(sim);
    if let (Ok(real), Ok(root)) = (std::fs::canonicalize(&p), std::fs::canonicalize(project)) {
        if !real.starts_with(&root) {
            return Err(McpError::invalid_params(
                "sim must be a relative path inside the project folder",
            ));
        }
    }
    Ok(p)
}

/// A group name that can be part of a baseline file name. Others are refused by the config
/// check of `lohuwika layout` (E0703, E0705) before any baseline is used.
fn plain_name(g: &str) -> bool {
    !g.is_empty()
        && !g.contains("..")
        && !g
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}

fn analyse(
    cfg: &LayoutConfig,
    tool: &str,
    ctx: &Context,
    args: &Map<String, Value>,
) -> Result<Value, McpError> {
    let mut opts = options(tool, args)?;
    let live = LiveBoard::save(cfg, ctx)?;
    if let Some(sim) = opts.sim.take() {
        opts.sim = Some(resolve_sim(&live.project, &sim)?);
    }
    let config = config_path(&live.project);
    if config.is_file() {
        opts.config = Some(config);
    }
    opts.board.clone_from(&live.copy);
    // Baselines live in the project folder: copy in before the run, out after it.
    let group = opts.group.as_deref().filter(|g| plain_name(g));
    let base_copy = lohuwika_layout::baseline_path(&live.copy, tool, group);
    let base_project = lohuwika_layout::baseline_path(&live.original(), tool, group);
    let wants_baseline = opts.compare || opts.save_baseline;
    if wants_baseline && (group.is_some() || opts.group.is_none()) && base_project.is_file() {
        let copied = std::fs::create_dir_all(live.tmp.0.join(BASELINE_DIR))
            .and_then(|()| std::fs::copy(&base_project, &base_copy));
        if let Err(e) = copied {
            return Err(McpError::layout_error(format!(
                "error E0707: baseline '{}' cannot be read: {e}",
                base_project.display()
            )));
        }
    }
    let out = lohuwika_layout::run(&opts).map_err(|e| live.error(&e))?;
    if opts.save_baseline {
        let save = || -> std::io::Result<()> {
            if let Some(dir) = base_project.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::copy(&base_copy, &base_project).map(|_| ())
        };
        save().map_err(|e| {
            McpError::layout_error(format!(
                "error E0708: cannot write baseline '{}': {e}",
                base_project.display()
            ))
        })?;
    }
    verbatim(out.stdout)
}

// ---------------------------------------------------------------------------------------
// layout_config_set.

/// `s` as a TOML basic string: quotes, backslashes and control characters escaped.
fn quoted(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn toml_value(key: &str, v: &Value) -> Result<String, McpError> {
    let bad = || {
        McpError::invalid_params(format!(
            "entry value '{key}' must be a string, a number, a boolean or a list of strings or \
             numbers"
        ))
    };
    Ok(match v {
        Value::String(s) => quoted(s),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(items) => {
            let strings = items.iter().all(Value::is_string);
            let numbers = items.iter().all(Value::is_number);
            if !strings && !numbers {
                return Err(bad());
            }
            let parts: Result<Vec<String>, McpError> =
                items.iter().map(|i| toml_value(key, i)).collect();
            format!("[{}]", parts?.join(", "))
        }
        _ => return Err(bad()),
    })
}

/// The entry as TOML lines (without line ends): header, identity keys, then the rest sorted.
fn render(table: &str, ids: &[&str], entry: &Map<String, Value>) -> Result<Vec<String>, McpError> {
    let mut keys: Vec<&String> = entry.keys().collect();
    keys.sort_by_key(|k| (ids.iter().position(|i| i == k).unwrap_or(ids.len()), *k));
    let mut lines = vec![format!("[[{table}]]")];
    for k in keys {
        let plain = !k.is_empty()
            && k.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !plain {
            return Err(McpError::invalid_params(format!(
                "entry key '{k}' is not a plain TOML key"
            )));
        }
        lines.push(format!("{k} = {}", toml_value(k, &entry[k.as_str()])?));
    }
    Ok(lines)
}

/// The identity of an entry: values of its identity keys that are given.
fn identity(kind: &str, ids: &[&str], entry: &Map<String, Value>) -> Result<String, McpError> {
    let need = |k: &str| McpError::invalid_params(format!("{kind} entry needs '{k}'"));
    let get = |k: &str| entry.get(k).filter(|v| v.is_string() || v.is_array());
    match kind {
        "decoupling" => {
            let ic = get("ic")
                .and_then(Value::as_str)
                .ok_or_else(|| need("ic"))?;
            let caps = match (get("cap"), get("caps")) {
                (Some(Value::String(c)), _) => c.clone(),
                (_, Some(Value::Array(c))) => {
                    let c: Vec<&str> = c.iter().filter_map(Value::as_str).collect();
                    c.join("+")
                }
                _ => return Err(need("cap")),
            };
            Ok(format!("{caps}:{ic}"))
        }
        _ => {
            let name = ids[0];
            get(name)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| need(name))
        }
    }
}

/// Same identity: every identity key of the new entry has the same value in `t`, and `t` has
/// no identity key that the new entry lacks.
fn same_entry(t: &toml::Table, ids: &[&str], entry: &Map<String, Value>) -> bool {
    ids.iter().all(|k| match (t.get(k), entry.get(*k)) {
        (None, None) => true,
        (Some(n), Some(Value::String(s))) => n.as_str() == Some(s.as_str()),
        (Some(n), Some(Value::Array(a))) => n.as_array().is_some_and(|list| {
            list.len() == a.len()
                && list
                    .iter()
                    .zip(a)
                    .all(|(x, y)| x.as_str().is_some() && x.as_str() == y.as_str())
        }),
        _ => false,
    })
}

/// Tables of `path` (`loop`, `crossings.class`) in the document.
fn tables_at<'a>(doc: &'a toml::Table, path: &str) -> Vec<&'a toml::Table> {
    let mut node: Option<&toml::Node> = None;
    let mut table = Some(doc);
    for part in path.split('.') {
        node = table.and_then(|t| t.get(part));
        table = node.and_then(toml::Node::as_table);
    }
    node.and_then(toml::Node::as_array)
        .map(|a| a.iter().filter_map(toml::Node::as_table).collect())
        .unwrap_or_default()
}

/// Lines `first..=last` (1-based) of an entry table: header to its last value.
fn table_lines(t: &toml::Table) -> (usize, usize) {
    let last = t
        .entries
        .iter()
        .map(|e| {
            // The end is exclusive: a value that ends at column 1 ends on the line before.
            let end = e.value.span.end;
            if end.col <= 1 && end.line > e.value.span.start.line {
                end.line - 1
            } else {
                end.line
            }
        })
        .max()
        .unwrap_or(t.span.start.line);
    (t.span.start.line, last.max(t.span.start.line))
}

fn config_set(
    cfg: &LayoutConfig,
    ctx: &Context,
    args: &Map<String, Value>,
) -> Result<Value, McpError> {
    let kind = args.get("kind").and_then(Value::as_str).unwrap_or_default();
    let Some(&(_, table, ids)) = KINDS.iter().find(|(k, _, _)| *k == kind) else {
        return Err(McpError::invalid_params(
            "kind must be one of loop, decoupling, crossings_class",
        ));
    };
    let empty = Map::new();
    let entry = args
        .get("entry")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let new_lines = render(table, ids, entry)?;
    let name = identity(kind, ids, entry)?;

    let live = LiveBoard::save(cfg, ctx)?;
    let path = config_path(&live.project);
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let exists = path.is_file();
    let old = if exists {
        // The config as `lohuwika layout` reads it: its errors first.
        lohuwika_layout::config::load(Some(&path), &live.copy).map_err(|e| live.error(&e))?;
        std::fs::read(&path).map_err(|e| {
            McpError::layout_error(format!(
                "error E0705: cannot read config '{}': {e}",
                path.display()
            ))
        })?
    } else {
        Vec::new()
    };
    let old_text = String::from_utf8_lossy(&old).into_owned();
    let end = if old_text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let doc = toml::parse(&old_text).map_err(|e| {
        McpError::layout_error(format!(
            "error E0705: invalid config {}:{}: {}",
            path.display(),
            e.pos.line,
            e.message
        ))
    })?;
    let found = tables_at(&doc, table)
        .into_iter()
        .find(|t| same_entry(t, ids, entry));
    let mut lines: Vec<String> = old_text.lines().map(str::to_owned).collect();
    let action = match found {
        Some(t) => {
            let (first, last) = table_lines(t);
            let header = lines.get(first - 1).map(|l| l.trim_start());
            if !header.is_some_and(|h| h.starts_with("[[")) || last > lines.len() {
                return Err(McpError::layout_error(format!(
                    "error E0705: invalid config {}:{first}: entry '{name}' is not a [[{table}]] \
                     table; change it by hand",
                    path.display()
                )));
            }
            lines.splice(first - 1..last, new_lines.clone());
            "changed"
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.extend(new_lines.iter().cloned());
            "added"
        }
    };
    let mut new_text = lines.join(end);
    new_text.push_str(end);

    // Check the new config with the live board in the temporary folder, then replace the
    // file in one step.
    let check = live.tmp.0.join(&file);
    write_check(&check, &new_text)?;
    let checked = lohuwika_layout::config::load(Some(&check), &live.copy).and_then(|c| {
        let (board, _) = lohuwika_layout::board::read(&live.copy)?;
        c.check_names(&board)
    });
    checked.map_err(|e| {
        let message = e
            .message
            .replace(&*check.to_string_lossy(), &path.to_string_lossy());
        live.error(&LayoutError { message, ..e })
    })?;
    write_replace(&path, new_text.as_bytes())?;
    Ok(json!({
        "action": action,
        "kind": kind,
        "name": name,
        "config": file,
        "config_sha256": lohuwika_layout::sha256::hex(new_text.as_bytes()),
        "text": new_lines.join("\n"),
    }))
}

/// Write the config for the check to `path` in the temporary folder.
fn write_check(path: &Path, text: &str) -> Result<(), McpError> {
    std::fs::write(path, text).map_err(|e| {
        McpError::check_failed(format!(
            "cannot write the config for the check '{}': {e}",
            path.display()
        ))
    })
}

/// Write `bytes` next to `path`, then rename over it: the file is either old or new.
fn write_replace(path: &Path, bytes: &[u8]) -> Result<(), McpError> {
    let fail = |e: std::io::Error| {
        McpError::layout_error(format!(
            "error E0705: cannot write config '{}': {e}",
            path.display()
        ))
    };
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).map_err(|e| fail(std::io::Error::other(e.to_string())))?;
    let hex: String = r.iter().map(|x| format!("{x:02x}")).collect();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.lohuwika-mcp-{hex}"));
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        std::io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    /// LoHuWiKa#352: the error names the file.
    #[test]
    fn a_config_for_the_check_that_cannot_be_written_is_named() {
        let dir = std::env::temp_dir().join(format!("lohuwika-mcp-352-{}", std::process::id()));
        let file = dir.join("lohuwika-layout.toml");
        let e = write_check(&file, "x").unwrap_err();
        let want = format!(
            "cannot write the config for the check '{}': ",
            file.display()
        );
        assert!(e.message.starts_with(&want), "{}", e.message);
        std::fs::create_dir(&dir).unwrap();
        write_check(&file, "x").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "x");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn strings_are_escaped_for_toml() {
        assert_eq!(quoted("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
        let t = toml::parse(&format!("x = {}", quoted("a\"]\n[[loop]]"))).unwrap();
        assert_eq!(t.get("x").unwrap().as_str(), Some("a\"]\n[[loop]]"));
    }

    #[test]
    fn render_puts_the_identity_first() {
        let e = obj(json!({"pads": ["A.1", "B.1", "C.1"], "max_area_mm2": 40.0, "name": "hot"}));
        assert_eq!(
            render("loop", &["name"], &e).unwrap(),
            [
                "[[loop]]",
                "name = \"hot\"",
                "max_area_mm2 = 40.0",
                "pads = [\"A.1\", \"B.1\", \"C.1\"]"
            ]
        );
    }

    #[test]
    fn render_refuses_bad_keys_and_values() {
        let e = |v| render("loop", &["name"], &obj(v)).unwrap_err().message;
        assert_eq!(
            e(json!({"name": "a", "x = 1\n[y]": 1})),
            "entry key 'x = 1\n[y]' is not a plain TOML key"
        );
        assert_eq!(
            e(json!({"name": "a", "pads": [1, "x"]})),
            "entry value 'pads' must be a string, a number, a boolean or a list of strings or numbers"
        );
        assert_eq!(
            e(json!({"name": "a", "x": {"y": 1}})),
            "entry value 'x' must be a string, a number, a boolean or a list of strings or numbers"
        );
        assert_eq!(
            e(json!({"name": "a", "x": null})),
            "entry value 'x' must be a string, a number, a boolean or a list of strings or numbers"
        );
    }

    #[test]
    fn identity_of_the_kinds() {
        let ids = |k: &str| KINDS.iter().find(|x| x.0 == k).unwrap().2;
        let id = |k: &str, v| identity(k, ids(k), &obj(v));
        assert_eq!(id("loop", json!({"name": "a"})).unwrap(), "a");
        assert_eq!(
            id("decoupling", json!({"cap": "C1", "ic": "U1"})).unwrap(),
            "C1:U1"
        );
        assert_eq!(
            id("decoupling", json!({"caps": ["C1", "C2"], "ic": "U1"})).unwrap(),
            "C1+C2:U1"
        );
        assert_eq!(
            id("decoupling", json!({"cap": "C1"})).unwrap_err().message,
            "decoupling entry needs 'ic'"
        );
        assert_eq!(
            id("crossings_class", json!({"nets": ["A"]}))
                .unwrap_err()
                .message,
            "crossings_class entry needs 'name'"
        );
    }

    #[test]
    fn table_lines_cover_multi_line_values() {
        let text = "[compare]\nsame_percent = 1.0\n\n[[loop]]\nname = \"a\"\npads = [\n  \"A.1\",\n  \"B.1\",\n]\n# after\n\n[[loop]]\nname = \"b\"\n";
        let doc = toml::parse(text).unwrap();
        let t = tables_at(&doc, "loop");
        assert_eq!(t.len(), 2);
        assert_eq!(table_lines(t[0]), (4, 9));
        assert_eq!(table_lines(t[1]), (12, 13));
        let doc = toml::parse("[[crossings.class]]\nname = \"p\"\nnets = [\"A\"]\n").unwrap();
        assert_eq!(table_lines(tables_at(&doc, "crossings.class")[0]), (1, 3));
    }

    #[test]
    fn sim_must_stay_in_the_project() {
        let e = |s: &str| {
            options("loops", &obj(json!({"sim": s})))
                .unwrap_err()
                .message
        };
        let want = "sim must be a relative path inside the project folder";
        assert_eq!(e("../x.csv"), want);
        assert_eq!(e("/etc/passwd"), want);
        assert_eq!(e(""), want);
        assert_eq!(
            options("loops", &obj(json!({"sim": "sim/run.csv"})))
                .unwrap()
                .sim,
            Some(PathBuf::from("sim/run.csv"))
        );
    }

    #[test]
    fn detail_and_delta_t() {
        let o = |v| options("dc", &obj(v));
        assert_eq!(o(json!({})).unwrap().detail, Detail::Summary);
        assert_eq!(o(json!({"detail": "full"})).unwrap().detail, Detail::Full);
        assert_eq!(
            o(json!({"detail": "all"})).unwrap_err().message,
            "detail must be one of summary, full"
        );
        assert_eq!(
            o(json!({"delta_t": 20})).unwrap_err().message,
            "delta_t needs ipc_check"
        );
        assert_eq!(o(json!({"ipc_check": true})).unwrap().ipc_check, Some(10.0));
        assert_eq!(
            o(json!({"ipc_check": true, "delta_t": 20}))
                .unwrap()
                .ipc_check,
            Some(20.0)
        );
    }

    #[test]
    fn group_names_for_baselines() {
        assert!(plain_name("power"));
        for g in ["", "..", "a/b", "a\\b", "x\ny", "c:"] {
            assert!(!plain_name(g), "{g:?}");
        }
    }
}
