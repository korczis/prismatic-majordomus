//! Document regions: the generated parts of hand-written Markdown (I4263).
//!
//! A provider projection owns a whole bootstrap file, or one unnamed region of it. A document
//! region is the same idea turned towards the documents people write: any Markdown file may
//! hold any number of named regions, each written by a named generator out of the layer —
//! the plan, the rules, the commands, the profiles, the registry — and the rest of the file
//! stays the author's. The policy declares them (`documents.regions[]`), `majordomus
//! generate` and `majordomus update` rewrite them, `generate --check` refuses a stale one,
//! and `majordomus doctor` reports one edited by hand from the hash its begin marker carries.
//!
//! ```markdown
//! Whatever the author wrote.
//!
//! <!-- majordomus:begin region=glance generator=glance content=0123456789abcdef (generated; edit the policy, then run majordomus update) -->
//!
//! ... written by the generator ...
//!
//! <!-- majordomus:end region=glance -->
//! ```
//!
//! The hash covers the text between the two marker lines and nothing else, so a region stays
//! byte-stable while what it shows is unchanged: a region carries no number that churns on
//! every commit unless its generator is asked for one, which is what lets a document as busy
//! as the README hold one without conflicting on every merge. Markers inside a fenced code
//! block are an example and never a region.
//!
//! There is one registry of generators, [`GENERATORS`]: adding one is a function and a line
//! there, and every target of every repository can use it the next build.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::App;
use crate::capability::Provenance;
use crate::error::{Error, Result};
use crate::generate::{Artifact, ArtifactFormat, Document};
use crate::index::Index;
use crate::plan::{Plan, MILESTONE, MILESTONE_STATUSES};
use crate::policy::{is_safe_relative, sha256_hex, DocumentRegion, DocumentRoute, LoadedPolicy};

/// What every begin marker of a document region starts with.
pub(crate) const BEGIN: &str = "<!-- majordomus:begin region=";
/// What every end marker of a document region starts with.
pub(crate) const END: &str = "<!-- majordomus:end region=";
/// The document id every artifact of this projection carries, before its target's path.
pub(crate) const DOCUMENT_PREFIX: &str = "regions/";
/// The schema the glance document declares.
pub(crate) const GLANCE_SCHEMA: &str = "majordomus/glance/v1";
/// Where the live badges render from: shields.io reads `<site>/badges/<id>.json`.
pub(crate) const BADGE_ENDPOINT: &str = "https://img.shields.io/endpoint?url=";

/// The kinds of page `documents.routes[]` may route to the repository's site.
pub(crate) const ROUTE_KINDS: &[&str] = &[
    "release",
    "rules",
    "adrs",
    "skills",
    "plan",
    "milestone",
    "cases",
    "profiles",
];

/// The tool's own pages, on the site its distribution model names: what the tool is (its
/// capabilities, its commands) is documented there for every repository that uses it.
const TOOL_REGISTRY: &str = "/registry/";
const TOOL_COMMAND: &str = "/commands/{id}/";

/// Where a generated link goes. A page of this repository goes to the route the policy
/// declares for its kind on `site_url`, else to its source in the repository; a page of the
/// tool goes to the tool's own site, when its distribution names one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Links<'a> {
    site_url: Option<&'a str>,
    routes: &'a [DocumentRoute],
    tool_site: Option<&'a str>,
}

impl<'a> Links<'a> {
    /// Links under `site_url` by `routes`, and to the tool's pages under `tool_site`.
    pub(crate) fn new(
        site_url: Option<&'a str>,
        routes: &'a [DocumentRoute],
        tool_site: Option<&'a str>,
    ) -> Self {
        Links {
            site_url: site_url.map(|s| s.trim_end_matches('/')),
            routes,
            tool_site: tool_site.map(|s| s.trim_end_matches('/')),
        }
    }

