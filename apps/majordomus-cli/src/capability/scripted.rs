//! Capabilities defined by a file: a YAML definition and the Rhai script beside it (ADR 0069).
//!
//! Two directories hold them, `share/capabilities/` of the tool and `.ai/repo/capabilities/` of the
//! repository. A definition that holds becomes an entry of the one registry like any builtin:
//! listed, described, validated, benchmarked, and projected on HTTP, MCP and the reference by
//! the projections that exist. Nothing is registered anywhere else, and nothing is compiled.
//!
//! What a definition does not say is derived, and where deriving is not possible it is refused:
//!
//! - its **route and tool** from its id;
//! - its **effect** is reading, and a definition that calls something else is refused;
//! - that it answers **only this machine**, from whether anything it calls does;
//! - for a member of a [`Contract`], its **input, output, entry and bounds** from the contract.
//!
//! A definition that does not hold is a diagnostic naming the file and the field, and every
//! other one loads. A definition of the repository runs only as it is committed: what nobody
//! could review does not answer a request. `--discovery filesystem`, which reads the work tree for
//! everything else too, is how its author tries it first.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::benchmark::{CaseContext, NamedCase};
use super::contract::{self, Contract};
use super::handler::{CapabilityError, Context, Executable, Handler};
use super::model::{
    Availability, BenchmarkPolicy, CachePolicy, Capability, CapabilityId, CapabilityKind, Effect,
    ExecutionPolicy, Exposure, HttpExposure, HttpMethod, McpExposure, ModuleId, Provenance,
    Stability, Visibility,
};
use super::schema::CanonicalSchema;
use crate::model::Diagnostic;
use crate::script::{Grant, Program};

/// The version of the format.
pub(crate) const FORMAT: &str = "capability/v1";

/// Where the repository keeps its own.
pub(crate) const REPOSITORY: &str = ".ai/repo/capabilities";

/// Where the tool keeps the ones it ships, inside the share directory.
pub(crate) const SHIPPED: &str = "capabilities";

/// A capability defined by a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    /// The format: `capability/v1`.
    pub schema: String,
    /// The id, `<namespace>.<name>`. The namespace is one no builtin module has.
    pub id: String,
    /// A short title.
    pub title: String,
    /// What it answers. For a saver scene, this is the caption: what its marks are.
    pub description: String,
    /// The contract it is a member of, which then fixes its input, output and bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implements: Option<String>,
    /// The script, a file beside this one; the definition's own name with `.rhai` by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// The JSON Schema of the input; absent, it takes none. Not with `implements`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    /// The JSON Schema of the output. Required, but not with `implements`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    /// The settings a member takes, as JSON Schema properties, each with its `default`.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub config: Map<String, Value>,
    /// The exact ids the script may call through `cap`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<String>,
    /// Words to find it by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Inputs it is tested and benchmarked with; one empty input by default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<Case>,
    /// Where it was taken from, when it was written elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

/// The document schema of the kind `capability`, from the type the files are read into.
pub(crate) fn document_schema() -> Value {
    // a derived schema is an object, so the two members are always added to it
    let derived = serde_json::to_value(schemars::schema_for!(Definition)).ok();
    let mut top: Map<String, Value> = derived
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    top.insert(
        "$id".into(),
        json!(format!("https://majordomus.dev/schemas/{SCHEMA_FILE}")),
    );
    top.insert(
        "x-majordomus-schema".into(),
        json!("majordomus.capability/v1"),
    );
    Value::Object(top)
}

/// Where [`document_schema`] is kept, inside the schemas of the share directory.
pub(crate) const SCHEMA_FILE: &str = "majordomus/capability/capability.v1.schema.json";

/// A named input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// A short stable name.
    pub name: String,
    /// The input; absent, an empty one.
    #[serde(default = "nothing")]
    pub input: Value,
}

fn nothing() -> Value {
    json!({})
}

/// Where a vendored definition came from, and which bytes its script had there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    /// The repository.
    pub url: String,
    /// The commit.
    pub commit: String,
    /// SHA-256 of the script, hexadecimal; a script that differs is refused.
    pub sha256: String,
}

