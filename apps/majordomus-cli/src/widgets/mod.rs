//! Widgets: one declared view of existing capabilities, drawn in the UI and in an MCP Apps
//! host from one drawing the server makes (I5326).
//!
//! A widget is two files of the distribution, `share/widgets/<id>.yaml` and the Rhai script
//! beside it. The declaration names the capabilities it reads (`sources`) and the ones it
//! offers (`actions`); the script turns the answers into one [`Projection`]. Adding a widget
//! registers it nowhere: `widgets.list` discovers it, `widgets.read` answers it, and the UI
//! and every MCP host follow from those two.
//!
//! ```mermaid
//! flowchart LR
//!   caps["existing capabilities"] --> read["widgets.read<br/>(Rhai projection)"]
//!   read --> ui["/ui/widgets"]
//!   read --> app["MCP Apps host<br/>ui://majordomus/widget"]
//!   ui -- "action" --> caps
//!   app -- "action" --> caps
//! ```
//!
//! What a widget may not do:
//! - hold a fact. Every value comes from a source it names, and a source that failed is
//!   reported, never shown as a zero.
//! - carry out an action. It names the capability; the host calls that capability's own route
//!   or tool, so its own validation and authorization are the only ones there are.
//! - reach anything from its script. The engine is the sandbox of [`crate::script`]: no file,
//!   process, network or clock, and bounded work.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::capability::{CapabilityError, Context, Effect};

/// The directory of the distribution's `share/` that holds the declarations.
pub(crate) const DIR: &str = "widgets";

/// The format a declaration says it is written in.
const SCHEMA: &str = "majordomus-widget/v1";

/// The one UI resource every widget is drawn by in an MCP Apps host.
pub(crate) const APP_URI: &str = "ui://majordomus/widget";

/// The media type MCP Apps fixes for a UI resource (specification 2026-01-26).
pub(crate) const APP_MEDIA_TYPE: &str = "text/html;profile=mcp-app";

/// The capability whose tool the UI resource belongs to.
pub(crate) const READ: &str = "widgets.read";

/// The script that keeps a drawn widget current, one file for the UI and for an MCP Apps host.
/// It carries answers and submits; it draws nothing.
pub(crate) const SCRIPT: &str = "widget.js";

/// The placeholder an action's fixed input uses for the subject being shown, as a whole value
/// or inside one: `.ai/repo/project/intents/{subject}.yaml`.
const SUBJECT: &str = "{subject}";

/// A declaration as it is written.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    schema: String,
    id: String,
    title: String,
    description: String,
    icon: String,
    /// What the widget can be narrowed to, in one word: `Intent`.
    #[serde(default)]
    subject: Option<String>,
    sources: Vec<SourceDeclaration>,
    #[serde(default)]
    actions: Vec<ActionDeclaration>,
}

/// One capability a widget reads, under the name its script knows the answer by.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceDeclaration {
    name: String,
    capability: String,
    #[serde(default)]
    input: BTreeMap<String, Value>,
}

/// One capability a widget offers.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionDeclaration {
    id: String,
    title: String,
    capability: String,
    #[serde(default)]
    input: BTreeMap<String, Value>,
    #[serde(default)]
    fields: Vec<Field>,
    /// The input field that names the caller, filled by a host that has no session.
    #[serde(default)]
    identity: Option<String>,
    /// The input field that carries a retry key, so a repeated submit writes once.
    #[serde(default)]
    retry_key: Option<String>,
}

/// One value an action asks the person for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetField")]
pub struct Field {
    /// The input field it fills.
    pub name: String,
    /// What the person reads beside it.
    pub label: String,
    /// The longest value accepted.
    pub max_length: u32,
}

/// What a script answers: the whole of what a widget shows, as data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetProjection")]
pub struct Projection {
    /// One line: what the reader should know first.
    pub headline: String,
    /// The state in one word of the kit's status vocabulary (`ok`, `blocked`, `unknown`).
    pub state: String,
    /// What is shown, when the widget has a subject: the id of one of `choices`.
    #[serde(default)]
    pub subject: Option<String>,
    /// Everything the widget can be narrowed to.
    #[serde(default)]
    pub choices: Vec<Choice>,
    /// How far it is, when the sources say.
    #[serde(default)]
    pub progress: Option<Progress>,
    /// Single values.
    #[serde(default)]
    pub facts: Vec<Fact>,
    /// Lists, each with the sentence that stands in for an empty one.
    #[serde(default)]
    pub sections: Vec<Section>,
}

