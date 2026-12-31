// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tools `run_drc` and `run_erc` (LoHuWiKa#024): KiCad's design rule check and electrical
//! rule check through `kicad-cli`, answered as a structured list of findings.
//!
//! - DRC: copy of the live board by IPC `SaveCopyOfDocument` into a private temporary
//!   folder, with the project's `.kicad_pro` and `.kicad_dru` next to it under the copy's
//!   base name, then `kicad-cli pcb drc --format json --units mm`.
//! - ERC: `kicad-cli sch erc --format json --units mm` on a copy of the saved schematic with all
//!   its sheets.
//!
//! The user's files are never written: `--save-board` and `--refill-zones` are never
//! passed, the copy never has the path of the original. Spec: `docs/api/mcp.md`.

use crate::board::DOCTYPE_PCB;
pub use crate::board::NO_DOCUMENT;
use crate::error::McpError;
use crate::kicad::{KicadClient, KicadError, AS_UNHANDLED};
use crate::kicad_cli::{self, RunError};
use crate::leftovers;
use crate::proto::{self, Writer};
use crate::schematic::{self, Schematic};
use crate::server::{Context, Log};
use crate::tools::{Component, Kind, Level, Param, Tool};
use serde_json::{json, Map, Value};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Time limit of one `kicad-cli` run.
pub const RUN_TIMEOUT: Duration = Duration::from_secs(120);
/// Warning of `run_erc` on KiCad without a live schematic (eda#002 missing).
pub const UNSAVED_WARNING: &str = "schematic may have unsaved changes; ERC ran on the saved file";
/// Most bytes of a report read.
const MAX_REPORT: u64 = 64 * 1024 * 1024;

/// `kiapi.common.types.DocumentType`.
const DOCTYPE_SCHEMATIC: u64 = 1;
const DOCTYPE_PROJECT: u64 = 6;

/// Settings of the check tools.
#[derive(Clone)]
pub struct CheckConfig {
    /// `KICAD_CLI`.
    pub kicad_cli: Option<OsString>,
    /// `PATH` used to find `kicad-cli`.
    pub path: Option<OsString>,
    /// Time limit per run; [`RUN_TIMEOUT`] by default.
    pub timeout: Duration,
    /// Folder for the private temporary folders.
    pub temp_root: PathBuf,
    /// Server log: one line per `kicad-cli` run with its arguments.
    pub log: Log,
}

impl CheckConfig {
    /// `KICAD_CLI`, `PATH` and the temporary folder of the environment.
    #[must_use]
    pub fn from_env(log: Log) -> Self {
        Self {
            kicad_cli: std::env::var_os("KICAD_CLI"),
            path: std::env::var_os("PATH"),
            timeout: RUN_TIMEOUT,
            temp_root: std::env::temp_dir(),
            log,
        }
    }
}

/// Which check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Check {
    Drc,
    Erc,
}

impl Check {
    fn name(self) -> &'static str {
        match self {
            Check::Drc => "DRC",
            Check::Erc => "ERC",
        }
    }
}

/// `severity` argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Severity {
    All,
    Error,
    Warning,
}