/// A definition that held, with its compiled script.
pub(crate) struct Scripted {
    pub(crate) definition: Definition,
    pub(crate) program: Arc<Program>,
    /// The values of `config`.
    pub(crate) config: Value,
    contract: Option<Contract>,
    /// The definition's path, as a reader finds it.
    path: String,
    local_only: bool,
    input: CanonicalSchema,
    output: CanonicalSchema,
    admits: jsonschema::Validator,
    answers: jsonschema::Validator,
}

/// What loading the definitions came to.
#[derive(Default)]
pub struct Loaded {
    pub(crate) scripted: Vec<Arc<Scripted>>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

/// What a script may call: each id with whether it only reads and whether it answers only
/// this machine.
type Known = BTreeMap<String, (bool, bool)>;

/// What a projection knows a capability by besides its id; two capabilities cannot share one.
fn places(e: &Exposure) -> Vec<String> {
    let tool = e.mcp.as_ref().and_then(|m| m.tool.clone());
    let route = e.http.as_ref().map(|h| h.path.clone());
    tool.into_iter().chain(route).collect()
}

/// Read every definition. `builtin` is what the definitions may call and whose namespaces they
/// may not use; `uncommitted` also takes repository files that differ from the commit.
pub(crate) fn load<'a>(
    share: Option<&Path>,
    root: &Path,
    builtin: impl Iterator<Item = &'a Capability>,
    uncommitted: bool,
) -> Loaded {
    let mut known = Known::new();
    let mut reserved = BTreeSet::new();
    let mut taken = BTreeMap::new();
    for c in builtin {
        for place in places(&c.exposure) {
            taken.insert(place, c.id.to_string());
        }
        let reads = c.execution.effect == Effect::Read;
        known.insert(c.id.to_string(), (reads, c.execution.local_only));
        reserved.insert(c.id.namespace().to_string());
    }
    let mut loaded = Loaded::default();
    let mut held: Vec<Scripted> = Vec::new();
    let shipped = share.map(|s| (s.join(SHIPPED), format!("share/{SHIPPED}")));
    let own = (root.join(REPOSITORY), REPOSITORY.to_string());
    for (is_own, (dir, name)) in shipped.into_iter().map(|d| (false, d)).chain([(true, own)]) {
        let files = definitions(&dir);
        if files.is_empty() {
            continue;
        }
        let moved = if is_own && !uncommitted {
            differing(root)
        } else {
            Ok(BTreeSet::new())
        };
        for file in files {
            let path = format!("{name}/{file}");
            let read = moved
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|moved| read(&dir, &file, &name, moved))
                .and_then(|s| {
                    let namespace = s.definition.id.split('.').next().unwrap_or_default();
                    if reserved.contains(namespace) {
                        return Err(format!("id: {namespace:?} is a builtin module's namespace"));
                    }
                    if let Some(h) = held.iter().find(|h| h.definition.id == s.definition.id) {
                        return Err(format!("id: {} is defined by {}", h.definition.id, h.path));
                    }
                    let places = places(&s.exposure());
                    if let Some((place, by)) = places.iter().find_map(|p| Some((p, taken.get(p)?)))
                    {
                        return Err(format!("id: it would be {place}, which {by} is"));
                    }
                    taken.extend(places.into_iter().map(|p| (p, s.definition.id.clone())));
                    Ok(s)
                });
            match read {
                Ok(s) => held.push(s),
                Err(reason) => loaded.refuse(&path, &reason),
            }
        }
    }
    loaded.resolve(held, known);
    loaded
}

impl Loaded {
    /// Hands every diagnostic on to `sink`, each logged once with its code and its file, so
    /// what the loader refused reaches the index and the log by one road and none is kept.
    pub(crate) fn report_into(&mut self, sink: &mut Vec<Diagnostic>) {
        for d in &self.diagnostics {
            let path = d.path.as_deref().unwrap_or("-");
            tracing::error!(code = %d.code, source_path = path, "{}", d.message);
        }
        sink.append(&mut self.diagnostics);
    }