    /// The page of a `kind` of this repository's object `id`, else `source`.
    pub(crate) fn repo(&self, kind: &str, id: &str, source: &str) -> String {
        match (self.site_url, self.routes.iter().find(|r| r.kind == kind)) {
            (Some(site), Some(route)) => format!("{site}{}", route.path.replace("{id}", id)),
            _ => source.to_string(),
        }
    }

    /// A page of the tool itself, when its distribution names the site that has it.
    pub(crate) fn tool(&self, path: &str, id: &str) -> Option<String> {
        self.tool_site
            .map(|site| format!("{site}{}", path.replace("{id}", id)))
    }
}

/// Refuse a route of a kind no generator links.
pub(crate) fn check_routes(routes: &[DocumentRoute]) -> std::result::Result<(), String> {
    match routes
        .iter()
        .find(|r| !ROUTE_KINDS.contains(&r.kind.as_str()))
    {
        Some(r) => Err(format!(
            "documents.routes names kind '{}', and the kinds are: {}",
            r.kind,
            ROUTE_KINDS.join(", ")
        )),
        None => Ok(()),
    }
}

/// A layer section's directory, as the manifest declares it, with a trailing slash.
fn section(index: &Index, name: &str) -> String {
    index
        .repository
        .sections
        .get(name)
        .map(|p| format!("{}/", p.trim_end_matches('/')))
        .unwrap_or_else(|| format!(".ai/repo/{name}/"))
}

/// A Markdown link to `href`, or the text alone when there is none.
fn linked(text: &str, href: Option<&str>) -> String {
    match href {
        Some(h) => format!("[{text}]({h})"),
        None => text.to_string(),
    }
}

/// Everything a generator may read: the layer, the plan, the registry's size, the tool's data
/// directory, and where links go.
pub(crate) struct Inputs<'a> {
    /// The index of the layer.
    pub(crate) index: &'a Index,
    /// The derived plan.
    pub(crate) plan: &'a Plan,
    /// How many builtin capabilities the registry holds.
    pub(crate) builtin_capabilities: usize,
    /// The tool distribution's data directory (`share/`).
    pub(crate) share: &'a Path,
    /// Where links go.
    pub(crate) links: Links<'a>,
    /// The site that publishes the glance as live badges, when there is one.
    pub(crate) badges: Option<&'a str>,
}

/// One generator: its name in the policy, what it writes, and the function that writes it.
pub(crate) struct Generator {
    /// The name `documents.regions[].generator` takes.
    pub(crate) name: &'static str,
    /// One line: what the region shows.
    pub(crate) summary: &'static str,
    /// The body of the region, or why it cannot be written.
    pub(crate) render: fn(&Inputs) -> std::result::Result<String, String>,
}

/// Every generator, in the order the documentation lists them. Adding one is a function and
/// a line here.
pub(crate) const GENERATORS: &[Generator] = &[
    Generator {
        name: "glance",
        summary: "the layer at a glance: release, capabilities, rules, decisions, skills, issues and test cases, each linked to its page; live badges where the site publishes them",
        render: render_glance,
    },
    Generator {
        name: "plan-status",
        summary: "the active milestone and the milestones counted by derived status, each linked to the plan",
        render: render_plan_status,
    },
    Generator {
        name: "commands",
        summary: "every public command of the shell tool with what it answers, what it may change and its exit codes, from share/commands.yaml, and the exit-code contract from the tool's own usage text",
        render: render_commands,
    },
    Generator {
        name: "profiles",
        summary: "every execution profile with its capability class, effort, verbosity, context, verification and checkpoint interval",
        render: render_profiles,
    },
    Generator {
        name: "region-generators",
        summary: "this list: every generator a region may name",
        render: render_generators,
    },
];

/// The generator a region names.
pub(crate) fn generator(name: &str) -> Option<&'static Generator> {
    GENERATORS.iter().find(|g| g.name == name)
}

// ---------------------------------------------------------------- markers and splicing