impl Severity {
    fn parse(args: &Map<String, Value>) -> Result<Self, McpError> {
        match args.get("severity").and_then(Value::as_str) {
            None | Some("all") => Ok(Self::All),
            Some("error") => Ok(Self::Error),
            Some("warning") => Ok(Self::Warning),
            Some(_) => Err(McpError::invalid_params(
                "severity must be one of all, error, warning",
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }

    fn flag(self) -> &'static str {
        match self {
            Self::All => "--severity-all",
            Self::Error => "--severity-error",
            Self::Warning => "--severity-warning",
        }
    }
}

/// The tools `run_drc` and `run_erc`.
#[must_use]
pub fn tools(cfg: &CheckConfig) -> Vec<Tool> {
    let severity = || Param {
        name: "severity",
        kind: Kind::Str,
        required: false,
        description: "Which findings: all (default; errors, warnings and exclusions), error \
                      or warning.",
    };
    let (c1, c2) = (cfg.clone(), cfg.clone());
    vec![
        Tool {
            name: "run_drc",
            description: "KiCad design rule check (DRC) of the board open in KiCad, including \
                          unsaved changes and the project's rules. Answer: findings with \
                          severity, type, description, position in mm and item UUIDs, counts \
                          per severity and clean. Findings are a normal answer. The user's \
                          files are not changed.",
            level: Level::Read,
            // KiCad is checked in the handler: the argument check comes first.
            needs: &[],
            params: vec![severity()],
            handler: Arc::new(move |ctx, args| run_drc(&c1, ctx, args)),
        },
        Tool {
            name: "run_erc",
            description: "KiCad electrical rule check (ERC) of the saved schematic of the \
                          project open in KiCad. Answer as run_drc; on plain KiCad a warning \
                          says that unsaved changes are not checked.",
            level: Level::Read,
            needs: &[],
            params: vec![severity()],
            handler: Arc::new(move |ctx, args| run_erc(&c2, ctx, args)),
        },
    ]
}

// ---------------------------------------------------------------------------------------
// KiCad IPC messages (KiCad 10.0.8 `editor_commands.proto`, `base_commands.proto`,
// `project_commands.proto`, `base_types.proto`).

/// One entry of `GetOpenDocumentsResponse`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenDocument {
    /// Encoded `DocumentSpecifier`, sent back unchanged.
    pub raw: Vec<u8>,
    /// `type`.
    pub doc_type: u64,
    /// `board_filename` (also used by the schematic editor for its file name).
    pub file_name: String,
    /// `project.name`.
    pub project_name: String,
    /// `project.path`.
    pub project_dir: String,
}

/// `GetOpenDocuments { type }`.
#[must_use]
pub fn encode_get_open_documents(doc_type: u64) -> Vec<u8> {
    let mut w = Writer::new();
    w.uint(1, doc_type);
    w.into_bytes()
}

/// Decode `GetOpenDocumentsResponse { repeated DocumentSpecifier documents = 1 }`.
///
/// # Errors
/// [`proto::ProtoError`].
pub fn decode_open_documents(data: &[u8]) -> Result<Vec<OpenDocument>, proto::ProtoError> {
    let mut out = Vec::new();
    for (n, v) in proto::fields(data)? {
        if n != 1 {
            continue;
        }
        let proto::Field::Bytes(raw) = v else {
            return Err(proto::ProtoError("field 1 has the wrong wire type".into()));
        };
        let f = proto::fields(raw)?;
        let (project_name, project_dir) = match proto::get_bytes(&f, 5)? {
            Some(p) => {
                let p = proto::fields(p)?;
                (proto::get_string(&p, 1)?, proto::get_string(&p, 2)?)
            }
            None => (String::new(), String::new()),
        };
        out.push(OpenDocument {
            raw: raw.to_vec(),
            doc_type: proto::get_uint(&f, 1)?,
            file_name: proto::get_string(&f, 4)?,
            project_name,
            project_dir,
        });
    }
    Ok(out)
}

/// `SaveCopyOfDocument { document, path, options { include_project: true } }`.
#[must_use]
pub fn encode_save_copy(document: &[u8], path: &str) -> Vec<u8> {
    let mut opts = Writer::new();
    opts.uint(2, 1);
    let mut w = Writer::new();
    w.bytes(1, document);
    w.string(2, path);
    w.message(3, &opts);
    w.into_bytes()
}

/// `GetKiCadBinaryPath { binary_name }`.
#[must_use]
pub fn encode_get_binary_path(name: &str) -> Vec<u8> {
    let mut w = Writer::new();
    w.string(1, name);
    w.into_bytes()
}

/// `ExpandTextVariables { document { type: DOCTYPE_PROJECT }, text..., expand_env_vars: true }`.
#[must_use]
pub fn encode_expand_project(texts: &[&str]) -> Vec<u8> {
    let mut doc = Writer::new();
    doc.uint(1, DOCTYPE_PROJECT);
    let mut w = Writer::new();
    w.message(1, &doc);
    for t in texts {
        w.string(2, t);
    }
    w.uint(3, 1);
    w.into_bytes()
}

/// Open documents of one type; none when no editor handles the type (`AS_UNHANDLED`).
pub(crate) fn open_documents(
    k: &KicadClient,
    doc_type: u64,
) -> Result<Vec<OpenDocument>, McpError> {
    match k.request(
        "kiapi.common.commands.GetOpenDocuments",
        &encode_get_open_documents(doc_type),
    ) {
        Ok(r) => decode_open_documents(&r.value)
            .map_err(|e| McpError::from(KicadError::from(e)))
            .map(|v| v.into_iter().filter(|d| d.doc_type == doc_type).collect()),
        Err(KicadError::Status { code, .. }) if code == AS_UNHANDLED => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Path of `kicad-cli` as the running KiCad names it; `None` if KiCad cannot say.
fn kicad_binary_path(k: &KicadClient) -> Option<PathBuf> {
    let r = k
        .request(
            "kiapi.common.commands.GetKiCadBinaryPath",
            &encode_get_binary_path("kicad-cli"),
        )
        .ok()?;
    let p = proto::get_string(&proto::fields(&r.value).ok()?, 1).ok()?;
    (!p.is_empty()).then(|| PathBuf::from(p))
}

/// Folder and name of the open project: from the open board, else from `${KIPRJMOD}` and
/// `${PROJECTNAME}`. `None`: no project open. Also used by the simulation tools (LoHuWiKa#025).
///
/// # Errors
/// KiCad problems of `GetOpenDocuments`.
pub fn open_project(k: &KicadClient) -> Result<Option<(String, String)>, McpError> {
    let pcb = open_documents(k, DOCTYPE_PCB)?
        .into_iter()
        .find(|d| !d.project_dir.is_empty() && !d.project_name.is_empty())
        .map(|d| (d.project_dir, d.project_name));
    Ok(pcb.or_else(|| project_from_variables(k)))
}

/// Folder and name of the active project from `${KIPRJMOD}` and `${PROJECTNAME}`.
pub(crate) fn project_from_variables(k: &KicadClient) -> Option<(String, String)> {
    let r = k
        .request(
            "kiapi.common.commands.ExpandTextVariables",
            &encode_expand_project(&["${KIPRJMOD}", "${PROJECTNAME}"]),
        )
        .ok()?;
    let t = proto::get_strings(&proto::fields(&r.value).ok()?, 1).ok()?;
    match t.as_slice() {
        [dir, name] if !dir.is_empty() && !dir.contains("${") && !name.contains("${") => {
            Some((dir.clone(), name.clone()))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------

/// Private temporary folder, removed on drop.
pub(crate) struct TempDir(pub(crate) PathBuf);

impl TempDir {
    pub(crate) fn new(root: &Path) -> Result<Self, McpError> {
        Self::create(root, "check").map_err(McpError::check_failed)
    }

    /// `lohuwika-mcp-<what>-<process>-<random>` in `root`.
    ///
    /// # Errors
    /// The text says why there is no folder.
    pub(crate) fn create(root: &Path, what: &str) -> Result<Self, String> {
        let fail = |e: String| format!("cannot create a temporary folder: {e}");
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).map_err(|e| fail(e.to_string()))?;
        let hex: String = r.iter().map(|x| format!("{x:02x}")).collect();
        let root = if root.is_absolute() {
            root.to_owned()
        } else {
            std::env::current_dir()
                .map_err(|e| fail(e.to_string()))?
                .join(root)
        };
        let p = root.join(format!("lohuwika-mcp-{what}-{}-{hex}", std::process::id()));
        // Windows: the user's temporary folder is private already.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        leftovers::folder(&p, || b.create(&p)).map_err(|e| fail(e.to_string()))?;
        Ok(Self(p))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        leftovers::forget_folder(&self.0);
    }
}

pub(crate) fn find_cli(cfg: &CheckConfig, k: &KicadClient) -> Result<PathBuf, McpError> {
    let from_kicad = if cfg.kicad_cli.as_ref().is_some_and(|v| !v.is_empty()) {
        None
    } else {
        kicad_binary_path(k)
    };
    kicad_cli::find(
        cfg.kicad_cli.as_ref(),
        from_kicad.as_deref(),
        cfg.path.as_ref(),
    )
    .map_err(McpError::component_unavailable)
}

/// Run `kicad-cli` for `what` (`DRC`); an exit code that is not in `good` is an error.
pub(crate) fn run_checked(
    cfg: &CheckConfig,
    what: &str,
    cli: &Path,
    args: &[&OsStr],
    cwd: &Path,
    good: &[i32],
) -> Result<(), McpError> {
    let shown: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    (cfg.log)(&format!("kicad-cli: {}", shown.join(" ")));
    let o = match kicad_cli::run(cli, args, cwd, cfg.timeout) {
        Ok(o) => o,
        Err(RunError::Timeout) => {
            return Err(McpError::check_timeout(format!(
                "{} did not finish within {} s",
                what,
                cfg.timeout.as_secs()
            )))
        }
        Err(RunError::Start(t) | RunError::Wait(t)) => return Err(McpError::check_failed(t)),
    };
    if !o.status.code().is_some_and(|c| good.contains(&c)) {
        let how = match o.status.code() {
            Some(c) => format!("exit code {c}"),
            None => signal_text(&o.status),
        };
        let text = if o.stderr.trim().is_empty() {
            o.stdout.trim()
        } else {
            o.stderr.trim()
        };
        let msg = if text.is_empty() {
            format!("kicad-cli failed with {how}")
        } else {
            format!("kicad-cli failed with {how}: {text}")
        };
        return Err(McpError::check_failed(msg));
    }
    Ok(())
}

/// Run `kicad-cli` and read its JSON report.
fn run_cli(
    cfg: &CheckConfig,
    check: Check,
    cli: &Path,
    args: &[&OsStr],
    cwd: &Path,
    report: &Path,
) -> Result<Value, McpError> {
    // 5 = ERR_RC_VIOLATIONS (only with --exit-code-violations, never passed): findings.
    run_checked(cfg, check.name(), cli, args, cwd, &[0, 5])?;
    let unreadable =
        |r: String| McpError::check_failed(format!("cannot read {} report: {r}", check.name()));
    let f = std::fs::File::open(report).map_err(|e| unreadable(e.to_string()))?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(f, MAX_REPORT + 1), &mut buf)
        .map_err(|e| unreadable(e.to_string()))?;
    if buf.len() as u64 > MAX_REPORT {
        return Err(unreadable("report larger than 64 MiB".into()));
    }
    serde_json::from_slice(&buf).map_err(|e| unreadable(e.to_string()))
}

#[cfg(unix)]
fn signal_text(s: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    s.signal()
        .map_or_else(|| "no exit code".to_owned(), |n| format!("signal {n}"))
}

#[cfg(not(unix))]
fn signal_text(_s: &std::process::ExitStatus) -> String {
    "no exit code".to_owned()
}

/// The board open in KiCad and its plain file name: KiCad's text must not steer the copy out
/// of the temporary folder.
pub(crate) fn open_pcb(k: &KicadClient) -> Result<(OpenDocument, OsString), McpError> {
    let none = || McpError::no_document(NO_DOCUMENT);
    let doc = open_documents(k, DOCTYPE_PCB)?
        .into_iter()
        .next()
        .ok_or_else(none)?;
    let file_name = Path::new(&doc.file_name)
        .file_name()
        .filter(|n| Path::new(n).extension() == Some(OsStr::new("kicad_pcb")))
        .ok_or_else(none)?
        .to_owned();
    Ok((doc, file_name))
}

/// Copy of the live board `doc` as `file_name` in a private temporary folder
/// (`SaveCopyOfDocument`). Returns the folder and the copy.
pub(crate) fn save_board_copy(
    k: &KicadClient,
    doc: &OpenDocument,
    file_name: &OsStr,
    temp_root: &Path,
) -> Result<(TempDir, PathBuf), McpError> {
    let tmp = TempDir::new(temp_root)?;
    let copy = tmp.0.join(file_name);
    if copy == Path::new(&doc.project_dir).join(file_name) {
        // KiCad saves the original for its own path (R3): never ask for that.
        return Err(McpError::check_failed(
            "board copy would replace the original",
        ));
    }
    let copy_text = copy
        .to_str()
        .ok_or_else(|| McpError::check_failed("temporary folder path is not UTF-8"))?;
    k.request(
        "kiapi.common.commands.SaveCopyOfDocument",
        &encode_save_copy(&doc.raw, copy_text),
    )?;
    if !copy.is_file() {
        return Err(McpError::check_failed(format!(
            "KiCad did not write the board copy {copy_text}"
        )));
    }
    Ok((tmp, copy))
}

fn run_drc(cfg: &CheckConfig, ctx: &Context, args: &Map<String, Value>) -> Result<Value, McpError> {
    let sev = Severity::parse(args)?;
    ctx.require(Component::Kicad)?;
    let k = &ctx.kicad;
    let (doc, file_name) = open_pcb(k)?;
    let original = Path::new(&doc.project_dir).join(&file_name);
    let cli = find_cli(cfg, k)?;
    let (tmp, copy) = save_board_copy(k, &doc, &file_name, &cfg.temp_root)?;
    let mut warnings = Vec::new();
    let project_files = copy_project_files(&doc, &copy)?;
    if !project_files.iter().any(|f| f.ends_with(".kicad_pro")) {
        warnings.push(Value::from(
            "board has no project file: DRC used KiCad's default rules",
        ));
    }
    let report = tmp.0.join("drc.json");
    let cli_args: Vec<&OsStr> = vec![
        OsStr::new("pcb"),
        OsStr::new("drc"),
        OsStr::new("--format"),
        OsStr::new("json"),
        OsStr::new("--units"),
        OsStr::new("mm"),
        OsStr::new(sev.flag()),
        OsStr::new("--output"),
        report.as_os_str(),
        copy.as_os_str(),
    ];
    let r = run_cli(cfg, Check::Drc, &cli, &cli_args, &tmp.0, &report)?;
    let findings = parse_drc(&r)
        .map_err(|e| McpError::check_failed(format!("cannot read DRC report: {e}")))?;
    Ok(answer(
        &r,
        findings,
        sev,
        &original,
        Some(project_files),
        warnings,
    ))
}

/// Copy `.kicad_pro` and `.kicad_dru` of the project next to the board copy under its base
/// name, unless KiCad wrote them already. Returns the file names next to the copy.
fn copy_project_files(doc: &OpenDocument, copy: &Path) -> Result<Vec<String>, McpError> {
    let mut have = Vec::new();
    for ext in ["kicad_pro", "kicad_dru"] {
        let dst = copy.with_extension(ext);
        if !dst.exists() && !doc.project_name.is_empty() && !doc.project_dir.is_empty() {
            let src = Path::new(&doc.project_dir).join(format!("{}.{ext}", doc.project_name));
            if src.is_file() {
                std::fs::copy(&src, &dst).map_err(|e| {
                    McpError::check_failed(format!(
                        "cannot copy {} for the DRC: {e}",
                        src.display()
                    ))
                })?;
            }
        }
        if dst.is_file() {
            if let Some(n) = dst.file_name() {
                have.push(n.to_string_lossy().into_owned());
            }
        }
    }
    Ok(have)
}

fn run_erc(cfg: &CheckConfig, ctx: &Context, args: &Map<String, Value>) -> Result<Value, McpError> {
    let sev = Severity::parse(args)?;
    ctx.require(Component::Kicad)?;
    let k = &ctx.kicad;
    let saved = saved_schematic(k)?;
    let cli = find_cli(cfg, k)?;
    let tmp = TempDir::new(&cfg.temp_root)?;
    let report = tmp.0.join("erc.json");
    // `kicad-cli` writes the `.kicad_prl` next to its input (LoHuWiKa#377).
    let copy = Schematic::read(&schematic::normal(&saved))
        .map_err(|bad| schematic::broken(cfg, &cli, &tmp.0, &bad))?
        .copy(&tmp.0.join("project"))?;
    let cli_args: Vec<&OsStr> = vec![
        OsStr::new("sch"),
        OsStr::new("erc"),
        OsStr::new("--format"),
        OsStr::new("json"),
        OsStr::new("--units"),
        OsStr::new("mm"),
        OsStr::new(sev.flag()),
        OsStr::new("--output"),
        report.as_os_str(),
        copy.as_os_str(),
    ];
    let r = run_cli(cfg, Check::Erc, &cli, &cli_args, &tmp.0, &report)?;
    let findings = parse_erc(&r)
        .map_err(|e| McpError::check_failed(format!("cannot read ERC report: {e}")))?;
    // eda#002 (live schematic) is not there yet: every KiCad checks the saved file.
    Ok(answer(
        &r,
        findings,
        sev,
        &saved,
        None,
        vec![Value::from(UNSAVED_WARNING)],
    ))
}

/// The saved root schematic of the open project.
pub(crate) fn saved_schematic(k: &KicadClient) -> Result<PathBuf, McpError> {
    let sch_name = open_documents(k, DOCTYPE_SCHEMATIC)?
        .into_iter()
        .next()
        .map(|d| d.file_name)
        .filter(|n| !n.is_empty());
    let pcb = open_documents(k, DOCTYPE_PCB)?
        .into_iter()
        .next()
        .filter(|d| !d.project_dir.is_empty() && !d.project_name.is_empty())
        .map(|d| (d.project_dir, d.project_name));
    let (dir, name) = pcb
        .or_else(|| project_from_variables(k))
        .ok_or_else(|| McpError::no_document(NO_DOCUMENT))?;
    let file = sch_name.unwrap_or_else(|| format!("{name}.kicad_sch"));
    let file = Path::new(&file)
        .file_name()
        .ok_or_else(|| McpError::no_document(NO_DOCUMENT))?
        .to_owned();
    let p = Path::new(&dir).join(file);
    if !p.is_file() {
        return Err(McpError::no_document(format!(
            "no saved schematic: {} does not exist",
            p.display()
        )));
    }
    Ok(p)
}

// ---------------------------------------------------------------------------------------
// Reports (`resources/schemas/drc.v1.json`, `erc.v1.json` of KiCad 10).

fn need<'a>(v: &'a Value, key: &str, at: &str) -> Result<&'a Value, String> {
    v.get(key).ok_or_else(|| format!("{at}{key} is missing"))
}

fn need_str(v: &Value, key: &str, at: &str) -> Result<String, String> {
    need(v, key, at)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("{at}{key} is not a string"))
}

fn pos(v: &Value, at: &str) -> Result<Value, String> {
    let p = need(v, "pos", at)?;
    let n = |k: &str| {
        p.get(k)
            .and_then(Value::as_f64)
            .ok_or_else(|| format!("{at}pos.{k} is not a number"))
    };
    Ok(json!({"x": n("x")?, "y": n("y")?}))
}

fn units(r: &Value) -> Result<(), String> {
    match r.get("coordinate_units") {
        None => Ok(()),
        Some(Value::String(u)) if u == "mm" => Ok(()),
        Some(u) => Err(format!("coordinate_units is {u}, expected \"mm\"")),
    }
}

fn violation(v: &Value, at: &str) -> Result<Map<String, Value>, String> {
    if !v.is_object() {
        return Err(format!("{at} is not an object"));
    }
    let at = format!("{at}.");
    let mut items = Vec::new();
    let list = need(v, "items", &at)?
        .as_array()
        .ok_or_else(|| format!("{at}items is not a list"))?;
    for (i, it) in list.iter().enumerate() {
        let a = format!("{at}items[{i}].");
        items.push(json!({
            "uuid": need_str(it, "uuid", &a)?,
            "description": need_str(it, "description", &a)?,
            "pos": pos(it, &a)?,
        }));
    }
    let mut m = Map::new();
    m.insert("severity".into(), need_str(v, "severity", &at)?.into());
    m.insert("type".into(), need_str(v, "type", &at)?.into());
    m.insert(
        "description".into(),
        need_str(v, "description", &at)?.into(),
    );
    m.insert(
        "excluded".into(),
        v.get("excluded")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            .into(),
    );
    m.insert(
        "pos".into(),
        items.first().map_or(Value::Null, |i| i["pos"].clone()),
    );
    m.insert("items".into(), items.into());
    Ok(m)
}

fn list<'a>(r: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    need(r, key, "")?
        .as_array()
        .ok_or_else(|| format!("{key} is not a list"))
}