    fn refuse(&mut self, path: &str, reason: &str) {
        self.diagnostics.push(Diagnostic::error(
            "capability_refused",
            Some(path.to_string()),
            format!("not loaded: {reason}"),
        ));
    }

    /// Admit each definition once everything it calls is known; what is left over calls
    /// something unknown, or itself.
    fn resolve(&mut self, mut held: Vec<Scripted>, mut known: Known) {
        loop {
            let (ready, rest): (Vec<_>, Vec<_>) = held
                .into_iter()
                .partition(|s| s.definition.calls.iter().all(|c| known.contains_key(c)));
            held = rest;
            if ready.is_empty() {
                break;
            }
            for mut s in ready {
                let writes = s.definition.calls.iter().find(|c| !known[c.as_str()].0);
                if let Some(id) = writes {
                    let reason = format!("calls: {id} changes something, and a script only reads");
                    self.refuse(&s.path, &reason);
                    continue;
                }
                s.local_only = s.definition.calls.iter().any(|c| known[c.as_str()].1);
                known.insert(s.definition.id.clone(), (true, s.local_only));
                self.scripted.push(Arc::new(s));
            }
        }
        let waiting: BTreeSet<String> = held.iter().map(|s| s.definition.id.clone()).collect();
        for s in held {
            let calls = s.definition.calls.iter();
            let unknown: Vec<&str> = calls
                .clone()
                .filter(|c| !known.contains_key(*c) && !waiting.contains(*c))
                .map(String::as_str)
                .collect();
            let reason = if unknown.is_empty() {
                "calls: it reaches itself, or a definition that was refused".to_string()
            } else {
                format!("calls: no capability {}", unknown.join(", "))
            };
            self.refuse(&s.path, &reason);
        }
        crate::order::canonical(&mut self.scripted);
    }
}

impl crate::order::Ordered for Arc<Scripted> {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain(&self.definition.id, &self.definition.id)
    }
}

/// The definitions of a directory, by name; none when there is no directory.
fn definitions(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".yaml"))
        .collect();
    crate::order::canonical_strings(&mut files);
    files
}

/// The repository's capability files that are not what the commit holds: changed, staged, new
/// or ignored.
fn differing(root: &Path) -> Result<BTreeSet<String>, String> {
    let unknown = |e: String| format!("whether it is committed could not be asked: {e}");
    let ran = crate::git::read_only(root)
        .args(["status", "--porcelain=v1", "-z", "--no-renames"])
        .args([
            "--untracked-files=all",
            "--ignored=matching",
            "--",
            REPOSITORY,
        ])
        .output();
    // git that cannot be started and git that answers with a failure are one refusal
    let out = ran
        .as_ref()
        .map_err(ToString::to_string)
        .and_then(|out| {
            if out.status.success() {
                Ok(out)
            } else {
                Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
            }
        })
        .map_err(unknown)?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter_map(|line| line.get(3..))
        .map(str::to_string)
        .collect())
}

/// A file of `dir`, when it is one: no link, and no path to somewhere else.
fn text(dir: &Path, file: &str, name: &str, moved: &BTreeSet<String>) -> Result<String, String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if file.starts_with('.') || !file.chars().all(plain) {
        return Err(format!("{file:?} is not a file name (A-Z a-z 0-9 . _ -)"));
    }
    let relative = format!("{name}/{file}");
    // a directory nobody committed is reported as itself
    let above = |m: &String| m.ends_with('/') && relative.starts_with(m.as_str());
    if moved.contains(&relative) || moved.iter().any(above) {
        return Err(format!(
            "{relative} differs from the commit; commit it, or try it with --discovery filesystem"
        ));
    }
    let path = dir.join(file);
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Err(format!("{relative} is not a regular file")),
        Err(e) => return Err(format!("{relative}: {e}")),
    }
    std::fs::read_to_string(&path).map_err(|e| format!("{relative}: {e}"))
}