/// The begin marker of region `name`, written by `generator`, over `body`.
pub(crate) fn begin_marker(name: &str, generator: &str, body: &str) -> String {
    format!(
        "{BEGIN}{name} generator={generator} content={} (generated; edit the policy, then run majordomus update) -->",
        &sha256_hex(body)[..16]
    )
}

/// The end marker of region `name`.
pub(crate) fn end_marker(name: &str) -> String {
    format!("{END}{name} -->")
}

/// The region whose begin marker this line is, when it is one.
fn begin_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(BEGIN)?;
    rest.ends_with(" -->").then_some(())?;
    rest.split(' ').next().filter(|n| !n.is_empty())
}

/// The region whose end marker this line is, when it is one.
fn end_name(line: &str) -> Option<&str> {
    line.strip_prefix(END)?
        .strip_suffix(" -->")
        .filter(|n| !n.is_empty() && !n.contains(' '))
}

/// For each line, whether it stands outside every fenced code block.
fn unfenced(lines: &[&str]) -> Vec<bool> {
    let mut fence: Option<&str> = None;
    lines
        .iter()
        .map(|l| {
            let t = l.trim_start();
            let opener = ["```", "~~~"].into_iter().find(|f| t.starts_with(f));
            match (fence, opener) {
                (None, Some(f)) => {
                    fence = Some(f);
                    false
                }
                (Some(open), Some(f)) if f == open => {
                    fence = None;
                    false
                }
                (Some(_), _) => false,
                (None, None) => true,
            }
        })
        .collect()
}

/// Where region `name` stands in `host`: the line of its begin marker and of its end marker,
/// `None` when it has neither, an error when its markers are not exactly one begin before
/// one end.
fn locate(host: &str, name: &str) -> std::result::Result<Option<(usize, usize)>, String> {
    let lines: Vec<&str> = host.lines().collect();
    let open = unfenced(&lines);
    let mut begins = Vec::new();
    let mut ends = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if !open[i] {
            continue;
        }
        if begin_name(line) == Some(name) {
            begins.push(i);
        }
        if end_name(line) == Some(name) {
            ends.push(i);
        }
    }
    match (begins.as_slice(), ends.as_slice()) {
        ([], []) => Ok(None),
        ([b], [e]) if b < e => Ok(Some((*b, *e))),
        _ => Err(format!(
            "the markers of region '{name}' are malformed: {} begin and {} end marker(s), and one begin must precede one end",
            begins.len(),
            ends.len()
        )),
    }
}

/// Every line of `host` between line `b` and line `e`, each with its newline.
fn between(host: &str, b: usize, e: usize) -> String {
    host.lines()
        .skip(b + 1)
        .take(e - b - 1)
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The text between the markers of region `name` in `host`, when it has one.
#[cfg(test)]
pub(crate) fn extract(host: &str, name: &str) -> std::result::Result<Option<String>, String> {
    Ok(locate(host, name)?.map(|(b, e)| between(host, b, e)))
}

/// Write region `name` into `host`: replaced where it stands, appended (after a blank line)
/// when the host has none. The body is framed by blank lines so that a table or a list
/// below the marker renders as Markdown.
pub(crate) fn splice(
    host: &str,
    name: &str,
    generator: &str,
    body: &str,
) -> std::result::Result<String, String> {
    let mut framed = String::from("\n");
    framed.push_str(body.trim_end_matches('\n'));
    framed.push_str("\n\n");
    let region = format!(
        "{}\n{framed}{}\n",
        begin_marker(name, generator, &framed),
        end_marker(name)
    );
    match locate(host, name)? {
        None => {
            let sep = match host {
                "" => "",
                h if h.ends_with("\n\n") => "",
                h if h.ends_with('\n') => "\n",
                _ => "\n\n",
            };
            Ok(format!("{host}{sep}{region}"))
        }
        Some((b, e)) => {
            let lines: Vec<&str> = host.lines().collect();
            let mut out = String::with_capacity(host.len() + region.len());
            for line in &lines[..b] {
                out.push_str(line);
                out.push('\n');
            }
            out.push_str(&region);
            for line in &lines[e + 1..] {
                out.push_str(line);
                out.push('\n');
            }
            if !host.ends_with('\n') && e + 1 < lines.len() {
                out.pop();
            }
            Ok(out)
        }
    }
}

/// Where one declared region stands in its document, judged from the document alone: the
/// one grammar of document regions, which `doctor`, `watch` and `update` ask through
/// `generate --check regions` rather than parse again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegionState {
    /// Its text matches the hash its begin marker carries, and what its generator writes now.
    Ok,
    /// Its text matches its hash, and its generator would write something else: the sources
    /// moved and nobody regenerated it.
    Stale,
    /// Its text differs from the hash its begin marker carries: edited by hand.
    Edited,
    /// Its markers are placed and nothing was generated yet: an all-zero hash over an empty
    /// body, as the documentation seeds one.
    Unwritten,
    /// The document has no markers for it.
    Missing,
    /// Its markers are not one begin before one end.
    Malformed,
    /// The document is not there.
    Absent,
}