/// Findings of a DRC report: `violations`, `unconnected_items`, `schematic_parity`, each
/// finding with its `group`.
fn parse_drc(r: &Value) -> Result<Vec<Value>, String> {
    if !r.is_object() {
        return Err("report is not a JSON object".into());
    }
    units(r)?;
    let mut out = Vec::new();
    for group in ["violations", "unconnected_items", "schematic_parity"] {
        for (i, v) in list(r, group)?.iter().enumerate() {
            let mut m = violation(v, &format!("{group}[{i}]"))?;
            m.insert("group".into(), group.into());
            out.push(Value::Object(m));
        }
    }
    Ok(out)
}

/// Findings of an ERC report, each with the `sheet` path.
fn parse_erc(r: &Value) -> Result<Vec<Value>, String> {
    if !r.is_object() {
        return Err("report is not a JSON object".into());
    }
    units(r)?;
    let mut out = Vec::new();
    for (s, sheet) in list(r, "sheets")?.iter().enumerate() {
        let at = format!("sheets[{s}].");
        let path = need_str(sheet, "path", &at)?;
        let vs = need(sheet, "violations", &at)?
            .as_array()
            .ok_or_else(|| format!("{at}violations is not a list"))?;
        for (i, v) in vs.iter().enumerate() {
            let mut m = violation(v, &format!("{at}violations[{i}]"))?;
            m.insert("sheet".into(), path.clone().into());
            out.push(Value::Object(m));
        }
    }
    Ok(out)
}