/// One definition, judged on its own.
fn read(dir: &Path, file: &str, name: &str, moved: &BTreeSet<String>) -> Result<Scripted, String> {
    let source = text(dir, file, name, moved)?;
    let definition: Definition = crate::metadata::yaml::parse_into(&source)?;
    let d = &definition;
    if d.schema != FORMAT {
        return Err(format!("schema: {:?} is not {FORMAT:?}", d.schema));
    }
    let id = CapabilityId::parse(&d.id).map_err(|e| format!("id: {e}"))?;
    let local = d.id.split_once('.').map(|(_, l)| l).unwrap_or_default();
    let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if !local
        .split('.')
        .all(|w| !w.is_empty() && w.chars().all(word))
    {
        return Err(format!(
            "id: {local:?} is not words of a-z 0-9 - joined by dots"
        ));
    }
    for (field, value) in [("title", &d.title), ("description", &d.description)] {
        if value.trim().is_empty() {
            return Err(format!("{field}: it is empty"));
        }
    }
    let contract = d.implements.as_deref().map(contract::find).transpose()?;
    let (input, output) = match &contract {
        Some(c) => {
            if id.namespace() != c.namespace {
                return Err(format!("id: a {} is named {}.<name>", c.id, c.namespace));
            }
            if d.input.is_some() || d.output.is_some() || !d.cases.is_empty() {
                return Err(format!("input, output and cases are {}'s to say", c.id));
            }
            if !d.calls.is_empty() {
                return Err(format!("calls: {} gives a member all it may read", c.id));
            }
            for place in d.description.split('{').skip(1) {
                let word = place.split('}').next().unwrap_or_default();
                if !c.words.contains(&word) {
                    let known = c.words.join(", ");
                    return Err(format!("description: {{{word}}} is not one of {known}"));
                }
            }
            (arguments(c), (c.output)())
        }
        None => {
            if !d.config.is_empty() {
                return Err("config: only a member of a contract is configured; use input".into());
            }
            let output = d.output.clone().ok_or("output: it is missing")?;
            inline(&output, "output")?;
            d.input.iter().try_for_each(|s| inline(s, "input"))?;
            let input = d.input.clone().map(|s| object(s, "input")).transpose()?;
            let input = input.map_or_else(CanonicalSchema::empty, |s| named(&d.id, "input", s));
            (input, named(&d.id, "output", output))
        }
    };
    let config = defaults(&d.config)?;
    let checked = validator(&input, "input")?;
    let answers = validator(&output, "output")?;
    let mut inputs = d.cases.iter();
    let wrong = inputs.find_map(|c| Some((&c.name, checked.validate(&c.input).err()?)));
    if let Some((case, e)) = wrong {
        return Err(format!("cases: {case}: {e}"));
    }
    if contract.is_none() && d.cases.is_empty() && checked.validate(&json!({})).is_err() {
        return Err("cases: the input is not optional, so one must show what it is".into());
    }
    let stem = file.trim_end_matches(".yaml");
    let script = d.script.clone().unwrap_or_else(|| format!("{stem}.rhai"));
    let body = text(dir, &script, name, moved).map_err(|e| format!("script: {e}"))?;
    let (entry, arity) = match &contract {
        Some(c) => (c.entry, (c.arguments)().len()),
        None => (ENTRY, 1),
    };
    let program = Program::compile(&format!("{name}/{script}"), &body, entry, arity)
        .map_err(|e| e.to_string())?;
    if let Some(o) = &d.origin {
        if o.sha256 != program.digest {
            return Err(format!(
                "origin: the script is {}, not the {} it was taken as",
                program.digest, o.sha256
            ));
        }
    }
    Ok(Scripted {
        path: format!("{name}/{file}"),
        program: Arc::new(program),
        config,
        contract,
        local_only: false,
        input,
        output,
        admits: checked,
        answers,
        definition,
    })
}

/// The function a definition without a contract is called by.
const ENTRY: &str = "run";

fn validator(schema: &CanonicalSchema, field: &str) -> Result<jsonschema::Validator, String> {
    jsonschema::validator_for(&schema.schema).map_err(|e| format!("{field}: {e}"))
}