impl RegionState {
    /// The word `generate --check regions` prints.
    pub(crate) fn word(self) -> &'static str {
        match self {
            RegionState::Ok => "ok",
            RegionState::Stale => "stale",
            RegionState::Edited => "edited",
            RegionState::Unwritten => "unwritten",
            RegionState::Missing => "missing",
            RegionState::Malformed => "malformed",
            RegionState::Absent => "absent",
        }
    }
}

/// The hash a begin marker carries: its `content=` word.
fn marker_hash(line: &str) -> Option<&str> {
    line.split(' ').find_map(|w| w.strip_prefix("content="))
}

/// Region `name` of `host` (`None`: no such document), against `rendered`, the document as
/// its generators would write it now, when that could be rendered.
pub(crate) fn state_of(host: Option<&str>, name: &str, rendered: Option<&str>) -> RegionState {
    let Some(host) = host else {
        return RegionState::Absent;
    };
    let (b, e) = match locate(host, name) {
        Err(_) => return RegionState::Malformed,
        Ok(None) => return RegionState::Missing,
        Ok(Some(at)) => at,
    };
    let body = between(host, b, e);
    let hash = host.lines().nth(b).and_then(marker_hash).unwrap_or("");
    if hash.chars().all(|c| c == '0') && body.trim().is_empty() {
        return RegionState::Unwritten;
    }
    if !hash.is_empty() && sha256_hex(&body).starts_with(hash) && hash.len() == 16 {
        let now = rendered.and_then(|r| {
            locate(r, name)
                .ok()
                .flatten()
                .map(|(b, e)| between(r, b, e))
        });
        return match now {
            Some(now) if now != body => RegionState::Stale,
            _ => RegionState::Ok,
        };
    }
    RegionState::Edited
}

/// Every region `regions` declares, judged under `root` against `rendered` (the planned
/// artifacts, when the plan could be made): `(target, region, state)` in declaration order.
pub(crate) fn states(
    root: &Path,
    regions: &[DocumentRegion],
    rendered: &[Artifact],
) -> Vec<(String, String, RegionState)> {
    regions
        .iter()
        .map(|r| {
            let host = std::fs::read_to_string(root.join(&r.target)).ok();
            let now = rendered
                .iter()
                .find(|a| a.path == r.target)
                .map(|a| a.content.as_str());
            (
                r.target.clone(),
                r.region.clone(),
                state_of(host.as_deref(), &r.region, now),
            )
        })
        .collect()
}

// ---------------------------------------------------------------- the projection