fn answer(
    report: &Value,
    findings: Vec<Value>,
    sev: Severity,
    file: &Path,
    project_files: Option<Vec<String>>,
    warnings: Vec<Value>,
) -> Value {
    let mut counts = Map::new();
    counts.insert("error".into(), 0.into());
    counts.insert("warning".into(), 0.into());
    for f in &findings {
        let s = f["severity"].as_str().unwrap_or_default().to_owned();
        let n = counts.get(&s).and_then(Value::as_u64).unwrap_or(0) + 1;
        counts.insert(s, n.into());
    }
    let clean = findings.iter().all(|f| f["excluded"] == true);
    let mut a = json!({
        "clean": clean,
        "counts": counts,
        "findings": findings,
        "severity": sev.as_str(),
        "units": "mm",
        "file": file.to_string_lossy(),
        "kicad_version": report.get("kicad_version").cloned().unwrap_or(Value::Null),
        "warnings": warnings,
    });
    if let Some(p) = project_files {
        a["project_files"] = p.into();
    }
    a
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn drc(v: Value) -> Result<Vec<Value>, String> {
        parse_drc(&v)
    }

    fn item(x: f64) -> Value {
        json!({"uuid": "00000000-0000-0000-0000-000000000001", "description": "Track",
               "pos": {"x": x, "y": 2.5}})
    }

    #[test]
    fn drc_report_maps_to_findings() {
        let r = json!({
            "coordinate_units": "mm", "kicad_version": "10.0.8",
            "violations": [{"type": "clearance", "description": "Clearance violation",
                            "severity": "error", "items": [item(1.0), item(3.0)]}],
            "unconnected_items": [{"type": "unconnected_items", "description": "Missing",
                                   "severity": "warning", "excluded": true, "items": [item(4.0)]}],
            "schematic_parity": [],
        });
        let f = drc(r.clone()).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f[0]["pos"], json!({"x": 1.0, "y": 2.5}));
        assert_eq!(f[0]["group"], "violations");
        assert_eq!(f[0]["items"][1]["pos"]["x"], 3.0);
        assert_eq!(f[1]["excluded"], true);
        let a = answer(
            &r,
            f,
            Severity::All,
            Path::new("/p/b.kicad_pcb"),
            None,
            vec![],
        );
        assert_eq!(a["counts"], json!({"error": 1, "warning": 1}));
        assert_eq!(a["clean"], false);
        assert_eq!(a["kicad_version"], "10.0.8");
    }

    #[test]
    fn only_excluded_findings_are_clean() {
        let r = json!({"violations": [], "unconnected_items": [{"type": "u", "description": "d",
            "severity": "exclusion", "excluded": true, "items": []}], "schematic_parity": []});
        let f = drc(r.clone()).unwrap();
        assert_eq!(f[0]["pos"], Value::Null);
        let a = answer(&r, f, Severity::All, Path::new("b"), None, vec![]);
        assert_eq!(a["clean"], true);
        assert_eq!(a["counts"]["exclusion"], 1);
    }

    #[test]
    fn broken_reports_name_the_field() {
        let base = || json!({"violations": [], "unconnected_items": [], "schematic_parity": []});
        assert_eq!(drc(json!([])).unwrap_err(), "report is not a JSON object");
        assert_eq!(
            drc(json!({"violations": []})).unwrap_err(),
            "unconnected_items is missing"
        );
        let mut r = base();
        r["coordinate_units"] = json!("in");
        assert_eq!(
            drc(r).unwrap_err(),
            "coordinate_units is \"in\", expected \"mm\""
        );
        let mut r = base();
        r["violations"] = json!([{"type": "t", "description": "d", "severity": "error",
                                  "items": [{"uuid": "u", "description": "d", "pos": {"x": 1}}]}]);
        assert_eq!(
            drc(r).unwrap_err(),
            "violations[0].items[0].pos.y is not a number"
        );
        let mut r = base();
        r["violations"] = json!([{"type": "t", "description": "d", "items": []}]);
        assert_eq!(drc(r).unwrap_err(), "violations[0].severity is missing");
        assert_eq!(
            parse_erc(&json!({"sheets": [{"path": "/"}]})).unwrap_err(),
            "sheets[0].violations is missing"
        );
    }

    #[test]
    fn erc_report_keeps_the_sheet() {
        let r = json!({"coordinate_units": "mm", "sheets": [{"path": "/", "uuid_path": "/",
            "violations": [{"type": "pin_not_connected", "description": "Pin not connected",
                            "severity": "error", "items": [item(10.0)]}]}]});
        let f = parse_erc(&r).unwrap();
        assert_eq!(f[0]["sheet"], "/");
        assert_eq!(f[0]["type"], "pin_not_connected");
    }

    #[test]
    fn severity_argument() {
        let a = |v: Value| Severity::parse(v.as_object().unwrap());
        assert_eq!(a(json!({})).unwrap(), Severity::All);
        assert_eq!(
            a(json!({"severity": "warning"})).unwrap().flag(),
            "--severity-warning"
        );
        let e = a(json!({"severity": "loud"})).unwrap_err();
        assert_eq!(
            (e.code, e.message.as_str()),
            (-32602, "severity must be one of all, error, warning")
        );
    }

    #[test]
    fn temp_folder_is_private_and_removed() {
        let t = TempDir::new(&std::env::temp_dir()).unwrap();
        let p = t.0.clone();
        assert!(p.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(p.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        }
        drop(t);
        assert!(!p.exists());
    }
}