/// An object schema that admits nothing it does not name, whether or not the author said so.
fn object(mut schema: Value, field: &str) -> Result<Value, String> {
    let Some(map) = schema
        .as_object_mut()
        .filter(|m| m.contains_key("properties"))
    else {
        return Err(format!(
            "{field}: it is not an object schema with properties"
        ));
    };
    map.insert("type".into(), json!("object"));
    map.entry("additionalProperties").or_insert(json!(false));
    Ok(schema)
}

/// A schema under the component name a projection knows it by: `plan-size.by-state.output`. An id
/// is unique and no Rust type has a dot in its name, so it can meet no other component.
fn named(id: &str, part: &str, schema: Value) -> CanonicalSchema {
    CanonicalSchema {
        name: Some(format!("{id}.{part}")),
        schema,
    }
}

/// Refuse a schema that names shared parts: a projection lifts those out by name, where one of
/// them could meet another document's.
fn inline(schema: &Value, field: &str) -> Result<(), String> {
    let shared = |m: &Map<String, Value>| {
        let names = ["$defs", "definitions", "$ref", "$id"];
        names.into_iter().find(|k| m.contains_key(*k))
    };
    match schema {
        Value::Object(m) => match shared(m) {
            Some(key) => Err(format!(
                "{field}: {key} is not taken; write the shape in place"
            )),
            None => m.values().try_for_each(|v| inline(v, field)),
        },
        Value::Array(items) => items.iter().try_for_each(|v| inline(v, field)),
        _ => Ok(()),
    }
}

/// A contract's arguments as one object: the input a member is called with through the registry.
fn arguments(c: &Contract) -> CanonicalSchema {
    let mut properties = Map::new();
    let mut definitions = Map::new();
    for (name, schema) in (c.arguments)() {
        let mut schema = schema.schema;
        if let Some(Value::Object(defs)) = schema.as_object_mut().and_then(|m| m.remove("$defs")) {
            definitions.extend(defs);
        }
        properties.insert(name.to_string(), schema);
    }
    let required: Vec<&String> = properties.keys().collect();
    let schema = json!({
        "type": "object", "additionalProperties": false, "required": required,
        "properties": properties, "$defs": definitions,
    });
    CanonicalSchema { name: None, schema }
}

/// The defaults of a `config`, each a value its own schema admits.
fn defaults(config: &Map<String, Value>) -> Result<Value, String> {
    let mut values = Map::new();
    for (key, schema) in config {
        let default = schema
            .get("default")
            .ok_or_else(|| format!("config.{key}: it has no default"))?;
        let field = format!("config.{key}");
        jsonschema::validator_for(schema)
            .map_err(|e| format!("{field}: {e}"))?
            .validate(default)
            .map_err(|e| format!("{field}: {e}"))?;
        values.insert(key.clone(), default.clone());
    }
    Ok(Value::Object(values))
}

impl std::fmt::Debug for Scripted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scripted")
            .field("definition", &self.definition)
            .field("program", &self.program.digest)
            .finish_non_exhaustive()
    }
}