/// Every document the policy gives a region, with its regions written, and the glance
/// document when the site publishes badges. One artifact per target, whatever the number
/// of its regions.
pub(crate) fn artifacts(app: &App, policy: &LoadedPolicy, version: &str) -> Result<Vec<Artifact>> {
    let documents = &policy.policy.documents;
    if documents.regions.is_empty() && !documents.badges {
        return Ok(Vec::new());
    }
    let plan = Plan::build(&app.context.index);
    let builtin = app
        .context
        .registry
        .iter()
        .filter(|c| matches!(c.provenance, Provenance::Builtin { .. }))
        .count();
    check_routes(&documents.routes).map_err(|reason| Error::InvalidProjection {
        target: policy.path.clone(),
        reason,
    })?;
    // the tool's own site, from the distribution model it ships with
    let tool_site = crate::distribution::Model::locate(&app.share)
        .ok()
        .flatten()
        .map(|m| m.installer.base_url);
    let inputs = Inputs {
        index: &app.context.index,
        plan: &plan,
        builtin_capabilities: builtin,
        share: app.share.dir(),
        links: Links::new(
            documents.site_url.as_deref(),
            &documents.routes,
            tool_site.as_deref(),
        ),
        badges: documents
            .site_url
            .as_deref()
            .filter(|_| documents.badges)
            .map(|s| s.trim_end_matches('/')),
    };
    let projected: Vec<&str> = policy
        .policy
        .projections
        .iter()
        .map(|p| p.target.as_str())
        .collect();
    let mut out = render_all(
        app.repository.root(),
        &documents.regions,
        &projected,
        &inputs,
    )?;
    if inputs.badges.is_some() {
        out.extend(glance_document(&inputs).artifacts(version));
    }
    Ok(out)
}