/// One thing a widget can be narrowed to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetChoice")]
pub struct Choice {
    /// Its id, sent back as `subject`.
    pub id: String,
    /// What a person reads.
    pub title: String,
}

/// A count of what is done out of what there is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetProgress")]
pub struct Progress {
    /// What is counted.
    pub label: String,
    /// How many are done.
    pub done: i64,
    /// How many there are.
    pub total: i64,
}

/// One named value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetFact")]
pub struct Fact {
    /// What it is.
    pub label: String,
    /// The value, as it is read.
    pub value: String,
}

/// A list under a heading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetSection")]
pub struct Section {
    /// The heading.
    pub title: String,
    /// What is said when there is nothing in it.
    pub empty: String,
    /// The entries, in the order the script put them.
    #[serde(default)]
    pub items: Vec<Item>,
}

/// One entry of a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "WidgetItem")]
pub struct Item {
    /// What it is.
    pub title: String,
    /// More about it.
    #[serde(default)]
    pub detail: String,
    /// Its state in one word, when it has one.
    #[serde(default)]
    pub state: String,
}

/// One source of a widget, with how its answer stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SourceView {
    /// The name the script knows it by.
    pub name: String,
    /// The capability asked.
    pub capability: String,
    /// The route that answers the same over HTTP, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Why it did not answer, when it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One action, resolved against the registry: how each host calls the capability itself.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ActionView {
    /// The action's id within the widget.
    pub id: String,
    /// What the button says.
    pub title: String,
    /// The capability it calls.
    pub capability: String,
    /// What the call changes, as the capability declares it.
    pub effect: Effect,
    /// The MCP tool an MCP host calls.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// The route a browser posts to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The input that is fixed, with the subject filled in.
    pub input: BTreeMap<String, Value>,
    /// The values the person gives.
    pub fields: Vec<Field>,
    /// The input field a host without a session names itself in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// The input field that carries a retry key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_key: Option<String>,
}

/// One widget as the gallery lists it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct WidgetSummary {
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// What it answers.
    pub description: String,
    /// The kit icon drawn beside the title.
    pub icon: String,
    /// What it can be narrowed to, in one word.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// The capabilities it reads.
    pub sources: Vec<SourceView>,
    /// The capabilities it offers.
    pub actions: Vec<ActionView>,
    /// Where the UI shows it.
    pub path: String,
    /// The MCP Apps resource that draws it.
    pub resource: String,
}

/// Every widget there is, and every declaration that could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct WidgetList {
    /// The widgets, by id.
    pub widgets: Vec<WidgetSummary>,
    /// What is wrong with a declaration that is not listed, the file named.
    pub problems: Vec<String>,
}

/// One widget, answered.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct WidgetView {
    /// The widget.
    pub widget: WidgetSummary,
    /// What it shows.
    pub view: Projection,
    /// The digest of everything shown: equal revisions are the same picture.
    pub revision: String,
    /// The same in plain text, for a host that draws nothing.
    pub text: String,
    /// The same drawn with the UI's kit, when the caller asked for the drawing. Every text in
    /// it is escaped by the element builder; a host shows it and adds no markup of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
}

/// The distribution's widget directory for this context.
fn directory(ctx: &Context) -> Result<PathBuf, String> {
    let root = Path::new(&ctx.index.repository.root);
    crate::share::Share::locate(ctx.index.share.as_deref(), root)
        .map(|s| s.dir().join(DIR))
        .map_err(|e| e.to_string())
}