impl Scripted {
    /// The id of the contract it is a member of.
    pub(crate) fn implements(&self) -> Option<&'static str> {
        self.contract.as_ref().map(|c| c.id)
    }

    /// The name inside its namespace.
    pub(crate) fn name(&self) -> &str {
        let id = &self.definition.id;
        id.split_once('.').map_or(id.as_str(), |(_, name)| name)
    }

    /// The registry's entry: descriptor, handler and cases, everything derived.
    pub(crate) fn executable(self: &Arc<Self>) -> Executable {
        let d = &self.definition;
        let kind = CapabilityKind::Query;
        let exposure = self.exposure();
        let mut execution = ExecutionPolicy::classify(kind).stoppable();
        if self.local_only {
            execution = execution.reads_only_locally();
        }
        let cases = Arc::clone(self);
        Executable {
            capability: Capability {
                id: CapabilityId::unchecked(&d.id),
                module: ModuleId::unchecked(""),
                kind,
                title: d.title.clone(),
                description: d.description.clone(),
                input: self.input.clone(),
                output: self.output.clone(),
                availability: Availability::classify(kind, &exposure),
                visibility: Visibility::classify(&exposure),
                execution,
                skill: None,
                exposure,
                provenance: Provenance::Scripted {
                    path: self.path.clone(),
                    script: self.program.file.clone(),
                    digest: self.program.digest.clone(),
                    implements: self.implements().map(str::to_string),
                },
                stability: Stability::Experimental,
                tags: d.tags.clone(),
                benchmark: BenchmarkPolicy::Required,
                cache: CachePolicy::Disabled,
            },
            handler: Arc::new(Run(Arc::clone(self))),
            cases: Arc::new(move |_: &CaseContext<'_>| cases.cases()),
        }
    }

    /// A member is reached through its host; anything else by a route and a tool its id names.
    fn exposure(&self) -> Exposure {
        if self.contract.is_some() {
            return Exposure::default();
        }
        let id = &self.definition.id;
        // a query string carries words and numbers; anything deeper is a body
        let (properties, _) = self.input.properties();
        let flat = properties.iter().all(|(_, p)| {
            let is = |t: &str| p.get("type").and_then(Value::as_str) == Some(t);
            ["string", "integer", "number", "boolean"]
                .into_iter()
                .any(is)
        });
        let method = if flat {
            HttpMethod::Get
        } else {
            HttpMethod::Post
        };
        Exposure {
            mcp: Some(McpExposure {
                tool: Some(format!("majordomus_{}", id.replace(['.', '-'], "_"))),
                resource: None,
            }),
            http: Some(HttpExposure {
                method,
                path: format!("{}{}", HttpExposure::PREFIX, id.replace('.', "/")),
            }),
            cli: None,
        }
    }

    /// The inputs it is tested and benchmarked with.
    fn cases(&self) -> Vec<NamedCase<Value>> {
        if let Some(c) = &self.contract {
            let names: Vec<_> = (c.arguments)().into_iter().map(|(name, _)| name).collect();
            let fixtures = (c.fixtures)().into_iter();
            return fixtures
                .map(|(case, values)| {
                    let mut input: Map<String, Value> =
                        names.iter().map(ToString::to_string).zip(values).collect();
                    // the member's own settings in place of the contract's, where it takes any
                    input.entry(CONFIG).and_modify(|v| *v = self.config.clone());
                    NamedCase::new(case, Value::Object(input))
                })
                .collect();
        }
        if self.definition.cases.is_empty() {
            return vec![NamedCase::new("default", json!({}))];
        }
        let cases = self.definition.cases.iter();
        cases
            .map(|c| NamedCase::new(c.name.clone(), c.input.clone()))
            .collect()
    }
}

/// The argument of a contract that carries a member's settings.
pub(crate) const CONFIG: &str = "config";

/// The handler: validate, run, validate.
struct Run(Arc<Scripted>);

impl Handler for Run {
    fn call(&self, ctx: &Context, input: Value) -> Result<Value, CapabilityError> {
        let s = &self.0;
        s.admits
            .validate(&input)
            .map_err(|e| CapabilityError::InvalidInput(e.to_string()))?;
        let mut grant = Grant {
            calls: s.definition.calls.iter().cloned().collect(),
            ..Grant::default()
        };
        let (entry, args) = match &s.contract {
            Some(c) => {
                grant.limits = c.limits;
                let names = (c.arguments)().into_iter();
                let args = names
                    .map(|(name, _)| input.get(name).cloned().unwrap_or_default())
                    .collect();
                (c.entry, args)
            }
            None => (ENTRY, vec![input]),
        };
        let output = s.program.run(ctx, entry, &args, &grant)?;
        s.answers.validate(&output).map_err(|e| {
            CapabilityError::Internal(format!(
                "{}: its answer is not its declared output: {}: {e}",
                s.program.file,
                e.instance_path()
            ))
        })?;
        Ok(output)
    }
}

#[cfg(test)]
mod tests;