/// The documents of `regions`, each read from `root` and written with every region it is
/// given, in declaration order.
pub(crate) fn render_all(
    root: &Path,
    regions: &[DocumentRegion],
    projected: &[&str],
    inputs: &Inputs,
) -> Result<Vec<Artifact>> {
    let invalid = |target: &str, reason: String| Error::InvalidProjection {
        target: target.to_string(),
        reason,
    };
    let mut by_target: BTreeMap<&str, Vec<&DocumentRegion>> = BTreeMap::new();
    let mut order: Vec<&str> = Vec::new();
    for r in regions {
        if !is_safe_relative(&r.target) {
            return Err(invalid(
                &r.target,
                "a document region's target must be a relative path inside the repository".into(),
            ));
        }
        if projected.contains(&r.target.as_str()) {
            return Err(invalid(
                &r.target,
                "the target is a provider projection already; one file has one generator of record"
                    .into(),
            ));
        }
        if r.region.is_empty() || r.region.contains(char::is_whitespace) {
            return Err(invalid(
                &r.target,
                format!("region name '{}' must be one word", r.region),
            ));
        }
        let entry = by_target.entry(&r.target).or_default();
        if entry.is_empty() {
            order.push(&r.target);
        }
        if entry.iter().any(|e| e.region == r.region) {
            return Err(invalid(
                &r.target,
                format!("region '{}' is declared twice", r.region),
            ));
        }
        entry.push(r);
    }
    let mut out = Vec::with_capacity(order.len());
    for target in order {
        let path = root.join(target);
        let mut content = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(Error::io(&path, e)),
        };
        for r in &by_target[target] {
            let g = generator(&r.generator).ok_or_else(|| {
                invalid(
                    target,
                    format!(
                        "region '{}' names generator '{}', and the generators are: {}",
                        r.region,
                        r.generator,
                        GENERATORS
                            .iter()
                            .map(|g| g.name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )
            })?;
            let body = (g.render)(inputs)
                .map_err(|e| invalid(target, format!("region '{}': {e}", r.region)))?;
            content = splice(&content, &r.region, g.name, &body).map_err(|e| invalid(target, e))?;
        }
        out.push(Artifact::verbatim(
            target.to_string(),
            format!("{DOCUMENT_PREFIX}{target}"),
            ArtifactFormat::of_path(target),
            None,
            format!(
                "the generated regions documents.regions[] of the policy declares for {target}; the rest of the file is its author's"
            ),
            content,
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------- the glance

/// One figure of the glance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fact {
    /// Stable id: the badge's file name.
    pub(crate) id: &'static str,
    /// What it counts.
    pub(crate) label: &'static str,
    /// The figure, as shown.
    pub(crate) value: String,
    /// The badge colour.
    pub(crate) color: &'static str,
    /// The page that has it, when there is one.
    pub(crate) href: Option<String>,
}

fn count_kind(index: &Index, kind: &str) -> usize {
    index.objects.iter().filter(|o| o.kind == kind).count()
}

/// The newest release record: the greatest `published_at`, then the greatest tag.
fn latest_release(index: &Index) -> Option<String> {
    index
        .objects
        .iter()
        .filter(|o| o.kind == "release-record")
        .map(|o| {
            let at = o
                .metadata
                .get("published_at")
                .and_then(Value::as_str)
                .unwrap_or("");
            (at.to_string(), o.identity.clone())
        })
        .max()
        .map(|(_, tag)| tag)
}

/// The directory the layer's test cases are read from: that of the first one indexed.
fn cases_dir(index: &Index) -> String {
    index
        .objects
        .iter()
        .find(|o| o.kind == "test")
        .and_then(|o| o.provenance.path.rsplit_once('/'))
        .map(|(dir, _)| format!("{dir}/"))
        .unwrap_or_else(|| "test/".into())
}

/// The figures of the glance, in the order they are shown. The tool's figure (its
/// capabilities) links to the tool's site; every other one is this repository's.
pub(crate) fn facts(inputs: &Inputs) -> Vec<Fact> {
    let (index, plan, links) = (inputs.index, inputs.plan, &inputs.links);
    let done = plan.issues.iter().filter(|i| i.status == "DONE").count();
    let open = plan
        .issues
        .iter()
        .filter(|i| i.status != "DONE" && i.status != "CANCELLED")
        .count();
    let repo = |kind: &str, source: String| Some(links.repo(kind, "", &source));
    let project = section(index, "project");
    let fact = |id, label, value: String, color, href| Fact {
        id,
        label,
        value,
        color,
        href,
    };
    vec![
        fact(
            "release",
            "release",
            latest_release(index).unwrap_or_else(|| "unreleased".into()),
            "blue",
            repo("release", section(index, "releases")),
        ),
        fact(
            "capabilities",
            "capabilities",
            inputs.builtin_capabilities.to_string(),
            "informational",
            links.tool(TOOL_REGISTRY, ""),
        ),
        fact(
            "rules",
            "rules",
            count_kind(index, "rule").to_string(),
            "informational",
            repo("rules", section(index, "rules")),
        ),
        fact(
            "adrs",
            "decisions",
            count_kind(index, "adr").to_string(),
            "informational",
            repo("adrs", section(index, "adrs")),
        ),
        fact(
            "skills",
            "skills",
            count_kind(index, "skill").to_string(),
            "informational",
            repo("skills", section(index, "skills")),
        ),
        fact(
            "issues-done",
            "issues done",
            done.to_string(),
            "brightgreen",
            repo("plan", project.clone()),
        ),
        fact(
            "issues-open",
            "issues open",
            open.to_string(),
            "orange",
            repo("plan", project),
        ),
        fact(
            "cases",
            "test cases",
            count_kind(index, "test").to_string(),
            "informational",
            repo("cases", cases_dir(index)),
        ),
    ]
}

/// `docs/generated/glance.{json,yaml}`: the figures, for the site to publish as badges.
pub(crate) fn glance_document(inputs: &Inputs) -> Document {
    let facts: Vec<Value> = facts(inputs)
        .iter()
        .map(|f| {
            json!({
                "id": f.id,
                "label": f.label,
                "value": f.value,
                "color": f.color,
                "href": f.href,
            })
        })
        .collect();
    Document::new(
        "glance",
        GLANCE_SCHEMA,
        "the layer's index, the derived plan and the capability registry, counted",
        json!({ "facts": facts }),
    )
}

/// Percent-encode the characters a URL inside a query value may not carry as they are.
fn encode(url: &str) -> String {
    url.chars()
        .map(|c| match c {
            ':' => "%3A".to_string(),
            '/' => "%2F".to_string(),
            '?' => "%3F".to_string(),
            '&' => "%26".to_string(),
            '=' => "%3D".to_string(),
            c => c.to_string(),
        })
        .collect()
}

fn render_glance(inputs: &Inputs) -> std::result::Result<String, String> {
    let facts = facts(inputs);
    if let Some(site) = inputs.badges {
        // the figures are the badges', fetched live from the site: the region itself carries
        // none, so it does not change when a figure does
        let badges: Vec<String> = facts
            .iter()
            .map(|f| {
                let img = format!(
                    "<img alt=\"{}, live\" src=\"{BADGE_ENDPOINT}{}\">",
                    f.label,
                    encode(&format!("{site}/badges/{}.json", f.id))
                );
                match &f.href {
                    Some(h) => format!("  <a href=\"{h}\">{img}</a>"),
                    None => format!("  {img}"),
                }
            })
            .collect();
        return Ok(format!(
            "<p align=\"center\">\n{}\n</p>\n",
            badges.join("\n")
        ));
    }
    let mut out = String::from("| what | now |\n|---|---|\n");
    for f in &facts {
        out.push_str(&format!(
            "| {} | {} |\n",
            f.label,
            linked(&f.value, f.href.as_deref())
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------- the plan's status

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn milestone_source(index: &Index, id: &str) -> String {
    index
        .objects
        .iter()
        .find(|o| o.kind == MILESTONE && o.identity == id)
        .map(|o| o.provenance.path.clone())
        .unwrap_or_else(|| ".ai/repo/project/milestones/".into())
}

fn render_plan_status(inputs: &Inputs) -> std::result::Result<String, String> {
    let plan = inputs.plan;
    if !plan.is_present() {
        return Ok("This repository declares no plan.\n".into());
    }
    let plan_link = inputs
        .links
        .repo("plan", "", &section(inputs.index, "project"));
    let mut out = String::new();
    match plan.milestone(&plan.project.active_milestone) {
        Some(m) => {
            let link = inputs.links.repo(
                "milestone",
                &m.id.to_lowercase(),
                &milestone_source(inputs.index, &m.id),
            );
            out.push_str(&format!(
                "**Active milestone:** [{}]({link}) (`{}`): {}\n\n",
                one_line(&m.title),
                m.id,
                one_line(&m.outcome)
            ));
        }
        None => out.push_str("No milestone is active.\n\n"),
    }
    out.push_str("| milestones | count |\n|---|---|\n");
    for status in MILESTONE_STATUSES {
        let n = plan
            .milestones
            .iter()
            .filter(|m| m.status == *status)
            .count();
        if n > 0 {
            out.push_str(&format!("| {status} | [{n}]({plan_link}) |\n"));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- the commands

#[derive(Debug, Deserialize)]
struct CommandRegistry {
    #[serde(default)]
    commands: Vec<CommandEntry>,
}

#[derive(Debug, Deserialize)]
struct CommandEntry {
    id: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    visibility: Option<String>,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    exit_codes: Vec<u32>,
}

/// The exit-code contract as the tool's own usage text states it: the `exit codes:` line of
/// `bin/majordomus` beside the data directory and the indented lines it wraps onto,
/// `0 ok · 2 usage · ...`, as `(code, meaning)`.
fn exit_contract(share: &Path) -> Vec<(String, String)> {
    let Some(bin) = share.parent().map(|p| p.join("bin/majordomus")) else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(bin) else {
        return Vec::new();
    };
    let mut lines = text.lines();
    let Some(first) = lines.find_map(|l| l.trim_start().strip_prefix("exit codes: ")) else {
        return Vec::new();
    };
    // the list wraps onto indented lines that start with a code
    let mut line = first.to_string();
    for more in lines.take_while(|l| {
        l.starts_with(' ') && l.trim_start().starts_with(|c: char| c.is_ascii_digit())
    }) {
        line.push_str(" · ");
        line.push_str(more.trim());
    }
    line.split(" · ")
        .filter_map(|part| {
            let (code, meaning) = part.trim().split_once(' ')?;
            code.chars()
                .all(|c| c.is_ascii_digit())
                .then(|| (code.to_string(), meaning.trim().to_string()))
        })
        .collect()
}

fn render_commands(inputs: &Inputs) -> std::result::Result<String, String> {
    let path = inputs.share.join("commands.yaml");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{} could not be read: {e}", path.display()))?;
    let registry: CommandRegistry = crate::metadata::yaml::parse_into(&text)
        .map_err(|e| format!("{} could not be parsed: {e}", path.display()))?;
    let mut out = String::from("| command | answers | class | exit |\n|---|---|---|---|\n");
    for c in registry
        .commands
        .iter()
        .filter(|c| c.visibility.as_deref() != Some("internal"))
    {
        let codes: Vec<String> = c.exit_codes.iter().map(u32::to_string).collect();
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            linked(
                &format!("`{}`", c.id),
                inputs.links.tool(TOOL_COMMAND, &c.id).as_deref()
            ),
            one_line(&c.summary).replace('|', "\\|"),
            c.class.as_deref().unwrap_or("-"),
            codes.join(" / ")
        ));
    }
    let contract = exit_contract(inputs.share);
    if !contract.is_empty() {
        let terms: Vec<String> = contract
            .iter()
            .map(|(code, meaning)| format!("`{code}` {meaning}"))
            .collect();
        out.push_str(&format!(
            "\nExit codes are a contract: {}. There is no \"warn and continue\".\n",
            terms.join(", ")
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------- the profiles

fn str_at<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("-")
}

/// The keys of a mapping whose value is `true`, words separated by spaces.
fn enabled(v: &Value, key: &str) -> String {
    let words: Vec<String> = v
        .get(key)
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter(|(_, v)| v.as_bool() == Some(true))
                .map(|(k, _)| k.replace('_', " "))
                .collect()
        })
        .unwrap_or_default();
    if words.is_empty() {
        "-".into()
    } else {
        words.join(", ")
    }
}

fn render_profiles(inputs: &Inputs) -> std::result::Result<String, String> {
    let mut out = String::from(
        "| profile | for | capability | effort | verbosity | context | verification | checkpoint |\n|---|---|---|---|---|---|---|---|\n",
    );
    for p in inputs.index.objects.iter().filter(|o| o.kind == "profile") {
        let m = &p.metadata;
        let effort = match m
            .get("effort_escalation")
            .and_then(|e| e.get("to"))
            .and_then(Value::as_str)
        {
            Some(to) => format!("{} → {to}", str_at(m, "effort")),
            None => str_at(m, "effort").to_string(),
        };
        out.push_str(&format!(
            "| [`{}`]({}) | {} | {} | {effort} | {} | {} | {} | {} |\n",
            p.identity,
            inputs
                .links
                .repo("profiles", &p.identity, &p.provenance.path),
            one_line(str_at(m, "description")),
            str_at(m, "capability"),
            str_at(m, "verbosity"),
            enabled(m, "context"),
            enabled(m, "verification"),
            str_at(m, "checkpoint_interval"),
        ));
    }
    Ok(out)
}

// ---------------------------------------------------------------- the generators themselves

fn render_generators(_: &Inputs) -> std::result::Result<String, String> {
    let mut out = String::from("| generator | writes |\n|---|---|\n");
    for g in GENERATORS {
        out.push_str(&format!("| `{}` | {} |\n", g.name, g.summary));
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