/// Read every declaration of a directory, in the canonical order of their file names. A
/// distribution without the directory has no widgets, which is an answer.
fn declarations(dir: &Path) -> (Vec<Declaration>, Vec<String>) {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| entries.flatten().map(|e| e.file_name()))
        .map(|names| names.map(|n| n.to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.retain(|n| n.ends_with(".yaml"));
    crate::order::canonical_strings(&mut names);
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for name in names {
        let read = std::fs::read_to_string(dir.join(&name))
            .map_err(|e| e.to_string())
            .and_then(|text| declaration(&text, &name));
        match read {
            Ok(d) => found.push(d),
            Err(e) => problems.push(format!("{DIR}/{name}: {e}")),
        }
    }
    (found, problems)
}

/// One declaration, refused when its format or its id is not what the file says it is.
fn declaration(text: &str, file: &str) -> Result<Declaration, String> {
    let d: Declaration = crate::metadata::yaml::parse_into(text)?;
    if d.schema != SCHEMA {
        return Err(format!("schema is '{}', expected '{SCHEMA}'", d.schema));
    }
    if format!("{}.yaml", d.id) != file {
        return Err(format!(
            "declares id '{}', which is not its file name",
            d.id
        ));
    }
    Ok(d)
}

/// The widget resolved against the registry, or the capability it names that is not there.
fn resolve(ctx: &Context, d: &Declaration) -> Result<WidgetSummary, String> {
    let sources =
        d.sources
            .iter()
            .map(|s| {
                let c = ctx.registry.get(&s.capability).ok_or_else(|| {
                    format!("source '{}': no capability '{}'", s.name, s.capability)
                })?;
                if c.execution.effect != Effect::Read {
                    return Err(format!(
                        "source '{}': '{}' changes something, and a widget only reads",
                        s.name, s.capability
                    ));
                }
                Ok(SourceView {
                    name: s.name.clone(),
                    capability: s.capability.clone(),
                    path: c.exposure.http.as_ref().map(|h| h.path.clone()),
                    error: None,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
    let actions = d
        .actions
        .iter()
        .map(|a| {
            let c = ctx
                .registry
                .get(&a.capability)
                .ok_or_else(|| format!("action '{}': no capability '{}'", a.id, a.capability))?;
            let tool = c.exposure.mcp.as_ref().and_then(|m| m.tool.clone());
            let path = c.exposure.http.as_ref().map(|h| h.path.clone());
            // a button a host cannot carry out is refused here, not drawn
            if tool.is_none() || path.is_none() {
                return Err(format!(
                    "action '{}': '{}' needs both a route and a tool, so that every host can call it",
                    a.id, a.capability
                ));
            }
            Ok(ActionView {
                id: a.id.clone(),
                title: a.title.clone(),
                capability: a.capability.clone(),
                effect: c.execution.effect,
                tool,
                path,
                input: a.input.clone(),
                fields: a.fields.clone(),
                identity: a.identity.clone(),
                retry_key: a.retry_key.clone(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(WidgetSummary {
        id: d.id.clone(),
        title: d.title.clone(),
        description: d.description.clone(),
        icon: d.icon.clone(),
        subject: d.subject.clone(),
        sources,
        actions,
        path: format!("{}/{}", crate::ui::widgets::ROUTE, d.id),
        resource: APP_URI.into(),
    })
}

/// Every widget of the distribution.
pub(crate) fn list(ctx: &Context) -> Result<WidgetList, CapabilityError> {
    let dir = directory(ctx).map_err(CapabilityError::Internal)?;
    let (found, mut problems) = declarations(&dir);
    let mut widgets = Vec::new();
    for d in &found {
        match resolve(ctx, d) {
            Ok(w) => widgets.push(w),
            Err(e) => problems.push(format!("{DIR}/{}.yaml: {e}", d.id)),
        }
    }
    Ok(WidgetList { widgets, problems })
}

/// One widget: its sources asked, its script run over the answers.
pub(crate) fn read(
    ctx: &Context,
    id: &str,
    subject: Option<&str>,
    draw: bool,
) -> Result<WidgetView, CapabilityError> {
    let dir = directory(ctx).map_err(CapabilityError::Internal)?;
    let (found, _) = declarations(&dir);
    // the id is looked up among what was discovered and never joined to a path, so it can
    // name nothing but a declared widget
    let declared = found
        .iter()
        .find(|d| d.id == id)
        .ok_or_else(|| CapabilityError::NotFound(format!("no widget '{id}'")))?;
    let mut widget = resolve(ctx, declared).map_err(CapabilityError::Internal)?;
    let mut data = serde_json::Map::new();
    for (source, shown) in declared.sources.iter().zip(&mut widget.sources) {
        let input = serde_json::to_value(&source.input).unwrap_or_else(|_| json!({}));
        let answer = match ctx.execute(&source.capability, input) {
            Ok(value) => value,
            Err(e) => {
                shown.error = Some(crate::redaction::redact_secrets(&e.to_string()).text);
                Value::Null
            }
        };
        data.insert(source.name.clone(), answer);
    }
    let script = dir.join(format!("{}.rhai", declared.id));
    let text = std::fs::read_to_string(&script)
        .map_err(|e| CapabilityError::Internal(format!("{}: {e}", script.display())))?;
    let view = project(&text, Value::Object(data), subject)
        .map_err(|e| CapabilityError::Internal(format!("{DIR}/{id}.rhai: {e}")))?;
    let shown = view.subject.clone().unwrap_or_default();
    for action in &mut widget.actions {
        action.input.values_mut().for_each(|v| about(v, &shown));
    }
    let revision = revision(&widget, &view);
    let text = plain(&widget, &view);
    let mut answer = WidgetView {
        widget,
        view,
        revision,
        text,
        html: None,
    };
    if draw {
        answer.html = Some(crate::ui::widgets::draw(&answer).render());
    }
    Ok(answer)
}

/// Put the subject being shown in the place of its placeholder, however deep it stands.
fn about(value: &mut Value, subject: &str) {
    match value {
        Value::String(s) => *s = s.replace(SUBJECT, subject),
        Value::Array(items) => items.iter_mut().for_each(|v| about(v, subject)),
        Value::Object(fields) => fields.values_mut().for_each(|v| about(v, subject)),
        _ => {}
    }
}

/// Run one script's `project(data, subject)` in the sandbox and read what it answered as the
/// typed view. A field the view does not have is refused, so a typo in a script is an error
/// with a name and never a value nobody sees.
fn project(script: &str, data: Value, subject: Option<&str>) -> Result<Projection, String> {
    let engine = crate::script::engine(&crate::script::Limits::default(), || false);
    let ast = engine.compile(script).map_err(|e| e.to_string())?;
    let data = rhai::serde::to_dynamic(data).map_err(|e| e.to_string())?;
    let answer: rhai::Dynamic = engine
        .call_fn(
            &mut rhai::Scope::new(),
            &ast,
            "project",
            (data, subject.unwrap_or_default().to_string()),
        )
        .map_err(|e| e.to_string())?;
    let view: Projection = rhai::serde::from_dynamic(&answer).map_err(|e| e.to_string())?;
    Ok(view)
}

/// The digest of what is shown, without when it was read.
fn revision(widget: &WidgetSummary, view: &Projection) -> String {
    let bytes = serde_json::to_vec(&(widget, view)).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The widget in plain text: what a host that draws nothing shows.
fn plain(widget: &WidgetSummary, view: &Projection) -> String {
    let mut lines = vec![
        format!("{} [{}]", widget.title, view.state),
        view.headline.clone(),
    ];
    if let Some(p) = &view.progress {
        lines.push(format!("{}: {} of {}", p.label, p.done, p.total));
    }
    lines.extend(
        view.facts
            .iter()
            .map(|f| format!("{}: {}", f.label, f.value)),
    );
    for s in &view.sections {
        lines.push(format!("{}:", s.title));
        if s.items.is_empty() {
            lines.push(format!("  {}", s.empty));
        }
        for i in &s.items {
            let state = match i.state.is_empty() {
                true => String::new(),
                false => format!(" [{}]", i.state),
            };
            lines.push(format!("  - {}{state}", i.title));
        }
    }
    for s in widget.sources.iter() {
        if let Some(e) = &s.error {
            lines.push(format!("Not read: {} ({e})", s.capability));
        }
    }
    lines.join("\n")
}

/// The document an MCP Apps host puts in its sandboxed frame: the UI's own stylesheet and the
/// one script, inline, because the frame may reach no server. It carries no data and no
/// secret; everything it shows arrives through the host.
pub(crate) fn app(ctx: &Context) -> Result<String, String> {
    let root = Path::new(&ctx.index.repository.root);
    let share =
        crate::share::Share::locate(ctx.index.share.as_deref(), root).map_err(|e| e.to_string())?;
    let file = |name: &str| {
        let path = share.dir().join(crate::ui::ASSETS_DIR).join(name);
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    Ok(document(&file(crate::ui::STYLESHEET)?, &file(SCRIPT)?))
}

fn document(css: &str, script: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Majordomus widget</title><style>{css}</style></head>\
         <body class=\"mj-body mj-ui\"><mj-widget data-host=\"mcp\"></mj-widget>\
         <script>{script}</script></body></html>\n"
    )
}

#[cfg(test)]
mod tests;
