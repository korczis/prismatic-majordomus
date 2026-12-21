//! The compatibility engine: how much the public contract moved, and therefore what the
//! smallest honest version is.
//!
//! # The authority this takes away
//!
//! Before this module there were two answers to one question. `scripts/ci/version-matches-surface`
//! compared the registry of two refs and said what the *surface* required; [`super::version`]
//! counted `feat:` and `fix:` in the commit subjects and said what the *commits* implied, and
//! that second answer was the one `release bump` actually wrote. So a capability deleted
//! under a `refactor:` heading was a patch to the writer and a breaking change to the gate,
//! and the tree could carry an under-versioned public contract until CI happened to look.
//!
//! There is one authority here now, and it is the contract:
//!
//! ```text
//!   surface(base) ─┐
//!                  ├─ diff ─ implied impact ─ policy ─ required impact ─ required version
//!   surface(head) ─┘                                          │
//!                                                             ▼
//!                                              one writer, which may not go under it
//! ```
//!
//! Conventional commits did not go away and are not worthless — they are how a change
//! explains itself, and they are the whole of the changelog's prose. They are carried here
//! as [`CommitEvidence`], beside the verdict rather than deciding it, and when they
//! *understate* what the contract did the plan says so explicitly. That line is the point of
//! the subsystem: a human label and a measured fact, disagreeing, in the open.
//!
//! # Why unknown means major
//!
//! `compare_schema` models the schema mutations it can name and refuses to guess at the
//! rest: a key it does not understand, changed, is [`Impact::Major`] with a diagnostic
//! saying which pointer and that it is unmodelled. A false major is an argument; a false
//! patch is a broken caller who finds out by breaking. Prose keys are normalised away first
//! (see [`super::surface::normalise`]) precisely so that this conservatism costs nothing on
//! the changes that are not contract changes at all.
//!
//! ```
//! use majordomus_cli::release::compat::{Impact, Mode, Policy};
//! use majordomus_cli::release::version::Version;
//!
//! // Below 1.0.0 a removal costs a minor rather than 1.0.0 — and is still named breaking.
//! let policy = Policy::for_version(Version::parse("0.5.0").unwrap());
//! assert_eq!(policy.mode, Mode::Pre1_0Strict);
//! assert_eq!(policy.required_of(Impact::Major), Impact::Minor);
//!
//! // At 1.0.0 the shift ends and the implied impact is the requirement.
//! let policy = Policy::for_version(Version::parse("1.2.0").unwrap());
//! assert_eq!(policy.required_of(Impact::Major), Impact::Major);
//! assert_eq!(policy.required_of(Impact::None), Impact::None, "an unchanged surface owes nothing");
//! ```

use std::collections::BTreeSet;
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::surface::{PublicCapability, Surface, SurfaceError};
use super::version::{Bump, Version};
use crate::model::Object;

/// The policy these verdicts were reached under, carried into every plan so that a decision
/// recorded today can still be explained when the rules below change.
pub const POLICY_SCHEMA: &str = "majordomus/version-policy/v1";

/// How much a change moves the contract.
///
/// Ordered, so that "the declared bump covers what is required" is a comparison rather than
/// a table:
///
/// ```
/// use majordomus_cli::release::compat::Impact;
/// assert!(Impact::Major > Impact::Minor);
/// assert!(Impact::Minor > Impact::Patch);
/// assert!(Impact::Patch > Impact::None);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseImpact")]
pub enum Impact {
    /// The contract did not move.
    None,
    /// It moved behind the boundary: a caller cannot tell.
    Patch,
    /// Something arrived; every existing caller still works.
    Minor,
    /// Something a caller could hold is gone or changed under it.
    Major,
}

impl Impact {
    /// The word every surface renders: the command line's report, the JSON every machine
    /// surface answers with, the Cockpit's badge and the gate's refusal all print this and
    /// never a wording of their own.
    ///
    /// ```
    /// use majordomus_cli::release::compat::Impact;
    /// assert_eq!(Impact::Major.as_str(), "major");
    /// assert_eq!(Impact::None.as_str(), "none");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            Impact::None => "none",
            Impact::Patch => "patch",
            Impact::Minor => "minor",
            Impact::Major => "major",
        }
    }

    /// The impact a word names.
    ///
    /// Every impact round-trips through its word, and nothing else is one:
    ///
    /// ```
    /// use majordomus_cli::release::compat::Impact;
    /// assert_eq!(Impact::parse("minor"), Some(Impact::Minor));
    /// assert_eq!(Impact::parse("enormous"), None);
    /// ```
    pub fn parse(word: &str) -> Option<Impact> {
        match word {
            "none" => Some(Impact::None),
            "patch" => Some(Impact::Patch),
            "minor" => Some(Impact::Minor),
            "major" => Some(Impact::Major),
            _ => None,
        }
    }
}

/// Whether a change added, removed or altered part of the contract.
///
/// ```
/// use majordomus_cli::release::compat::Direction;
/// assert_eq!(Direction::Removed.sign(), '-');
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseChangeDirection")]
pub enum Direction {
    /// It was not there before.
    Added,
    /// It was there before and is not now.
    Removed,
    /// It is there in both, and differs.
    Changed,
}

impl Direction {
    /// The sign the reports print beside a movement, so that a list of changes reads as a
    /// diff does: what arrived, what left, and what stayed and differs.
    ///
    /// ```
    /// use majordomus_cli::release::compat::Direction;
    /// assert_eq!(Direction::Added.sign(), '+');
    /// assert_eq!(Direction::Changed.sign(), '~');
    /// ```
    pub fn sign(self) -> char {
        match self {
            Direction::Added => '+',
            Direction::Removed => '-',
            Direction::Changed => '~',
        }
    }
}

/// Which projection of the contract a change is in.
///
/// Not where it was *found* — everything here is found in the registry — but which promise
/// it is, so that a reader sees "a route is gone" rather than a JSON pointer.
///
/// ```
/// use majordomus_cli::release::compat::SurfaceKind;
/// assert_eq!(SurfaceKind::Http.as_str(), "route");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseSurfaceKind")]
pub enum SurfaceKind {
    /// The capability itself.
    Capability,
    /// Whether calling it changes anything.
    Kind,
    /// An MCP tool name.
    McpTool,
    /// An MCP resource URI.
    McpResource,
    /// An HTTP method and path.
    Http,
    /// A command-line path.
    Cli,
    /// What a caller may send.
    Input,
    /// What a caller is promised back.
    Output,
}

impl SurfaceKind {
    /// The word the reports print.
    ///
    /// The word names the promise a reader recognises, not the field it came from:
    ///
    /// ```
    /// use majordomus_cli::release::compat::SurfaceKind;
    /// assert_eq!(SurfaceKind::Http.as_str(), "route");
    /// assert_eq!(SurfaceKind::Cli.as_str(), "command");
    /// assert_eq!(SurfaceKind::McpTool.as_str(), "mcp tool");
    /// ```
    pub fn as_str(self) -> &'static str {
        match self {
            SurfaceKind::Capability => "capability",
            SurfaceKind::Kind => "kind",
            SurfaceKind::McpTool => "mcp tool",
            SurfaceKind::McpResource => "mcp resource",
            SurfaceKind::Http => "route",
            SurfaceKind::Cli => "command",
            SurfaceKind::Input => "input",
            SurfaceKind::Output => "output",
        }
    }
}

/// One movement of the public contract, with the reason it counts for what it does.
///
/// ```
/// use majordomus_cli::release::compat::{Direction, Impact, SurfaceChange, SurfaceKind};
/// let change = SurfaceChange {
///     impact: Impact::Major,
///     direction: Direction::Removed,
///     surface: SurfaceKind::Http,
///     capability: "alpha.list".into(),
///     id: "GET /api/v1/alpha".into(),
///     detail: "the capability survives; this way of reaching it does not".into(),
/// };
/// assert_eq!(change.to_string(), "- route GET /api/v1/alpha");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseSurfaceChange")]
pub struct SurfaceChange {
    /// How much it moves the contract on its own.
    pub impact: Impact,
    /// Added, removed, or altered.
    pub direction: Direction,
    /// Which promise it is.
    pub surface: SurfaceKind,
    /// The capability it belongs to.
    pub capability: String,
    /// The thing itself: `GET /api/v1/foo`, `majordomus_release_analysis`, `release.analysis`.
    pub id: String,
    /// Why this impact and not a smaller one, in one clause.
    pub detail: String,
}

impl std::fmt::Display for SurfaceChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} {}",
            self.direction.sign(),
            self.surface.as_str(),
            self.id
        )
    }
}

// ---------------------------------------------------------------------------- the diff

/// Every way the contract moved between two surfaces.
///
/// A capability that was renamed appears as a removal and an addition, and deliberately so:
/// that *is* what happened to a caller holding the old name, and collapsing the two into one
/// "rename" would lose the breaking half while looking tidier.
///
/// ```
/// use majordomus_cli::release::compat::{diff, Impact};
/// use majordomus_cli::release::surface::{public_capabilities, Origin, Surface, SURFACE_SCHEMA};
/// use serde_json::json;
///
/// let surface = |caps| Surface {
///     schema: SURFACE_SCHEMA.to_string(),
///     origin: Origin::WorkingTree,
///     capabilities: public_capabilities(&json!({"capabilities": caps})),
/// };
/// let before = surface(json!([{"id": "a.one", "kind": "query", "visibility": "public"}]));
/// let after = surface(json!([
///     {"id": "a.one", "kind": "query", "visibility": "public"},
///     {"id": "a.two", "kind": "query", "visibility": "public"},
/// ]));
///
/// assert!(diff(&before, &before).is_empty(), "a surface diffed with itself is empty");
/// let found = diff(&before, &after);
/// assert_eq!(found.len(), 1);
/// assert_eq!(found[0].impact, Impact::Minor, "an addition breaks nobody");
/// // and the other way round, the same movement is breaking
/// assert_eq!(diff(&after, &before)[0].impact, Impact::Major);
/// ```
pub fn diff(base: &Surface, head: &Surface) -> Vec<SurfaceChange> {
    let mut changes = Vec::new();
    let ids: BTreeSet<&String> = base
        .capabilities
        .keys()
        .chain(head.capabilities.keys())
        .collect();

    for id in ids {
        match (base.capabilities.get(id), head.capabilities.get(id)) {
            (None, Some(_)) => changes.push(SurfaceChange {
                impact: Impact::Minor,
                direction: Direction::Added,
                surface: SurfaceKind::Capability,
                capability: id.clone(),
                id: id.clone(),
                detail: "a capability nothing could call before".into(),
                // Its bindings are not listed separately: they arrived with it, and a
                // reader counting "one new capability" should not also count three atoms.
            }),
            (Some(_), None) => changes.push(SurfaceChange {
                impact: Impact::Major,
                direction: Direction::Removed,
                surface: SurfaceKind::Capability,
                capability: id.clone(),
                id: id.clone(),
                detail: "a caller that held it has nothing to call".into(),
            }),
            (Some(b), Some(h)) => compare_capability(b, h, &mut changes),
            (None, None) => unreachable!("the id came from one of the two maps"),
        }
    }
    changes.sort_by(|a, b| {
        // Worst first, then stable by what it is, so two runs print the same report.
        b.impact
            .cmp(&a.impact)
            .then_with(|| a.capability.cmp(&b.capability))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.detail.cmp(&b.detail))
    });
    changes
}

/// One capability present in both: every binding, then both schemas.
fn compare_capability(
    base: &PublicCapability,
    head: &PublicCapability,
    out: &mut Vec<SurfaceChange>,
) {
    let id = &base.id;

    if base.kind != head.kind {
        out.push(SurfaceChange {
            impact: Impact::Major,
            direction: Direction::Changed,
            surface: SurfaceKind::Kind,
            capability: id.clone(),
            id: format!("{} -> {}", base.kind, head.kind),
            detail: "whether calling it changes anything is part of the contract".into(),
        });
    }

    binding(
        out,
        id,
        SurfaceKind::McpTool,
        base.mcp_tool.as_deref(),
        head.mcp_tool.as_deref(),
    );
    binding(
        out,
        id,
        SurfaceKind::McpResource,
        base.mcp_resource.as_deref(),
        head.mcp_resource.as_deref(),
    );
    binding(
        out,
        id,
        SurfaceKind::Cli,
        base.cli.as_deref(),
        head.cli.as_deref(),
    );
    let b_http = base.http.as_ref().map(ToString::to_string);
    let h_http = head.http.as_ref().map(ToString::to_string);
    binding(
        out,
        id,
        SurfaceKind::Http,
        b_http.as_deref(),
        h_http.as_deref(),
    );

    schema(
        out,
        id,
        SurfaceKind::Input,
        base.input.as_ref(),
        head.input.as_ref(),
    );
    schema(
        out,
        id,
        SurfaceKind::Output,
        base.output.as_ref(),
        head.output.as_ref(),
    );
}

/// One optional name a caller can hold: gone is major, arrived is minor, moved is both.
fn binding(
    out: &mut Vec<SurfaceChange>,
    capability: &str,
    kind: SurfaceKind,
    base: Option<&str>,
    head: Option<&str>,
) {
    match (base, head) {
        (Some(b), Some(h)) if b != h => {
            // Two entries, not one "changed": a caller holding `b` is broken, and `h` is a
            // thing that did not exist. Reporting a single move would understate the first.
            out.push(SurfaceChange {
                impact: Impact::Major,
                direction: Direction::Removed,
                surface: kind,
                capability: capability.to_string(),
                id: b.to_string(),
                detail: format!("moved to `{h}`; a caller holding this one breaks"),
            });
            out.push(SurfaceChange {
                impact: Impact::Minor,
                direction: Direction::Added,
                surface: kind,
                capability: capability.to_string(),
                id: h.to_string(),
                detail: format!("where `{b}` used to answer"),
            });
        }
        (Some(b), None) => out.push(SurfaceChange {
            impact: Impact::Major,
            direction: Direction::Removed,
            surface: kind,
            capability: capability.to_string(),
            id: b.to_string(),
            detail: "the capability survives; this way of reaching it does not".into(),
        }),
        (None, Some(h)) => out.push(SurfaceChange {
            impact: Impact::Minor,
            direction: Direction::Added,
            surface: kind,
            capability: capability.to_string(),
            id: h.to_string(),
            detail: "a new way to reach a capability that already existed".into(),
        }),
        _ => {}
    }
}

/// One of the two contracts, compared structurally.
fn schema(
    out: &mut Vec<SurfaceChange>,
    capability: &str,
    role: SurfaceKind,
    base: Option<&Value>,
    head: Option<&Value>,
) {
    match (base, head) {
        (Some(b), Some(h)) => {
            let mut found = Vec::new();
            compare_schema(role, b, h, "", &mut found);
            for (impact, pointer, detail) in found {
                out.push(SurfaceChange {
                    impact,
                    direction: Direction::Changed,
                    surface: role,
                    capability: capability.to_string(),
                    id: if pointer.is_empty() {
                        "the schema".to_string()
                    } else {
                        pointer
                    },
                    detail,
                });
            }
        }
        // A contract that appears constrains a caller that had none; one that disappears
        // stops promising. Neither is a shape this repository produces — every capability
        // declares both — so both are reported rather than ignored.
        (None, Some(_)) => out.push(SurfaceChange {
            impact: if role == SurfaceKind::Input {
                Impact::Major
            } else {
                Impact::Minor
            },
            direction: Direction::Added,
            surface: role,
            capability: capability.to_string(),
            id: "the schema".into(),
            detail: "a contract where there was none".into(),
        }),
        (Some(_), None) => out.push(SurfaceChange {
            impact: Impact::Major,
            direction: Direction::Removed,
            surface: role,
            capability: capability.to_string(),
            id: "the schema".into(),
            detail: "the contract it stated is gone".into(),
        }),
        (None, None) => {}
    }
}

/// The schema comparison, by JSON pointer.
///
/// `role` decides the direction compatibility runs in, and it is the whole reason the two
/// are not one function: an input is what a caller *sends*, so accepting more is compatible
/// and demanding more is breaking; an output is what a caller *receives*, so promising more
/// is compatible and promising less is breaking. The same edit is minor in one and major in
/// the other, which is exactly the mistake a textual diff of two schemas makes.
fn compare_schema(
    role: SurfaceKind,
    base: &Value,
    head: &Value,
    at: &str,
    out: &mut Vec<(Impact, String, String)>,
) {
    if base == head {
        return;
    }
    let input = role == SurfaceKind::Input;
    let here = |suffix: &str| {
        if suffix.is_empty() {
            at.to_string()
        } else if at.is_empty() {
            suffix.to_string()
        } else {
            format!("{at}.{suffix}")
        }
    };

    let (Some(b), Some(h)) = (base.as_object(), head.as_object()) else {
        // `true` / `false` schemas, or one side replaced wholesale.
        out.push((
            Impact::Major,
            here(""),
            "the schema was replaced by one of a different shape".into(),
        ));
        return;
    };

    // ------------------------------------------------------------------------ type
    if b.get("type") != h.get("type") {
        out.push((
            Impact::Major,
            here("type"),
            format!(
                "the type changed from {} to {}",
                render(b.get("type")),
                render(h.get("type"))
            ),
        ));
    }

    // ------------------------------------------------------------------------ enum
    // A value that was accepted and is not any more breaks the caller that sends it; one
    // that is accepted now and was not breaks nobody. The same holds for an output read by
    // a caller that only knows the old values, which is why widening is minor and not none.
    values(b.get("enum"), h.get("enum"), &mut |gone, new| {
        for v in gone {
            out.push((
                Impact::Major,
                here("enum"),
                format!("the value {v} is no longer accepted"),
            ));
        }
        for v in new {
            out.push((
                Impact::Minor,
                here("enum"),
                format!("the value {v} is accepted as well"),
            ));
        }
    });

    // --------------------------------------------------------- oneOf / anyOf / allOf
    for key in ["oneOf", "anyOf"] {
        values(b.get(key), h.get(key), &mut |gone, new| {
            for v in gone {
                out.push((Impact::Major, here(key), format!("the variant {v} is gone")));
            }
            for v in new {
                out.push((Impact::Minor, here(key), format!("the variant {v} is new")));
            }
        });
    }
    if b.get("allOf") != h.get("allOf") {
        // Every branch of an allOf must hold at once, so adding one narrows and removing
        // one widens; rather than model that, it is named and called breaking.
        out.push((
            Impact::Major,
            here("allOf"),
            "the conjunction of constraints changed".into(),
        ));
    }

    // -------------------------------------------------------------------- required
    let b_req = string_set(b.get("required"));
    let h_req = string_set(h.get("required"));
    for name in h_req.difference(&b_req) {
        out.push(if input {
            (
                Impact::Major,
                here(&format!("required.{name}")),
                format!("`{name}` is now required; a caller that did not send it is refused"),
            )
        } else {
            (
                Impact::Minor,
                here(&format!("required.{name}")),
                format!("`{name}` is now always present; a stronger promise than before"),
            )
        });
    }
    for name in b_req.difference(&h_req) {
        out.push(if input {
            (
                Impact::Minor,
                here(&format!("required.{name}")),
                format!("`{name}` is no longer required; every existing caller still works"),
            )
        } else {
            (
                Impact::Major,
                here(&format!("required.{name}")),
                format!("`{name}` is no longer promised; a caller that reads it may find nothing"),
            )
        });
    }

    // ------------------------------------------------------------------ properties
    let empty = serde_json::Map::new();
    let b_props = b
        .get("properties")
        .and_then(|p| p.as_object())
        .unwrap_or(&empty);
    let h_props = h
        .get("properties")
        .and_then(|p| p.as_object())
        .unwrap_or(&empty);
    let names: BTreeSet<&String> = b_props.keys().chain(h_props.keys()).collect();
    for name in names {
        match (b_props.get(name), h_props.get(name)) {
            (None, Some(_)) => out.push((
                Impact::Minor,
                here(&format!("properties.{name}")),
                if input {
                    format!("`{name}` may now be sent; nothing that worked stopped working")
                } else {
                    format!("`{name}` is returned as well; a caller ignoring it is unaffected")
                },
            )),
            (Some(_), None) => out.push((
                Impact::Major,
                here(&format!("properties.{name}")),
                if input {
                    // Every input schema in this repository derives `deny_unknown_fields`,
                    // so a property that is gone is not ignored — it is rejected.
                    format!("`{name}` is refused now; a caller still sending it gets an error")
                } else {
                    format!("`{name}` is gone; a caller reading it finds nothing")
                },
            )),
            (Some(bp), Some(hp)) => {
                compare_schema(role, bp, hp, &here(&format!("properties.{name}")), out)
            }
            (None, None) => unreachable!("the name came from one of the two maps"),
        }
    }

    // ----------------------------------------------------------------------- $defs
    for key in ["$defs", "definitions"] {
        let b_defs = b.get(key).and_then(|d| d.as_object()).unwrap_or(&empty);
        let h_defs = h.get(key).and_then(|d| d.as_object()).unwrap_or(&empty);
        let names: BTreeSet<&String> = b_defs.keys().chain(h_defs.keys()).collect();
        for name in names {
            match (b_defs.get(name), h_defs.get(name)) {
                (Some(bd), Some(hd)) => {
                    compare_schema(role, bd, hd, &here(&format!("{key}.{name}")), out)
                }
                // A definition is only emitted when something refers to it, so one arriving
                // or leaving is a referenced shape arriving or leaving.
                (None, Some(_)) => out.push((
                    Impact::Minor,
                    here(&format!("{key}.{name}")),
                    format!("the shape `{name}` is part of the contract now"),
                )),
                (Some(_), None) => out.push((
                    Impact::Major,
                    here(&format!("{key}.{name}")),
                    format!("the shape `{name}` is gone"),
                )),
                (None, None) => unreachable!("the name came from one of the two maps"),
            }
        }
    }

    // ----------------------------------------------------------------------- items
    for key in ["items", "additionalItems", "contains"] {
        match (b.get(key), h.get(key)) {
            (Some(bi), Some(hi)) => compare_schema(role, bi, hi, &here(key), out),
            (None, None) => {}
            _ => out.push((
                Impact::Major,
                here(key),
                format!("`{key}` is stated on one side only"),
            )),
        }
    }
    if let (Some(Value::Array(ba)), Some(Value::Array(ha))) =
        (b.get("prefixItems"), h.get("prefixItems"))
    {
        // Positional: index i of one is index i of the other, and a length change is a
        // change to what a caller must supply or may read.
        if ba.len() != ha.len() {
            out.push((
                Impact::Major,
                here("prefixItems"),
                format!("the tuple went from {} to {} positions", ba.len(), ha.len()),
            ));
        }
        for (i, (bi, hi)) in ba.iter().zip(ha).enumerate() {
            compare_schema(role, bi, hi, &here(&format!("prefixItems.{i}")), out);
        }
    }

    // ------------------------------------------------------ additionalProperties, $ref
    if b.get("additionalProperties") != h.get("additionalProperties") {
        match (b.get("additionalProperties"), h.get("additionalProperties")) {
            // Closing an open object refuses input that used to be accepted; opening a
            // closed one accepts more. For an output the reasoning runs the other way, and
            // neither direction is common enough here to be worth more than naming it.
            (Some(Value::Bool(true)) | None, Some(Value::Bool(false))) => out.push((
                Impact::Major,
                here("additionalProperties"),
                "unknown properties are refused now".into(),
            )),
            (Some(Value::Bool(false)), Some(Value::Bool(true)) | None) => out.push((
                if input { Impact::Minor } else { Impact::Major },
                here("additionalProperties"),
                if input {
                    "unknown properties are accepted now".into()
                } else {
                    "the shape of what is returned is no longer closed".to_string()
                },
            )),
            _ => out.push((
                Impact::Major,
                here("additionalProperties"),
                "what may appear beyond the declared properties changed".into(),
            )),
        }
    }
    if b.get("$ref") != h.get("$ref") {
        out.push((
            Impact::Major,
            here("$ref"),
            format!(
                "it points at {} instead of {}",
                render(h.get("$ref")),
                render(b.get("$ref"))
            ),
        ));
    }

    // ------------------------------------------------------- everything not modelled
    //
    // A constraint this comparator has no rule for, that differs, is breaking — because the
    // alternative is to call an unknown contract change a patch, and a caller finds that out
    // by breaking. The pointer and the key are named so the answer is arguable rather than
    // mysterious, and every key above is excluded because it already has a rule.
    const MODELLED: &[&str] = &[
        "type",
        "enum",
        "oneOf",
        "anyOf",
        "allOf",
        "required",
        "properties",
        "$defs",
        "definitions",
        "items",
        "additionalItems",
        "contains",
        "prefixItems",
        "additionalProperties",
        "$ref",
    ];
    let keys: BTreeSet<&String> = b.keys().chain(h.keys()).collect();
    for key in keys {
        if MODELLED.contains(&key.as_str()) {
            continue;
        }
        if b.get(key) != h.get(key) {
            out.push((
                Impact::Major,
                here(key),
                format!(
                    "`{key}` changed from {} to {}, and this comparator does not model what \
                     that does to a caller; it is counted as breaking rather than guessed at",
                    render(b.get(key)),
                    render(h.get(key))
                ),
            ));
        }
    }
}

/// Compare two arrays as sets of values, calling back with what went and what arrived.
fn values(
    base: Option<&Value>,
    head: Option<&Value>,
    f: &mut impl FnMut(Vec<String>, Vec<String>),
) {
    let set = |v: Option<&Value>| -> BTreeSet<String> {
        v.and_then(|v| v.as_array())
            .map(|a| a.iter().map(compact).collect())
            .unwrap_or_default()
    };
    let (b, h) = (set(base), set(head));
    if b == h {
        return;
    }
    f(
        b.difference(&h).cloned().collect(),
        h.difference(&b).cloned().collect(),
    )
}

/// The `required` list as a set.
fn string_set(v: Option<&Value>) -> BTreeSet<String> {
    v.and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// One value, compactly, for a message a person reads.
fn compact(v: &Value) -> String {
    match v {
        Value::String(s) => format!("`{s}`"),
        other => serde_json::to_string(other).unwrap_or_else(|_| "?".into()),
    }
}

/// A value that may be absent, for a message a person reads.
fn render(v: Option<&Value>) -> String {
    v.map_or_else(|| "absent".to_string(), compact)
}

// -------------------------------------------------------------------------- the policy

/// How this project turns a measured impact into the version it owes.
///
/// Semantic versioning hands `0.y.z` a blanket exemption — "anything MAY change at any
/// time" — and Elm refuses the exemption by starting every package at `1.0.0`, because a
/// rule with an escape hatch is a rule about when to use the hatch. This repository is `0.x`
/// and has not earned `1.0.0`, so neither answer is available: demanding `major` would
/// demand `1.0.0` for a single removal, and granting the exemption would let a breaking
/// change ship as a patch.
///
/// So below `1.0.0` the floor is a minor. Any movement of the surface, gone or new, is at
/// least a minor release; only an unchanged surface owes nothing. That is the strongest
/// signal `0.x` has, and a removal is still *named* as breaking whatever the verdict, so the
/// evidence does not quietly become a minor along with the number.
///
/// At `1.0.0` the shift ends: [`Mode::Semver`] is the ordinary rule, and the transition is
/// one line of [`Policy::required_of`].
///
/// ```
/// use majordomus_cli::release::compat::{Mode, Policy};
/// use majordomus_cli::release::version::Version;
/// assert_eq!(Policy::for_version(Version::parse("0.9.0").unwrap()).mode, Mode::Pre1_0Strict);
/// assert_eq!(Policy::for_version(Version::parse("1.0.0").unwrap()).mode, Mode::Semver);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "ReleasePolicyMode")]
pub enum Mode {
    /// Below `1.0.0`: breaking changes are allowed, and cost a minor rather than nothing.
    Pre1_0Strict,
    /// At or above `1.0.0`: the impact is the requirement.
    Semver,
}

/// The compatibility policy, named and versioned.
///
/// ```
/// use majordomus_cli::release::compat::{Impact, Policy, POLICY_SCHEMA};
/// use majordomus_cli::release::version::Version;
/// let policy = Policy::for_version(Version::parse("0.5.0").unwrap());
/// assert_eq!(policy.schema, POLICY_SCHEMA, "a verdict carries the rules it was reached under");
/// assert_eq!(policy.required_of(Impact::Major), Impact::Minor);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleasePolicy")]
pub struct Policy {
    /// `majordomus/version-policy/v1`.
    pub schema: String,
    /// Which rule is in force, decided by the baseline version alone.
    pub mode: Mode,
}

impl Policy {
    /// The policy that governs a project at this version.
    ///
    /// ```
    /// use majordomus_cli::release::compat::{Mode, Policy};
    /// use majordomus_cli::release::version::Version;
    /// // the baseline decides the mode, not the version being written
    /// assert_eq!(Policy::for_version(Version::parse("0.1.0").unwrap()).mode, Mode::Pre1_0Strict);
    /// assert_eq!(Policy::for_version(Version::parse("2.3.4").unwrap()).mode, Mode::Semver);
    /// ```
    pub fn for_version(base: Version) -> Policy {
        Policy {
            schema: POLICY_SCHEMA.to_string(),
            mode: if base.major == 0 {
                Mode::Pre1_0Strict
            } else {
                Mode::Semver
            },
        }
    }

    /// The smallest release this impact is allowed to ship as.
    ///
    /// An unchanged surface owes nothing under either mode. This runs over every tree, not
    /// only over a release, and most commits are behind the boundary: demanding a bump for
    /// each of them would make the gate a thing to be worked around within a day.
    ///
    /// ```
    /// use majordomus_cli::release::compat::{Impact, Policy};
    /// use majordomus_cli::release::version::Version;
    ///
    /// let pre = Policy::for_version(Version::parse("0.5.0").unwrap());
    /// assert_eq!(pre.required_of(Impact::None), Impact::None);
    /// assert_eq!(pre.required_of(Impact::Minor), Impact::Minor);
    /// assert_eq!(pre.required_of(Impact::Major), Impact::Minor, "0.x floors a removal at a minor");
    ///
    /// let one = Policy::for_version(Version::parse("1.0.0").unwrap());
    /// assert_eq!(one.required_of(Impact::Major), Impact::Major);
    /// ```
    pub fn required_of(&self, implied: Impact) -> Impact {
        match implied {
            Impact::None | Impact::Patch => Impact::None,
            Impact::Minor => Impact::Minor,
            Impact::Major => match self.mode {
                Mode::Pre1_0Strict => Impact::Minor,
                Mode::Semver => Impact::Major,
            },
        }
    }

    /// How this policy explains itself, in the plan and in `--explain`.
    ///
    /// ```
    /// use majordomus_cli::release::compat::Policy;
    /// use majordomus_cli::release::version::Version;
    /// let policy = Policy::for_version(Version::parse("0.5.0").unwrap());
    /// assert!(policy.statement().contains("below 1.0.0"));
    /// ```
    pub fn statement(&self) -> &'static str {
        match self.mode {
            Mode::Pre1_0Strict => {
                "below 1.0.0: an unchanged surface owes nothing, and any movement of it — \
                 arrived or gone — is at least a minor; a removal is named as breaking but \
                 does not demand 1.0.0"
            }
            Mode::Semver => {
                "at or above 1.0.0: an unchanged surface owes nothing, an addition is a \
                 minor, and anything a caller could hold that is gone or changed under it \
                 is a major"
            }
        }
    }
}

// ------------------------------------------------------------------------- the baseline

/// The release this tree is measured against, and how it was found.
///
/// ```
/// use majordomus_cli::release::compat::Baseline;
/// let baseline = Baseline {
///     version: "0.5.0".into(),
///     reference: "v0.5.0".into(),
///     read_at: "3a032c1e033b".into(),
///     commit: "3a032c1e033b".into(),
///     recorded: true,
///     atoms: 300,
///     fingerprint: "sha256:…".into(),
/// };
/// // `recorded` is the half that matters: a baseline taken from a tag alone is reported.
/// assert!(baseline.recorded);
/// assert_eq!(baseline.reference, "v0.5.0");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseBaseline")]
pub struct Baseline {
    /// `0.5.0`.
    pub version: String,
    /// `v0.5.0`: the release, as a reader recognises it.
    pub reference: String,
    /// The ref the surface was actually read from — the commit the release record names,
    /// which a clone always has, rather than a tag it may not.
    pub read_at: String,
    /// The commit that ref resolved to.
    pub commit: String,
    /// Whether the layer holds a release record for it, which is what makes it canonical
    /// rather than the newest thing that looked like a tag.
    pub recorded: bool,
    /// How many public atoms it published.
    pub atoms: usize,
    /// The fingerprint of the surface it published.
    pub fingerprint: String,
}

/// Something about the release state that a person should be told, whatever the verdict.
///
/// ```
/// use majordomus_cli::release::compat::{Diagnostic, Severity};
/// let d = Diagnostic {
///     id: "tag-without-record".into(),
///     severity: Severity::Warning,
///     message: "v0.1.0 is tagged and the layer holds no release record for it".into(),
/// };
/// assert_eq!(d.severity, Severity::Warning, "a warning states the plan still stands");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseDiagnostic")]
pub struct Diagnostic {
    /// `tag-without-record`, `tag-predates-records`, `record-without-tag`,
    /// `tag-commit-mismatch`.
    pub id: String,
    /// Whether it stops a release, only warns, or only informs.
    pub severity: Severity,
    /// What is wrong, in one sentence.
    pub message: String,
}

/// How much a diagnostic matters.
///
/// An error says the plan itself cannot be trusted and blocks the verdict; a warning says
/// something about the release state is wrong and the verdict stands anyway; a note says
/// something true and not wrong, so that the warnings keep meaning what they say.
///
/// ```
/// use majordomus_cli::release::compat::Severity;
/// assert_ne!(Severity::Error, Severity::Warning);
/// assert_ne!(Severity::Warning, Severity::Note);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseSeverity")]
pub enum Severity {
    /// The plan cannot be trusted; the verdict is blocked.
    Error,
    /// The plan stands, and something is still wrong.
    Warning,
    /// Nothing is wrong; the reader is told something about the release state anyway.
    Note,
}

/// Every version tag this repository carries, newest last.
pub(crate) fn tags(root: &Path) -> Vec<String> {
    let out = std::process::Command::new("git")
        .current_dir(root)
        .args(["tag", "--list", "v[0-9]*"])
        .output();
    let Ok(out) = out else { return Vec::new() };
    let mut list: Vec<(Version, String)> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter_map(|l| Version::parse(l.trim_start_matches('v')).map(|v| (v, l.to_string())))
        .collect();
    // precedence, so a pre-release tag sorts below its own final and alpha.10 above alpha.2
    list.sort_by(|(a, _), (b, _)| a.cmp(b));
    list.into_iter().map(|(_, t)| t).collect()
}

/// The release records the layer holds, newest last by version.
fn records(objects: &[Object]) -> Vec<(Version, String, Option<String>, Option<String>)> {
    let mut list: Vec<_> = objects
        .iter()
        .filter(|o| o.kind == super::changelog::RELEASE_KIND)
        .filter_map(|o| {
            let raw = o.metadata.get("version")?.as_str()?;
            let v = Version::parse(raw)?;
            let tag = o
                .metadata
                .get("tag")
                .and_then(|t| t.as_str())
                .map(str::to_string);
            let commit = o
                .metadata
                .get("commit")
                .and_then(|c| c.as_str())
                .map(str::to_string);
            Some((v, raw.to_string(), tag, commit))
        })
        .collect();
    list.sort_by(|(a, ..), (b, ..)| a.cmp(b));
    list
}

/// The release a version is measured from, named without reading its surface.
///
/// ```
/// use majordomus_cli::release::compat::LastRelease;
/// let tagged = LastRelease {
///     version: "0.5.0".into(),
///     reference: "v0.5.0".into(),
///     read_at: "v0.5.0".into(),
///     recorded: false,
/// };
/// // a release known only from its tag is read at the tag itself
/// assert_eq!(tagged.read_at, tagged.reference);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastRelease {
    /// `0.5.0`.
    pub version: String,
    /// `v0.5.0`: the release, as a reader recognises it.
    pub reference: String,
    /// The ref its tree is read from: the commit its record names, else its tag.
    pub read_at: String,
    /// Whether the layer holds a record for it, rather than only a tag.
    pub recorded: bool,
}

/// The newest release by version: the highest the layer records, else the highest version
/// tag. The one selection — [`analyze`]'s baseline and the version report's last release
/// are both this, so the contract and the commit evidence always measure the same window.
fn latest(
    records: &[(Version, String, Option<String>, Option<String>)],
    tags: &[String],
) -> Option<LastRelease> {
    match records.last() {
        Some((_, raw, tag, commit)) => Some(LastRelease {
            version: raw.clone(),
            reference: tag.clone().unwrap_or_else(|| format!("v{raw}")),
            read_at: commit
                .clone()
                .or_else(|| tag.clone())
                .unwrap_or_else(|| format!("v{raw}")),
            recorded: true,
        }),
        None => tags.last().map(|t| LastRelease {
            version: t.trim_start_matches('v').to_string(),
            reference: t.clone(),
            read_at: t.clone(),
            recorded: false,
        }),
    }
}

/// The release [`analyze`] measures from when no `--since` is given, named without reading
/// its surface — `None` when nothing was published.
///
/// ```
/// use majordomus_cli::release::compat::last_release;
/// let dir = tempfile::tempdir().unwrap();
/// assert_eq!(last_release(dir.path(), &[]), None);
/// ```
pub fn last_release(root: &Path, objects: &[Object]) -> Option<LastRelease> {
    latest(&records(objects), &tags(root))
}

/// What to say about a tag the layer holds no release record for.
///
/// Two different things wear that shape, and calling both a defect is how the warning
/// stopped being read. Recording began at the earliest record the layer holds: a tag below
/// that version was cut before the practice existed, the release-record baseline
/// (`.ai/repo/release-record-baseline.txt`) already carries it as known debt, and no record
/// can be written for it now without inventing the digests a record is made of. A tag at or
/// above that version with no record is the real defect — something was published and the
/// evidence was not kept.
///
/// A tag whose name is not a version, and a layer with no records at all, both fall to the
/// warning: neither can be shown to predate anything.
///
/// ```
/// use majordomus_cli::release::compat::{unrecorded_tag, Severity};
/// use majordomus_cli::release::version::Version;
///
/// let first = Version::parse("0.3.1").unwrap();
/// let old = unrecorded_tag("v0.2.0", Some(&first));
/// assert_eq!(old.severity, Severity::Note);
/// assert_eq!(old.id, "tag-predates-records");
///
/// let new = unrecorded_tag("v0.4.0", Some(&first));
/// assert_eq!(new.severity, Severity::Warning);
/// assert_eq!(new.id, "tag-without-record");
/// ```
pub fn unrecorded_tag(tag: &str, first_recorded: Option<&Version>) -> Diagnostic {
    let predates = match (first_recorded, Version::parse(tag.trim_start_matches('v'))) {
        (Some(first), Some(v)) => v < *first,
        _ => false,
    };
    match (predates, first_recorded) {
        (true, Some(first)) => Diagnostic {
            id: "tag-predates-records".into(),
            severity: Severity::Note,
            message: format!(
                "{tag} is tagged and the layer holds no release record for it, because it \
                 predates v{}.{}.{}, the earliest release this layer records; the changelog \
                 and every baseline begin there",
                first.major, first.minor, first.patch
            ),
        },
        _ => Diagnostic {
            id: "tag-without-record".into(),
            severity: Severity::Warning,
            message: format!(
                "{tag} is tagged and the layer holds no release record for it; \
                 the changelog and every baseline read the records, so this release is \
                 invisible to them"
            ),
        },
    }
}

/// Find the release to measure against, and say what is incoherent about the release state
/// on the way.
///
/// The canonical baseline is the newest release the *layer records*, because a record is
/// what this repository writes when something is actually published; a tag is git's copy of
/// that fact and can be created by anyone. When the two disagree the record still wins and
/// the disagreement is reported, so the answer is never silently drawn from whichever source
/// happened to be newer.
fn resolve_baseline(
    root: &Path,
    objects: &[Object],
    since: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<Baseline, SurfaceError> {
    let tags = tags(root);
    let records = records(objects);

    // Every tag should have a record and every record a tag; neither direction is checked
    // anywhere else, and each is how a release goes half-published.
    let tagged: BTreeSet<String> = tags.iter().cloned().collect();
    let recorded_tags: BTreeSet<String> = records
        .iter()
        .map(|(_, raw, tag, _)| tag.clone().unwrap_or_else(|| format!("v{raw}")))
        .collect();
    // A tag with no record is two different things, and calling both a defect is how the
    // warning stopped being read. Recording began at the earliest record this layer holds:
    // every tag below that version was cut before the practice existed, and no record can be
    // written for it now without inventing the digests a record is made of. A tag at or above
    // that version with no record is the real defect — something was published and the layer
    // did not keep the evidence.
    let first_recorded = records.iter().map(|(v, ..)| v).min().cloned();
    for t in tagged.difference(&recorded_tags) {
        diagnostics.push(unrecorded_tag(t, first_recorded.as_ref()));
    }
    for t in recorded_tags.difference(&tagged) {
        diagnostics.push(Diagnostic {
            id: "record-without-tag".into(),
            severity: Severity::Warning,
            message: format!(
                "the layer records {t} and no such tag exists in this clone; \
                 either it was never pushed or the tags were not fetched"
            ),
        });
    }

    // The ref to read the surface from. For a record, that is the *commit* it names rather
    // than its tag: a record always carries the commit it published, and a tag is git's copy
    // of that fact — absent from a shallow clone, absent from a fork, and movable. The tag
    // stays the name the reports print, because that is what a reader recognises.
    let (version, reference, read_at) = match since {
        Some(r) => (
            Version::parse(r.trim_start_matches('v')).map_or_else(String::new, |v| v.to_string()),
            r.to_string(),
            r.to_string(),
        ),
        None => match latest(&records, &tags) {
            Some(last) => {
                if !last.recorded {
                    diagnostics.push(Diagnostic {
                        id: "baseline-from-tag".into(),
                        severity: Severity::Warning,
                        message: format!(
                            "the layer records no release, so {} was taken as the baseline from git's tags alone",
                            last.reference
                        ),
                    });
                }
                (last.version, last.reference, last.read_at)
            }
            None => return Err(SurfaceError::NothingPublished),
        },
    };

    let surface = Surface::read_ref(root, &read_at)?;
    let commit = match &surface.origin {
        super::surface::Origin::Ref { commit, .. } => commit.clone(),
        super::surface::Origin::WorkingTree => String::new(),
    };

    // The record's own commit against the one the tag points at: a tag moved after the
    // record was written makes every comparison since then measure the wrong tree.
    let recorded = records.iter().find(|(_, raw, _, _)| *raw == version);
    if let Some((_, _, _, Some(record_commit))) = recorded {
        if !commit.is_empty() && record_commit != &commit {
            diagnostics.push(Diagnostic {
                id: "tag-commit-mismatch".into(),
                severity: Severity::Error,
                message: format!(
                    "the release record for {version} names commit {} and {reference} points at {}; \
                     the surface being compared with is not the one that was published",
                    &record_commit[..record_commit.len().min(12)],
                    &commit[..commit.len().min(12)]
                ),
            });
        }
    }

    Ok(Baseline {
        version,
        reference,
        read_at,
        commit,
        recorded: recorded.is_some(),
        atoms: surface.atoms(),
        fingerprint: surface.fingerprint(),
    })
}

// ---------------------------------------------------------------------------- the plan

/// What the commit subjects since the baseline said about themselves.
///
/// Evidence, never authority. It is here so that a person can see the human account and the
/// measured one side by side, and so that [`VersionPlan::understated`] can say when the two
/// disagree — which is the case this whole subsystem exists to catch.
///
/// ```
/// use majordomus_cli::release::compat::{CommitEvidence, Impact};
/// let commits = CommitEvidence {
///     commits: 24,
///     implied: Impact::Patch,
///     breaking: Vec::new(),
/// };
/// // The contract moved by a minor and the subjects claim a patch: the plan reports that
/// // disagreement rather than deferring to the words.
/// assert!(commits.implied < Impact::Minor);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseCommitEvidence")]
pub struct CommitEvidence {
    /// How many commits since the baseline.
    pub commits: usize,
    /// What their conventional-commit types alone would have implied.
    pub implied: Impact,
    /// The subjects of the ones that claimed to be breaking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaking: Vec<String>,
}

/// Whether the tree may land or ship as it stands.
///
/// ```
/// use majordomus_cli::release::compat::Status;
/// assert_ne!(Status::Ok, Status::Blocked);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ReleaseStatus")]
pub enum Status {
    /// The declared version covers what the contract did.
    Ok,
    /// It does not, and the plan says by how much.
    Blocked,
}

/// The whole answer: what moved, what that requires, and what the tree declares.
///
/// One value, and every surface renders it — the command line, `/api/v1/release/analysis`,
/// the MCP tool, the Cockpit panel, the generated document and the CI gate. There is no
/// second computation anywhere, which is the property that makes the number mean something.
///
/// ```
/// use majordomus_cli::release::compat::{Status, VersionPlan};
/// # use majordomus_cli::release::compat::{Baseline, CommitEvidence, Impact, Policy};
/// # use majordomus_cli::release::version::Version;
/// let plan = VersionPlan {
///     policy: Policy::for_version(Version::parse("0.5.0").unwrap()),
///     baseline: Baseline {
///         version: "0.5.0".into(), reference: "v0.5.0".into(), read_at: "3a032c1e".into(),
///         commit: "3a032c1e".into(), recorded: true, atoms: 300, fingerprint: "sha256:a".into(),
///     },
///     declared_version: "0.5.0".into(),
///     tool_version: "0.5.0".into(),
///     writers_agree: true,
///     atoms: 333,
///     fingerprint: "sha256:b".into(),
///     implied: Impact::Minor,
///     required: Impact::Minor,
///     declared: Impact::None,
///     required_version: "0.6.0".into(),
///     status: Status::Blocked,
///     breaking: false,
///     changes: Vec::new(),
///     commits: CommitEvidence { commits: 24, implied: Impact::Patch, breaking: Vec::new() },
///     understated: true,
///     diagnostics: Vec::new(),
///     landing: None,
/// };
/// // The contract requires a minor and the version declares none: this tree may not land.
/// assert_eq!(plan.status, Status::Blocked);
/// assert!(plan.declared < plan.required);
/// assert!(plan.understated, "the commit subjects claim less than the contract did");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "ReleaseVersionPlan")]
pub struct VersionPlan {
    /// The policy the verdict was reached under.
    pub policy: Policy,
    /// The release this was measured against.
    pub baseline: Baseline,
    /// The version the crate manifest declares — the one place it is authored.
    pub declared_version: String,
    /// The version `bin/majordomus` prints: what its projection, `share/version.txt`, states.
    pub tool_version: String,
    /// Whether that projection is current — states what the manifest declares. The name is
    /// kept from when the version had two writers; the manifest is the only one now.
    pub writers_agree: bool,
    /// How many public atoms this tree carries.
    pub atoms: usize,
    /// The fingerprint of this tree's surface.
    pub fingerprint: String,
    /// What the surface movement amounts to on its own.
    pub implied: Impact,
    /// What the policy requires of it.
    pub required: Impact,
    /// What the two version numbers already represent.
    pub declared: Impact,
    /// The smallest version this tree may declare.
    pub required_version: String,
    /// Whether it does.
    pub status: Status,
    /// Whether anything a caller could hold is gone.
    pub breaking: bool,
    /// Every movement of the contract, worst first.
    pub changes: Vec<SurfaceChange>,
    /// What the commits said about themselves.
    pub commits: CommitEvidence,
    /// Whether the commit subjects understate what the contract actually did.
    pub understated: bool,
    /// Anything incoherent about the release state, whatever the verdict.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// What the tree is held to when the trunk it lands on allocates the version at landing
    /// (ADR 0134, slice C); absent when it does not, and the verdict is then exactly what it
    /// was before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landing: Option<super::landing::LandingGate>,
}

impl VersionPlan {
    /// The version the contract requires, when the analysis could measure one.
    ///
    /// The analysis still returns a plan when a fact it rests on is untrustworthy — a version
    /// that is not three numbers (`baseline-version-malformed`, `declared-version-malformed`,
    /// then a guess), a baseline whose record and tag name different commits
    /// (`tag-commit-mismatch`), a version stated by hand (`writers-disagree`,
    /// `version-stated-by-hand`) — so a caller that takes `required_version` as the
    /// contract's answer must ask this instead. It is sound exactly when `release bump` would
    /// write from it: any [`Severity::Error`] diagnostic ([`VersionPlan::has_errors`]) refuses,
    /// with every error's message, one per line, as `bump` prints them.
    ///
    /// ```
    /// # use majordomus_cli::release::compat::*;
    /// # use majordomus_cli::release::version::Version;
    /// # fn plan(required_version: &str, diagnostics: Vec<Diagnostic>) -> VersionPlan {
    /// #   VersionPlan { policy: Policy::for_version(Version::parse("0.5.0").unwrap()),
    /// #     baseline: Baseline { version: "0.5.0".into(), reference: "v0.5.0".into(),
    /// #       read_at: "c".into(), commit: "c".into(), recorded: true, atoms: 1,
    /// #       fingerprint: "sha256:a".into() },
    /// #     declared_version: required_version.into(), tool_version: "0.5.0".into(),
    /// #     writers_agree: true, atoms: 1, fingerprint: "sha256:b".into(),
    /// #     implied: Impact::Minor, required: Impact::Minor, declared: Impact::None,
    /// #     required_version: required_version.into(), status: Status::Blocked,
    /// #     breaking: false, changes: Vec::new(),
    /// #     commits: CommitEvidence { commits: 0, implied: Impact::None, breaking: Vec::new() },
    /// #     understated: false, diagnostics, landing: None }
    /// # }
    /// assert_eq!(plan("0.6.0", Vec::new()).measured_version(), Ok("0.6.0".into()));
    /// // no version line in the manifest: the analysis echoes "", which is no answer
    /// assert!(plan("", Vec::new()).measured_version().is_err());
    /// let guessed = Diagnostic { id: "baseline-version-malformed".into(),
    ///     severity: Severity::Error, message: "the baseline is not three numbers".into() };
    /// assert_eq!(plan("0.6.0", vec![guessed]).measured_version(),
    ///     Err("the baseline is not three numbers".into()));
    /// // any error refuses, not only a malformed version: the plan bump would not write from
    /// let moved = Diagnostic { id: "tag-commit-mismatch".into(),
    ///     severity: Severity::Error, message: "the tag moved".into() };
    /// let stale = Diagnostic { id: "projection-stale".into(),
    ///     severity: Severity::Warning, message: "run scripts/derive".into() };
    /// assert_eq!(plan("0.6.0", vec![stale.clone()]).measured_version(), Ok("0.6.0".into()));
    /// let unsound = plan("0.6.0", vec![moved.clone(), stale, moved]);
    /// assert!(unsound.has_errors());
    /// assert_eq!(unsound.measured_version(), Err("the tag moved\nthe tag moved".into()));
    /// ```
    pub fn measured_version(&self) -> Result<String, String> {
        // One soundness test with `release bump`: the plan it refuses to write from is the
        // plan the report refuses to decide from, for the same reasons.
        if self.has_errors() {
            let errors: Vec<&str> = self
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .map(|d| d.message.as_str())
                .collect();
            return Err(errors.join("\n"));
        }
        Version::parse(&self.required_version)
            .map(|v| v.to_string())
            .ok_or_else(|| {
                format!(
                    "the contract's required version '{}' is not three numbers",
                    self.required_version
                )
            })
    }

    /// How many changes moved the contract in each direction.
    ///
    /// ```
    /// # use majordomus_cli::release::compat::*;
    /// # use majordomus_cli::release::version::Version;
    /// # fn plan(changes: Vec<SurfaceChange>) -> VersionPlan {
    /// #   VersionPlan { policy: Policy::for_version(Version::parse("0.5.0").unwrap()),
    /// #     baseline: Baseline { version: "0.5.0".into(), reference: "v0.5.0".into(),
    /// #       read_at: "c".into(), commit: "c".into(), recorded: true, atoms: 1,
    /// #       fingerprint: "sha256:a".into() },
    /// #     declared_version: "0.5.0".into(), tool_version: "0.5.0".into(), writers_agree: true,
    /// #     atoms: 1, fingerprint: "sha256:b".into(), implied: Impact::Minor,
    /// #     required: Impact::Minor, declared: Impact::None, required_version: "0.6.0".into(),
    /// #     status: Status::Blocked, breaking: false, changes,
    /// #     commits: CommitEvidence { commits: 0, implied: Impact::None, breaking: Vec::new() },
    /// #     understated: false, diagnostics: Vec::new(), landing: None }
    /// # }
    /// # fn change(direction: Direction) -> SurfaceChange {
    /// #   SurfaceChange { impact: Impact::Minor, direction, surface: SurfaceKind::Capability,
    /// #     capability: "a.one".into(), id: "a.one".into(), detail: String::new() }
    /// # }
    /// let p = plan(vec![change(Direction::Added), change(Direction::Added), change(Direction::Removed)]);
    /// assert_eq!(p.counts(), (2, 0, 1), "added, changed, removed");
    /// ```
    pub fn counts(&self) -> (usize, usize, usize) {
        let n = |d: Direction| self.changes.iter().filter(|c| c.direction == d).count();
        (
            n(Direction::Added),
            n(Direction::Changed),
            n(Direction::Removed),
        )
    }

    /// Everything that is breaking on its own.
    ///
    /// ```
    /// # use majordomus_cli::release::compat::*;
    /// # use majordomus_cli::release::version::Version;
    /// # let breaking = SurfaceChange { impact: Impact::Major, direction: Direction::Removed,
    /// #   surface: SurfaceKind::Http, capability: "a.one".into(), id: "GET /x".into(),
    /// #   detail: String::new() };
    /// # let additive = SurfaceChange { impact: Impact::Minor, ..breaking.clone() };
    /// # let plan = VersionPlan { policy: Policy::for_version(Version::parse("1.0.0").unwrap()),
    /// #   baseline: Baseline { version: "1.0.0".into(), reference: "v1.0.0".into(),
    /// #     read_at: "c".into(), commit: "c".into(), recorded: true, atoms: 1,
    /// #     fingerprint: "sha256:a".into() },
    /// #   declared_version: "1.0.0".into(), tool_version: "1.0.0".into(), writers_agree: true,
    /// #   atoms: 1, fingerprint: "sha256:b".into(), implied: Impact::Major,
    /// #   required: Impact::Major, declared: Impact::None, required_version: "2.0.0".into(),
    /// #   status: Status::Blocked, breaking: true, changes: vec![breaking, additive],
    /// #   commits: CommitEvidence { commits: 0, implied: Impact::None, breaking: Vec::new() },
    /// #   understated: false, diagnostics: Vec::new(), landing: None };
    /// assert_eq!(plan.breaking_changes().count(), 1, "only what is breaking on its own");
    /// ```
    pub fn breaking_changes(&self) -> impl Iterator<Item = &SurfaceChange> {
        self.changes.iter().filter(|c| c.impact == Impact::Major)
    }

    /// Whether anything makes the plan itself untrustworthy.
    ///
    /// ```
    /// # use majordomus_cli::release::compat::*;
    /// # use majordomus_cli::release::version::Version;
    /// # let mut plan = VersionPlan { policy: Policy::for_version(Version::parse("0.5.0").unwrap()),
    /// #   baseline: Baseline { version: "0.5.0".into(), reference: "v0.5.0".into(),
    /// #     read_at: "c".into(), commit: "c".into(), recorded: true, atoms: 1,
    /// #     fingerprint: "sha256:a".into() },
    /// #   declared_version: "0.5.0".into(), tool_version: "0.5.0".into(), writers_agree: true,
    /// #   atoms: 1, fingerprint: "sha256:b".into(), implied: Impact::None,
    /// #   required: Impact::None, declared: Impact::None, required_version: "0.5.0".into(),
    /// #   status: Status::Ok, breaking: false, changes: Vec::new(),
    /// #   commits: CommitEvidence { commits: 0, implied: Impact::None, breaking: Vec::new() },
    /// #   understated: false, diagnostics: Vec::new(), landing: None };
    /// assert!(!plan.has_errors());
    /// // A warning leaves the plan standing; only an error makes it untrustworthy.
    /// plan.diagnostics.push(Diagnostic { id: "tag-without-record".into(),
    ///     severity: Severity::Warning, message: "…".into() });
    /// assert!(!plan.has_errors());
    /// plan.diagnostics.push(Diagnostic { id: "writers-disagree".into(),
    ///     severity: Severity::Error, message: "…".into() });
    /// assert!(plan.has_errors());
    /// ```
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }
}

/// The bump two version numbers already represent.
///
/// A number going *down* is not a bump at all, and is reported as [`Impact::None`] so that
/// the comparison with the requirement refuses it rather than ranking it.
///
/// ```
/// use majordomus_cli::release::compat::{declared_impact, Impact};
/// use majordomus_cli::release::version::Version;
/// let v = |s| Version::parse(s).unwrap();
/// assert_eq!(declared_impact(v("0.5.0"), v("0.6.0")), Impact::Minor);
/// assert_eq!(declared_impact(v("0.5.0"), v("1.0.0")), Impact::Major);
/// // A version going down is no bump at all, so it can never satisfy a requirement.
/// assert_eq!(declared_impact(v("0.5.0"), v("0.4.0")), Impact::None);
/// // A pre-release of the version a level owes is that level on its way.
/// assert_eq!(declared_impact(v("0.29.0"), v("1.0.0-alpha.1")), Impact::Major);
/// assert_eq!(declared_impact(v("1.0.0-alpha.1"), v("1.0.0-alpha.2")), Impact::Major);
/// assert_eq!(declared_impact(v("1.0.0-alpha.2"), v("1.0.0-alpha.1")), Impact::None);
/// ```
pub fn declared_impact(from: Version, to: Version) -> Impact {
    if to <= from {
        return Impact::None;
    }
    // The largest raise `to` reaches: one rule with the floor `release bump` holds a target
    // to ([`Version::reaches`]), so a pre-release of the version a level owes counts as that
    // level — 0.29.0 to 1.0.0-alpha.1 is a major — and the gate and the writer agree.
    [
        (Bump::Major, Impact::Major),
        (Bump::Minor, Impact::Minor),
        (Bump::Patch, Impact::Patch),
    ]
    .into_iter()
    .find(|(bump, _)| to.reaches(&from.clone().raised(*bump)))
    .map_or(Impact::None, |(_, impact)| impact)
}

/// The one analysis. Everything that answers a version question calls this.
///
/// ```
/// use majordomus_cli::capability::registry::CapabilityRegistry;
/// use majordomus_cli::release::compat::analyze;
///
/// let registry = CapabilityRegistry::builder().build().expect("an empty registry composes");
/// let dir = tempfile::tempdir().unwrap();
/// // A repository that has published nothing has no baseline, and the analysis refuses
/// // rather than reporting an empty diff — which would read as "nothing changed".
/// assert!(analyze(dir.path(), &registry, &[], None, None).is_err());
/// ```
///
/// `base` is the trunk the tree lands on. When the policy it commits allocates the version
/// at landing ([`super::landing::landing_gate`]), a pull request is held to carrying a
/// number it did not choose rather than to raising one ([`landing_verdict`]); `None`, or a
/// trunk that does not allocate, leaves the analysis exactly as it was.
pub fn analyze(
    root: &Path,
    registry: &crate::capability::registry::CapabilityRegistry,
    objects: &[Object],
    since: Option<&str>,
    base: Option<&str>,
) -> Result<VersionPlan, SurfaceError> {
    let mut diagnostics = Vec::new();
    let baseline = resolve_baseline(root, objects, since, &mut diagnostics)?;
    let landing = base.and_then(|b| match super::landing::landing_gate(root, b, "HEAD") {
        Ok(gate) => gate,
        Err(e) => {
            diagnostics.push(Diagnostic {
                id: "landing-unreadable".into(),
                severity: Severity::Error,
                message: format!(
                    "what a landing of this tree onto {b} allocates could not be told, so \
                     whether its version is a pull request's to raise is unknown: {e}"
                ),
            });
            None
        }
    });
    let base = Surface::read_ref(root, &baseline.read_at)?;
    let head = Surface::of_registry(registry);
    let changes = diff(&base, &head);

    let implied = changes
        .iter()
        .map(|c| c.impact)
        .max()
        .unwrap_or(Impact::None);
    let breaking = implied == Impact::Major;

    let declared_version = super::version::declared(root).unwrap_or_default();
    let tool_version = super::version::tool(root).unwrap_or_default();

    let base_v = Version::parse(&baseline.version);
    let policy = Policy::for_version(base_v.clone().unwrap_or(Version::new(0, 0, 0)));
    let required = policy.required_of(implied);

    if base_v.is_none() {
        diagnostics.push(Diagnostic {
            id: "baseline-version-malformed".into(),
            severity: Severity::Error,
            message: format!(
                "the baseline version '{}' is not three numbers, so the policy that governs it \
                 cannot be decided; pre-1.0 rules were assumed",
                baseline.version
            ),
        });
    }
    let declared_v = Version::parse(&declared_version);
    if declared_v.is_none() {
        diagnostics.push(Diagnostic {
            id: "declared-version-malformed".into(),
            severity: Severity::Error,
            message: format!(
                "the tree declares '{declared_version}', which is not three numbers; \
                 {} states it",
                super::version::MANIFEST
            ),
        });
    }
    // Where the version is stated: the projection against the authority, and any version
    // written down by hand. A stale projection is a warning — every bump leaves one until the
    // derivation runs, `generate --check` refuses it, and an error here would make the writer
    // refuse to correct a bump it had just made. The rest are errors.
    let writers_agree = super::version::projection_current(root);
    diagnostics.extend(super::version::diagnose(root));

    let (declared, required_version) = match (base_v, declared_v) {
        (Some(b), Some(d)) => {
            let owed = b.clone().raised_to(required);
            let impact = declared_impact(b, d.clone());
            // The smallest acceptable version, which is the baseline raised by the
            // requirement — unless the tree already declares something that reaches it: at
            // least that big, or a pre-release of it ([`Version::reaches`]).
            let required_version = if impact >= required && d.reaches(&owed) {
                d.to_string()
            } else {
                owed.to_string()
            };
            (impact, required_version)
        }
        _ => (Impact::None, declared_version.clone()),
    };

    // The human account of the same window, kept beside the measured one.
    let commit_changes =
        super::commits::in_range(root, &format!("{}..HEAD", baseline.reference), objects);
    let commits = CommitEvidence {
        commits: commit_changes.len(),
        implied: match super::version::bump_of(&commit_changes) {
            super::version::Bump::None => Impact::None,
            super::version::Bump::Patch => Impact::Patch,
            super::version::Bump::Minor => Impact::Minor,
            super::version::Bump::Major => Impact::Major,
        },
        breaking: commit_changes
            .iter()
            .filter(|c| c.breaking)
            .map(|c| c.subject.clone())
            .collect(),
    };
    let understated = commits.implied < implied;

    if let Some(verdict) = landing
        .as_ref()
        .and_then(|gate| landing_verdict(gate, &declared_version, declared, required))
    {
        diagnostics.push(verdict);
    }
    let status = status_of(declared, required, &diagnostics, landing.as_ref());

    Ok(VersionPlan {
        policy,
        baseline,
        declared_version,
        tool_version,
        writers_agree,
        atoms: head.atoms(),
        fingerprint: head.fingerprint(),
        implied,
        required,
        declared,
        required_version,
        status,
        breaking,
        changes,
        commits,
        understated,
        diagnostics,
        landing,
    })
}

/// Whether a tree may land as it stands: not while any diagnostic is an error, and not
/// while its version is below what the contract requires — unless the trunk it lands on
/// allocates the version at landing and the tree is not that trunk, because then the number
/// is the landing's to raise and a pull request's deficit is the expected state (ADR 0134).
///
/// ```
/// use majordomus_cli::release::compat::{status_of, Impact, Status};
/// assert_eq!(status_of(Impact::None, Impact::Minor, &[], None), Status::Blocked);
/// assert_eq!(status_of(Impact::Minor, Impact::Minor, &[], None), Status::Ok);
/// ```
pub fn status_of(
    declared: Impact,
    required: Impact,
    diagnostics: &[Diagnostic],
    landing: Option<&super::landing::LandingGate>,
) -> Status {
    let owes_its_version = landing.is_none_or(|gate| gate.on_trunk);
    if (owes_its_version && declared < required)
        || diagnostics.iter().any(|d| d.severity == Severity::Error)
    {
        Status::Blocked
    } else {
        Status::Ok
    }
}

/// What the gate says of a pull request's version when its trunk allocates at landing:
/// a number nobody allocated is the error `version-raised-by-hand`, and a version below the
/// contract's requirement is the note `version-allocated-at-landing`, because its landing
/// raises it. Nothing on the trunk itself, which [`status_of`] holds to the requirement.
///
/// ```
/// use majordomus_cli::release::compat::{landing_verdict, Impact, Severity};
/// use majordomus_cli::release::landing::{decide, Allocation, LandingGate, ReleasePolicy};
/// use majordomus_cli::release::version::Version;
/// let policy = ReleasePolicy { allocation: Allocation::Landing, floor: Impact::Minor, exempt: vec![] };
/// let gate = LandingGate { base: "master".into(), on_trunk: false, fork: "f".into(),
///     fork_version: "1.1.0".into(), trailers: vec![],
///     allocated: decide(Version::parse("1.1.0").unwrap(), Impact::Minor, &policy, &["a".into()]) };
/// let raised = landing_verdict(&gate, "1.3.0", Impact::Minor, Impact::Minor).unwrap();
/// assert_eq!((raised.id.as_str(), raised.severity), ("version-raised-by-hand", Severity::Error));
/// let owed = landing_verdict(&gate, "1.1.0", Impact::None, Impact::Minor).unwrap();
/// assert_eq!((owed.id.as_str(), owed.severity), ("version-allocated-at-landing", Severity::Note));
/// assert!(landing_verdict(&gate, "1.2.0", Impact::Minor, Impact::Minor).is_none());
/// ```
pub fn landing_verdict(
    gate: &super::landing::LandingGate,
    declared_version: &str,
    declared: Impact,
    required: Impact,
) -> Option<Diagnostic> {
    if gate.on_trunk {
        return None;
    }
    let next = &gate.allocated.next_version;
    if !gate.allows(declared_version) {
        return Some(Diagnostic {
            id: "version-raised-by-hand".into(),
            severity: Severity::Error,
            message: format!(
                "the tree declares {declared_version}, and under release.allocation: landing a \
                 pull request does not raise the version: {} declares {}, this branch forked at \
                 {}, and its landing allocates {next}; leave {} at {}",
                gate.base,
                gate.allocated.trunk_version,
                gate.fork_version,
                super::version::MANIFEST,
                gate.fork_version
            ),
        });
    }
    (declared < required).then(|| Diagnostic {
        id: "version-allocated-at-landing".into(),
        severity: Severity::Note,
        message: format!(
            "the contract requires a {} release and the version declares {}: {} allocates the \
             version at landing, and this change lands as {next} ({} from {})",
            required.as_str(),
            declared.as_str(),
            gate.base,
            gate.allocated.selected.as_str(),
            gate.allocated.trunk_version
        ),
    })
}

#[cfg(test)]
mod tests {
    //! The compatibility matrix, as tests.
    //!
    //! Every row of the policy this repository documents is a case here, and both policy
    //! modes are exercised separately: a rule that is only written down is a rule nobody is
    //! holding to. They live in this file rather than beside it because
    //! `project.rust-command-tested-in-file` asks for that, and because the quality scanner
    //! counts a module as behaviourally tested only from the tests it can see in the file.
    use super::*;
    use crate::release::surface::{normalise, Origin, Surface, SURFACE_SCHEMA};
    use serde_json::json;

    /// A surface from a capability list in the registry's own shape.
    fn surface(caps: Value) -> Surface {
        let manifest = json!({"schema": "majordomus/capability-registry/v1", "capabilities": caps});
        // Reuse the real reader, so these tests exercise the same normalisation the engine does
        // rather than a convenient stand-in for it.
        serde_json::from_value::<Value>(manifest)
            .map(|m| Surface {
                schema: SURFACE_SCHEMA.to_string(),
                origin: Origin::WorkingTree,
                capabilities: crate::release::surface::public_capabilities(&m),
            })
            .expect("the manifest is a value")
    }

    /// One public capability, with whatever of the contract a case needs.
    fn cap(id: &str) -> Value {
        json!({"id": id, "kind": "query", "visibility": "public"})
    }

    /// The impact a diff between two capability lists amounts to.
    fn implied(base: Value, head: Value) -> Impact {
        diff(&surface(base), &surface(head))
            .iter()
            .map(|c| c.impact)
            .max()
            .unwrap_or(Impact::None)
    }

    /// The changes, for cases that assert on what was named rather than only how much.
    fn changes(base: Value, head: Value) -> Vec<SurfaceChange> {
        diff(&surface(base), &surface(head))
    }

    /// The two shapes of an unrecorded tag, and the two ways the question cannot be asked.
    #[test]
    fn a_tag_older_than_the_practice_is_a_note_and_a_newer_one_is_a_defect() {
        let first = Version::parse("0.3.1").expect("a version");

        // cut before the record practice began (.ai/repo/release-record-baseline.txt): a note
        for tag in ["v0.1.0", "v0.2.0", "v0.3.0"] {
            let d = unrecorded_tag(tag, Some(&first));
            assert_eq!(d.severity, Severity::Note, "{tag}");
            assert_eq!(d.id, "tag-predates-records", "{tag}");
            assert!(d.message.contains("predates v0.3.1"), "{}", d.message);
        }

        // the same version as the earliest record is not below it, and above it is the defect
        for tag in ["v0.3.1", "v0.4.0", "v1.0.0"] {
            let d = unrecorded_tag(tag, Some(&first));
            assert_eq!(d.severity, Severity::Warning, "{tag}");
            assert_eq!(d.id, "tag-without-record", "{tag}");
        }

        // nothing recorded at all: there is no practice to predate
        assert_eq!(unrecorded_tag("v0.1.0", None).severity, Severity::Warning);
        // a tag that is not a version cannot be placed either way
        assert_eq!(
            unrecorded_tag("v0.2.0-ai_documents", Some(&first)).id,
            "tag-without-record"
        );
        // a pre-release tag is a version, placed by precedence: below its own final, and so
        // below the earliest record here
        assert_eq!(
            unrecorded_tag("v0.2.0-ai-documents", Some(&first)).id,
            "tag-predates-records"
        );
        assert_eq!(
            unrecorded_tag("v0.3.1-rc.1", Some(&first)).id,
            "tag-predates-records"
        );
        assert_eq!(
            unrecorded_tag("v1.0.0-alpha.1", Some(&first)).id,
            "tag-without-record"
        );
    }

    // ------------------------------------------------------------------- identity and bindings

    #[test]
    fn an_unchanged_surface_owes_nothing() {
        assert_eq!(
            implied(json!([cap("a.one")]), json!([cap("a.one")])),
            Impact::None
        );
    }

    #[test]
    fn reordering_is_not_a_change() {
        let a = json!([cap("a.one"), cap("b.two"), cap("c.three")]);
        let b = json!([cap("c.three"), cap("a.one"), cap("b.two")]);
        assert_eq!(
            implied(a, b),
            Impact::None,
            "the registry's enumeration order is not the contract"
        );
    }

    #[test]
    fn diffing_a_surface_with_itself_is_empty() {
        let s = surface(json!([cap("a.one"), cap("b.two")]));
        assert!(diff(&s, &s).is_empty());
    }

    #[test]
    fn adding_a_capability_is_minor_and_removing_one_is_major() {
        assert_eq!(
            implied(json!([cap("a.one")]), json!([cap("a.one"), cap("b.two")])),
            Impact::Minor
        );
        assert_eq!(
            implied(json!([cap("a.one"), cap("b.two")]), json!([cap("a.one")])),
            Impact::Major
        );
    }

    #[test]
    fn renaming_a_capability_stays_breaking_rather_than_becoming_a_rename() {
        let found = changes(json!([cap("a.old")]), json!([cap("a.new")]));
        assert_eq!(found.len(), 2, "a removal and an addition, not one move");
        assert_eq!(found[0].impact, Impact::Major, "worst first");
        assert_eq!(found[0].direction, Direction::Removed);
        assert_eq!(found[0].id, "a.old");
        assert_eq!(found[1].direction, Direction::Added);
        assert_eq!(
            found.iter().map(|c| c.impact).max(),
            Some(Impact::Major),
            "a rename breaks the caller holding the old name"
        );
    }

    #[test]
    fn the_kind_is_part_of_the_contract() {
        let q = json!([{"id": "a.one", "kind": "query", "visibility": "public"}]);
        let c = json!([{"id": "a.one", "kind": "command", "visibility": "public"}]);
        assert_eq!(implied(q, c), Impact::Major);
    }

    #[test]
    fn making_a_capability_internal_is_a_removal() {
        let public = json!([cap("a.one")]);
        let internal = json!([{"id": "a.one", "kind": "query", "visibility": "internal"}]);
        let found = changes(public, internal);
        assert_eq!(found[0].impact, Impact::Major);
        assert_eq!(
            found[0].direction,
            Direction::Removed,
            "withdrawn from the public surface is gone, whatever the code still holds"
        );
    }

    /// Every binding a caller can hold, added and removed, in one table.
    #[test]
    fn every_binding_added_is_minor_and_removed_is_major() {
        let bare = json!([cap("a.one")]);
        let bound = |exposure: Value| json!([{"id": "a.one", "kind": "query", "visibility": "public", "exposure": exposure}]);
        let cases: &[(&str, Value)] = &[
            ("mcp tool", json!({"mcp": {"tool": "t"}})),
            (
                "mcp resource",
                json!({"mcp": {"resource": {"uri": "majordomus://r"}}}),
            ),
            (
                "route",
                json!({"http": {"method": "GET", "path": "/api/v1/x"}}),
            ),
            ("command", json!({"cli": {"path": ["a", "one"]}})),
        ];
        for (what, exposure) in cases {
            assert_eq!(
                implied(bare.clone(), bound(exposure.clone())),
                Impact::Minor,
                "a new {what} breaks nobody"
            );
            assert_eq!(
                implied(bound(exposure.clone()), bare.clone()),
                Impact::Major,
                "a {what} that is gone breaks whoever held it"
            );
        }
    }

    #[test]
    fn a_route_that_changes_method_or_path_is_breaking_both_ways() {
        let route = |m: &str, p: &str| {
            json!([{"id": "a.one", "kind": "query", "visibility": "public",
                    "exposure": {"http": {"method": m, "path": p}}}])
        };
        assert_eq!(
            implied(route("GET", "/api/v1/x"), route("POST", "/api/v1/x")),
            Impact::Major,
            "a caller issuing GET gets a method-not-allowed"
        );
        assert_eq!(
            implied(route("GET", "/api/v1/x"), route("GET", "/api/v1/y")),
            Impact::Major,
            "a caller holding the old path gets a 404"
        );
        let moved = changes(route("GET", "/api/v1/x"), route("GET", "/api/v1/y"));
        assert_eq!(
            moved.len(),
            2,
            "the old one is gone and the new one arrived"
        );
        assert!(moved[0].detail.contains("breaks"), "and it says why");
    }

    // --------------------------------------------------------------------------- input schemas

    /// A capability whose input is the given schema.
    fn with_input(schema: Value) -> Value {
        json!([{"id": "a.one", "kind": "query", "visibility": "public", "input": {"schema": schema}}])
    }

    /// A capability whose output is the given schema.
    fn with_output(schema: Value) -> Value {
        json!([{"id": "a.one", "kind": "query", "visibility": "public", "output": {"schema": schema}}])
    }

    #[test]
    fn an_input_that_demands_more_is_breaking_and_one_that_demands_less_is_not() {
        let optional = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        let required =
            json!({"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x"]});
        assert_eq!(
            implied(with_input(optional.clone()), with_input(required.clone())),
            Impact::Major,
            "a caller that did not send x is refused now"
        );
        assert_eq!(
            implied(with_input(required), with_input(optional)),
            Impact::Minor,
            "dropping a requirement breaks nobody"
        );
    }

    #[test]
    fn an_optional_input_field_added_is_minor_and_removed_is_major() {
        let one = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        let two = json!({"type": "object", "properties": {"x": {"type": "string"}, "y": {"type": "string"}}});
        assert_eq!(
            implied(with_input(one.clone()), with_input(two.clone())),
            Impact::Minor
        );
        // Every input in this repository denies unknown fields, so a property that is gone is
        // refused rather than ignored.
        assert_eq!(implied(with_input(two), with_input(one)), Impact::Major);
    }

    #[test]
    fn an_input_type_that_changes_is_breaking() {
        let s = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        let n = json!({"type": "object", "properties": {"x": {"type": "number"}}});
        let found = changes(with_input(s), with_input(n));
        assert_eq!(found[0].impact, Impact::Major);
        assert!(
            found[0].id.contains("properties.x"),
            "it names where: {}",
            found[0].id
        );
    }

    #[test]
    fn closing_an_open_object_is_breaking_and_opening_a_closed_one_is_not() {
        let open = json!({"type": "object", "additionalProperties": true});
        let closed = json!({"type": "object", "additionalProperties": false});
        assert_eq!(
            implied(with_input(open.clone()), with_input(closed.clone())),
            Impact::Major
        );
        assert_eq!(implied(with_input(closed), with_input(open)), Impact::Minor);
    }

    // -------------------------------------------------------------------------- output schemas

    #[test]
    fn an_output_that_promises_less_is_breaking_and_more_is_not() {
        let one = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        let two = json!({"type": "object", "properties": {"x": {"type": "string"}, "y": {"type": "string"}}});
        assert_eq!(
            implied(with_output(two.clone()), with_output(one.clone())),
            Impact::Major,
            "a caller reading y finds nothing"
        );
        assert_eq!(
            implied(with_output(one), with_output(two)),
            Impact::Minor,
            "a caller ignoring y is unaffected"
        );
    }

    #[test]
    fn the_same_edit_is_minor_in_an_input_and_major_in_an_output() {
        // This is the whole reason the comparator takes a role: a textual diff of the two
        // schemas is identical, and the compatibility answer is opposite.
        let optional = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        let required =
            json!({"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x"]});
        assert_eq!(
            implied(with_output(optional.clone()), with_output(required.clone())),
            Impact::Minor,
            "an output that is always present is a stronger promise"
        );
        assert_eq!(
            implied(with_input(optional), with_input(required)),
            Impact::Major,
            "an input that must be present is a stricter demand"
        );
    }

    #[test]
    fn an_output_that_stops_promising_a_field_is_breaking() {
        let promised =
            json!({"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x"]});
        let maybe = json!({"type": "object", "properties": {"x": {"type": "string"}}});
        let found = changes(with_output(promised), with_output(maybe));
        assert_eq!(found[0].impact, Impact::Major);
        assert!(
            found[0].detail.contains("no longer promised"),
            "{}",
            found[0].detail
        );
    }

    // ---------------------------------------------------------------------------------- enums

    #[test]
    fn narrowing_an_enum_is_breaking_and_widening_it_is_not() {
        let wide = json!({"type": "string", "enum": ["a", "b", "c"]});
        let narrow = json!({"type": "string", "enum": ["a", "b"]});
        assert_eq!(
            implied(with_input(wide.clone()), with_input(narrow.clone())),
            Impact::Major
        );
        assert_eq!(implied(with_input(narrow), with_input(wide)), Impact::Minor);
    }

    #[test]
    fn a_variant_removed_from_a_oneof_is_breaking() {
        let two = json!({"oneOf": [{"const": "a"}, {"const": "b"}]});
        let one = json!({"oneOf": [{"const": "a"}]});
        assert_eq!(
            implied(with_output(two.clone()), with_output(one.clone())),
            Impact::Major
        );
        assert_eq!(implied(with_output(one), with_output(two)), Impact::Minor);
    }

    #[test]
    fn a_nested_definition_is_compared_and_not_skipped() {
        let with = |inner: Value| {
            with_output(json!({
                "type": "object",
                "properties": {"item": {"$ref": "#/$defs/Item"}},
                "$defs": {"Item": inner}
            }))
        };
        let before = with(json!({"type": "object", "properties": {"x": {"type": "string"}}}));
        let after = with(json!({"type": "object", "properties": {}}));
        let found = changes(before, after);
        assert_eq!(
            found[0].impact,
            Impact::Major,
            "a field inside a $def is still a promise"
        );
        assert!(
            found[0].id.contains("$defs.Item"),
            "it names the path: {}",
            found[0].id
        );
    }

    // -------------------------------------------------------------- prose, and what is not one

    #[test]
    fn rewording_a_description_is_not_a_release() {
        let before = with_output(
            json!({"type": "object", "description": "one wording", "properties": {"x": {"type": "string", "description": "a"}}}),
        );
        let after = with_output(
            json!({"type": "object", "description": "a different and much longer wording", "properties": {"x": {"type": "string", "description": "b"}}}),
        );
        assert_eq!(
            implied(before, after),
            Impact::None,
            "a documentation change is not a contract change"
        );
    }

    #[test]
    fn an_unmodelled_constraint_change_is_breaking_rather_than_guessed_at() {
        let loose = json!({"type": "string"});
        let tight = json!({"type": "string", "pattern": "^a+$"});
        let found = changes(with_input(loose), with_input(tight));
        assert_eq!(
            found[0].impact,
            Impact::Major,
            "a constraint this comparator has no rule for is breaking, never a patch"
        );
        assert!(
            found[0].detail.contains("does not model"),
            "and it says that is why: {}",
            found[0].detail
        );
    }

    // --------------------------------------------------------------------------------- policy

    #[test]
    fn the_policy_below_one_zero_floors_a_breaking_change_at_a_minor() {
        let p = Policy::for_version(Version::parse("0.5.0").expect("a version"));
        assert_eq!(p.mode, Mode::Pre1_0Strict);
        assert_eq!(p.required_of(Impact::None), Impact::None);
        assert_eq!(
            p.required_of(Impact::Patch),
            Impact::None,
            "an unchanged surface owes nothing"
        );
        assert_eq!(p.required_of(Impact::Minor), Impact::Minor);
        assert_eq!(
            p.required_of(Impact::Major),
            Impact::Minor,
            "a removal below 1.0 costs a minor, not 1.0.0 — and is still named as breaking"
        );
    }

    #[test]
    fn the_policy_at_one_zero_and_above_is_semver() {
        let p = Policy::for_version(Version::parse("1.4.2").expect("a version"));
        assert_eq!(p.mode, Mode::Semver);
        assert_eq!(p.required_of(Impact::None), Impact::None);
        assert_eq!(p.required_of(Impact::Patch), Impact::None);
        assert_eq!(p.required_of(Impact::Minor), Impact::Minor);
        assert_eq!(p.required_of(Impact::Major), Impact::Major);
    }

    #[test]
    fn the_policy_names_itself_and_says_what_it_does() {
        for v in ["0.5.0", "2.0.0"] {
            let p = Policy::for_version(Version::parse(v).expect("a version"));
            assert_eq!(
                p.schema, POLICY_SCHEMA,
                "a verdict carries the rules it was reached under"
            );
            assert!(!p.statement().is_empty());
        }
    }

    // ------------------------------------------------------------------------ declared impact

    #[test]
    fn the_declared_bump_is_read_from_the_two_numbers() {
        let v = |s: &str| Version::parse(s).expect("a version");
        assert_eq!(declared_impact(v("0.5.0"), v("0.5.0")), Impact::None);
        assert_eq!(declared_impact(v("0.5.0"), v("0.5.1")), Impact::Patch);
        assert_eq!(declared_impact(v("0.5.0"), v("0.6.0")), Impact::Minor);
        assert_eq!(declared_impact(v("0.5.0"), v("1.0.0")), Impact::Major);
        // A version going down is not a small bump; it is no bump, and ranking it as a patch
        // would let a downgrade satisfy a requirement.
        assert_eq!(declared_impact(v("0.5.0"), v("0.4.0")), Impact::None);
        assert_eq!(declared_impact(v("1.0.0"), v("0.9.9")), Impact::None);
    }

    #[test]
    fn an_impact_ranks_above_the_ones_it_supersedes() {
        assert!(Impact::Major > Impact::Minor);
        assert!(Impact::Minor > Impact::Patch);
        assert!(Impact::Patch > Impact::None);
        for i in [Impact::None, Impact::Patch, Impact::Minor, Impact::Major] {
            assert_eq!(
                Impact::parse(i.as_str()),
                Some(i),
                "every impact round-trips through its word"
            );
        }
        assert_eq!(Impact::parse("enormous"), None);
    }

    #[test]
    fn a_version_is_raised_by_a_measured_impact() {
        let v = Version::parse("0.5.0").expect("a version");
        assert_eq!(v.clone().raised_to(Impact::None).to_string(), "0.5.0");
        assert_eq!(v.clone().raised_to(Impact::Patch).to_string(), "0.5.1");
        assert_eq!(v.clone().raised_to(Impact::Minor).to_string(), "0.6.0");
        assert_eq!(v.raised_to(Impact::Major).to_string(), "1.0.0");
    }

    // ------------------------------------------------------------------------- determinism

    #[test]
    fn the_same_surface_diffs_the_same_however_it_was_enumerated() {
        // Property-shaped without a property-testing dependency: the same logical change,
        // presented in every order, must produce the same verdict and the same report.
        let base = json!([cap("a.one"), cap("b.two"), cap("c.three")]);
        let orders = [
            json!([cap("a.one"), cap("b.two"), cap("d.four")]),
            json!([cap("d.four"), cap("a.one"), cap("b.two")]),
            json!([cap("b.two"), cap("d.four"), cap("a.one")]),
        ];
        let first = changes(base.clone(), orders[0].clone());
        for other in &orders[1..] {
            assert_eq!(
                changes(base.clone(), other.clone()),
                first,
                "the report is a function of the surfaces, not of their enumeration"
            );
        }
        // And it is the right verdict: one gone, one arrived.
        assert_eq!(first.iter().map(|c| c.impact).max(), Some(Impact::Major));
    }

    #[test]
    fn normalising_twice_changes_nothing_further() {
        let v = json!({"b": 1, "a": {"d": 2, "c": [{"f": 3, "e": 4}]}, "description": "x"});
        let once = normalise(&v);
        assert_eq!(normalise(&once), once);
    }

    // ------------------------------------------------------------------- the baseline

    /// A record as [`records`] reads it: the version, its raw spelling, its tag, its commit.
    fn record(
        raw: &str,
        tag: Option<&str>,
        commit: Option<&str>,
    ) -> (Version, String, Option<String>, Option<String>) {
        (
            Version::parse(raw).expect("three numbers"),
            raw.to_string(),
            tag.map(str::to_string),
            commit.map(str::to_string),
        )
    }

    /// The baseline is the newest release the layer records, read at the commit the record
    /// names; a tag stands in only when nothing is recorded, and says that it did.
    #[test]
    fn the_newest_release_is_the_layers_record_and_a_tag_only_stands_in_for_none() {
        let tags = vec!["v0.1.0".to_string(), "v0.9.0".to_string()];
        // a record wins over a newer tag, and is read at its own commit, named by its tag
        let recorded = latest(&[record("0.5.0", Some("v0.5.0"), Some("abc123"))], &tags);
        assert_eq!(
            recorded,
            Some(LastRelease {
                version: "0.5.0".into(),
                reference: "v0.5.0".into(),
                read_at: "abc123".into(),
                recorded: true,
            })
        );
        // the newest of several records, by version
        let newest = latest(
            &[
                record("0.2.0", Some("v0.2.0"), Some("aaa")),
                record("0.3.0", Some("v0.3.0"), Some("bbb")),
            ],
            &[],
        );
        assert_eq!(newest.map(|l| l.read_at), Some("bbb".to_string()));
        // a record that names no commit is read at its tag
        let at_tag = latest(&[record("0.5.0", Some("v0.5.0"), None)], &[]).unwrap();
        assert_eq!(
            (at_tag.reference.as_str(), at_tag.read_at.as_str()),
            ("v0.5.0", "v0.5.0")
        );
        // and one that names neither is the tag its version spells
        let bare = latest(&[record("0.5.0", None, None)], &[]).unwrap();
        assert_eq!(
            (bare.reference.as_str(), bare.read_at.as_str()),
            ("v0.5.0", "v0.5.0")
        );
        assert!(bare.recorded);
        // nothing recorded: the newest tag, read at itself, and not a record
        assert_eq!(
            latest(&[], &tags),
            Some(LastRelease {
                version: "0.9.0".into(),
                reference: "v0.9.0".into(),
                read_at: "v0.9.0".into(),
                recorded: false,
            })
        );
        // nothing published at all
        assert_eq!(latest(&[], &[]), None);
    }

    /// A git repository whose one commit carries `registry` at the registry's path and a
    /// manifest declaring `version`, tagged `v<version>`: a release known only from git.
    fn tagged(registry: Value, version: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let root = dir.path();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .current_dir(root)
                .args(args)
                .output()
                .expect("git runs");
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "t"]);
        let write = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write(
            crate::release::surface::REGISTRY,
            &serde_json::to_string(&registry).unwrap(),
        );
        write(
            crate::release::version::MANIFEST,
            &format!("[package]\nname = \"majordomus-cli\"\nversion = \"{version}\"\n"),
        );
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "release"]);
        git(&["tag", &format!("v{version}")]);
        dir
    }

    /// With no `--since`, and a release git knows and the layer does not record, the
    /// baseline is the tag — measured, at the tag's tree — and the answer says it was taken
    /// from the tags alone rather than passing a tag off as a record.
    #[test]
    fn a_release_known_only_from_its_tag_is_the_baseline_and_says_so() {
        let empty = json!({"schema": "majordomus/capability-registry/v1", "capabilities": []});
        let dir = tagged(empty, "0.1.0");
        let mut diagnostics = Vec::new();
        let baseline =
            resolve_baseline(dir.path(), &[], None, &mut diagnostics).expect("a baseline");
        assert_eq!(baseline.version, "0.1.0");
        assert_eq!(baseline.reference, "v0.1.0");
        assert_eq!(baseline.read_at, "v0.1.0");
        assert!(!baseline.recorded);
        assert_eq!(
            baseline.commit.len(),
            40,
            "the tag's commit: {}",
            baseline.commit
        );
        let from_tag = diagnostics
            .iter()
            .find(|d| d.id == "baseline-from-tag")
            .expect("the baseline says it came from a tag");
        assert_eq!(from_tag.severity, Severity::Warning);
        assert!(from_tag.message.contains("v0.1.0"), "{}", from_tag.message);
        assert!(
            diagnostics.iter().any(|d| d.id == "tag-without-record"),
            "{diagnostics:?}"
        );
        assert!(diagnostics.iter().all(|d| d.severity == Severity::Warning));
    }

    /// The contract's answer is the plan's required version exactly when the plan is
    /// sound: every error refuses, all of them named, and a required version that is not
    /// three numbers is no answer either.
    #[test]
    fn the_measured_version_is_the_plans_answer_only_when_the_plan_is_sound() {
        let empty = json!({"schema": "majordomus/capability-registry/v1", "capabilities": []});
        let dir = tagged(empty, "0.1.0");
        let registry = crate::capability::registry::CapabilityRegistry::builder()
            .build()
            .expect("an empty registry");
        let plan = analyze(dir.path(), &registry, &[], None, None).expect("a plan");
        // nothing moved since the tag: the contract requires the release already made
        assert!(!plan.has_errors(), "{:?}", plan.diagnostics);
        assert_eq!(plan.required_version, "0.1.0");
        assert_eq!(plan.measured_version(), Ok("0.1.0".to_string()));

        let error = |message: &str| Diagnostic {
            id: "tag-commit-mismatch".into(),
            severity: Severity::Error,
            message: message.into(),
        };
        let mut unsound = plan.clone();
        unsound.diagnostics.push(error("the tag moved"));
        unsound
            .diagnostics
            .push(error("the record names another commit"));
        assert_eq!(
            unsound.measured_version(),
            Err("the tag moved\nthe record names another commit".to_string())
        );

        let mut guessed = plan;
        guessed.required_version = "0.1".into();
        assert_eq!(
            guessed.measured_version(),
            Err("the contract's required version '0.1' is not three numbers".to_string())
        );
    }

    /// The version tags are ordered by precedence, not by their spelling: a pre-release
    /// sorts below its own final, `alpha.10` above `alpha.2`, and a `v` tag that is not a
    /// version is left out. So the release measured from is the final `v1.0.0`, though
    /// `v1.0.0-alpha.2` sorts after it as text.
    #[test]
    fn version_tags_order_by_precedence_so_a_prerelease_sorts_below_its_final() {
        let empty = json!({"schema": "majordomus/capability-registry/v1", "capabilities": []});
        let dir = tagged(empty, "0.9.0");
        for tag in ["v1.0.0", "v1.0.0-alpha.10", "v1.0.0-alpha.2", "v1.x"] {
            let out = std::process::Command::new("git")
                .current_dir(dir.path())
                .args(["tag", tag])
                .output()
                .expect("git runs");
            assert!(out.status.success(), "git tag {tag}: {out:?}");
        }
        assert_eq!(
            tags(dir.path()),
            ["v0.9.0", "v1.0.0-alpha.2", "v1.0.0-alpha.10", "v1.0.0"]
        );
        let last = last_release(dir.path(), &[]).expect("a release");
        assert_eq!(
            (last.version.as_str(), last.reference.as_str()),
            ("1.0.0", "v1.0.0")
        );
        assert!(!last.recorded);
    }

    /// A release record object of the layer's own kind, carrying `version` and its tag.
    fn release_object(version: &str) -> Object {
        let mut metadata = serde_json::Map::new();
        metadata.insert("version".into(), version.into());
        metadata.insert("tag".into(), format!("v{version}").into());
        metadata.insert("commit".into(), "0".repeat(40).into());
        Object {
            kind: super::super::changelog::RELEASE_KIND.into(),
            identity: format!("v{version}"),
            uri: format!("majordomus://release-record/v{version}"),
            title: None,
            description: None,
            metadata: Value::Object(metadata),
            body: String::new(),
            content: String::new(),
            media_type: "application/yaml",
            provenance: crate::model::Provenance {
                path: format!(".ai/repo/releases/v{version}.yaml"),
                directory: ".ai/repo/releases".into(),
                source_class: "release".into(),
                section: None,
                bytes: 0,
                member: None,
            },
        }
    }

    /// The release records are ordered the same way, whatever order the index holds them
    /// in: a recorded alpha sorts below the final it precedes, alpha.10 above alpha.2, and
    /// a record whose version no reader can order is left out. The newest record by
    /// precedence is the release the contract is measured from.
    #[test]
    fn release_records_order_by_precedence_and_an_unorderable_one_is_left_out() {
        let objects = [
            release_object("1.0.0"),
            release_object("1.0.0-alpha.10"),
            release_object("0.29.0"),
            release_object("1.0.0-rc.01"),
            release_object("1.0.0-alpha.2"),
        ];
        let ordered: Vec<String> = records(&objects).into_iter().map(|r| r.1).collect();
        assert_eq!(
            ordered,
            ["0.29.0", "1.0.0-alpha.2", "1.0.0-alpha.10", "1.0.0"]
        );
        let dir = tempfile::tempdir().expect("a temporary directory");
        let last = last_release(dir.path(), &objects[1..]).expect("a recorded release");
        assert_eq!(last.version, "1.0.0-alpha.10");
        assert!(last.recorded);
    }

    /// A gate onto `master` at 1.1.0 for a branch that forked at 1.1.0, whose landing
    /// allocates 1.2.0, and on which a trailer took 1.4.0: three distinct numbers, so that
    /// each one the gate allows is allowed for its own reason.
    fn gate(on_trunk: bool) -> crate::release::landing::LandingGate {
        use crate::release::landing::{decide, Allocation, LandingGate, ReleasePolicy};
        let policy = ReleasePolicy {
            allocation: Allocation::Landing,
            floor: Impact::Minor,
            exempt: Vec::new(),
        };
        LandingGate {
            base: "master".into(),
            on_trunk,
            fork: "f0".into(),
            fork_version: "1.1.0".into(),
            allocated: decide(
                Version::parse("1.1.0").expect("a version"),
                Impact::Minor,
                &policy,
                &["src/a.rs".to_string()],
            ),
            trailers: vec!["1.4.0".into()],
        }
    }

    fn diagnostic(severity: Severity) -> Diagnostic {
        Diagnostic {
            id: "x".into(),
            severity,
            message: "x".into(),
        }
    }

    /// The one status rule, every row: an error blocks whatever the version; a deficit blocks
    /// with no landing and on the trunk itself; a pull request onto a trunk that allocates at
    /// landing is not blocked by its deficit; a version that meets the requirement exactly
    /// is no deficit; a warning or a note blocks nothing.
    #[test]
    fn the_status_is_one_rule_and_a_landing_lifts_only_a_pull_requests_deficit() {
        let (pr, trunk) = (gate(false), gate(true));
        let error = [diagnostic(Severity::Error)];
        let soft = [diagnostic(Severity::Warning), diagnostic(Severity::Note)];
        for (declared, required, diagnostics, landing, want) in [
            (Impact::None, Impact::Minor, &[][..], None, Status::Blocked),
            (
                Impact::None,
                Impact::Minor,
                &[][..],
                Some(&trunk),
                Status::Blocked,
            ),
            (Impact::None, Impact::Minor, &[][..], Some(&pr), Status::Ok),
            (
                Impact::None,
                Impact::Minor,
                &soft[..],
                Some(&pr),
                Status::Ok,
            ),
            (Impact::Minor, Impact::Minor, &[][..], None, Status::Ok),
            (Impact::Major, Impact::Minor, &soft[..], None, Status::Ok),
            (
                Impact::Minor,
                Impact::Minor,
                &error[..],
                None,
                Status::Blocked,
            ),
            (
                Impact::None,
                Impact::Minor,
                &error[..],
                Some(&pr),
                Status::Blocked,
            ),
            (
                Impact::Minor,
                Impact::Minor,
                &error[..],
                Some(&trunk),
                Status::Blocked,
            ),
        ] {
            assert_eq!(
                status_of(declared, required, diagnostics, landing),
                want,
                "{declared:?} against {required:?}, {} diagnostic(s), landing {:?}",
                diagnostics.len(),
                landing.map(|g| g.on_trunk)
            );
        }
    }

    /// The hand-bump rule, every number: the fork's, the allocation and a trailer's are each
    /// carried without choosing; anything else is refused naming the number, the trunk's
    /// and the allocation; a deficit is a note naming what the landing allocates; the trunk
    /// itself is told nothing here, because the status holds it to the requirement.
    #[test]
    fn a_pull_request_carries_a_number_nobody_chose_or_is_refused_for_the_one_it_did() {
        let pr = gate(false);
        assert_eq!(pr.allocated.next_version, "1.2.0");
        for carried in ["1.1.0", "1.2.0", "1.4.0"] {
            assert_eq!(
                landing_verdict(&pr, carried, Impact::Minor, Impact::Minor),
                None,
                "{carried} is not a hand bump"
            );
        }
        let raised = landing_verdict(&pr, "1.3.0", Impact::Minor, Impact::Minor)
            .expect("a hand bump is refused");
        assert_eq!(raised.id, "version-raised-by-hand");
        assert_eq!(raised.severity, Severity::Error);
        for named in [
            "1.3.0",
            "master declares 1.1.0",
            "forked at 1.1.0",
            "allocates 1.2.0",
        ] {
            assert!(
                raised.message.contains(named),
                "{named}: {}",
                raised.message
            );
        }
        // a hand bump is refused even when it covers what the contract requires
        assert!(landing_verdict(&pr, "2.0.0", Impact::Major, Impact::Minor).is_some());

        let owed =
            landing_verdict(&pr, "1.1.0", Impact::None, Impact::Minor).expect("a deficit is said");
        assert_eq!(owed.id, "version-allocated-at-landing");
        assert_eq!(owed.severity, Severity::Note);
        assert!(
            owed.message.contains("lands as 1.2.0 (minor from 1.1.0)"),
            "{}",
            owed.message
        );
        assert_eq!(
            landing_verdict(&pr, "1.1.0", Impact::None, Impact::None),
            None,
            "nothing owed, nothing said"
        );

        let trunk = gate(true);
        assert_eq!(
            landing_verdict(&trunk, "1.3.0", Impact::None, Impact::Minor),
            None
        );
        assert_eq!(
            landing_verdict(&trunk, "1.1.0", Impact::None, Impact::Minor),
            None
        );
    }

    // ------------------------------------------------------------------------- properties

    /// The analyzer's invariants, over generated registries rather than chosen examples
    /// (I3121).
    ///
    /// The cases above name the rows of the compatibility matrix; these hold the laws every
    /// row relies on, at proptest's default case count: a surface diffed with itself is empty,
    /// the registry's order is not the contract, anything new is at least a minor, anything
    /// gone is a major from 1.0.0, and normalising a schema twice is normalising it once.
    mod properties {
        use super::*;
        use proptest::prelude::*;
        use serde_json::json;

        /// A key a schema object may carry: the prose keys normalisation drops, the
        /// constraint keys it must keep, and arbitrary names.
        fn schema_key() -> impl Strategy<Value = String> {
            prop_oneof![
                prop::sample::select(vec![
                    "description",
                    "title",
                    "$comment",
                    "examples",
                    "example",
                    "type",
                    "properties",
                    "required",
                    "enum",
                    "items",
                    "oneOf",
                    "additionalProperties",
                ])
                .prop_map(str::to_string),
                "[a-z]{1,6}",
            ]
        }

        /// Any JSON value, nested a few levels, standing in for a schema.
        fn json_value() -> impl Strategy<Value = Value> {
            let leaf = prop_oneof![
                Just(Value::Null),
                any::<bool>().prop_map(Value::from),
                any::<i64>().prop_map(Value::from),
                "[a-z ]{0,8}".prop_map(Value::from),
            ];
            leaf.prop_recursive(4, 48, 5, |inner| {
                prop_oneof![
                    prop::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
                    prop::collection::vec((schema_key(), inner), 0..5)
                        .prop_map(|pairs| Value::Object(pairs.into_iter().collect())),
                ]
            })
        }

        /// One public capability in the registry's own shape, with every binding and both
        /// contracts optional.
        fn capability(id: String) -> impl Strategy<Value = Value> {
            (
                prop::sample::select(vec!["query", "command"]),
                proptest::option::of("[a-z_]{1,8}"),
                proptest::option::of("majordomus://[a-z]{1,6}"),
                proptest::option::of(prop::collection::vec("[a-z]{1,6}", 1..3)),
                proptest::option::of((
                    prop::sample::select(vec!["GET", "POST"]),
                    "/api/v1/[a-z]{1,8}",
                )),
                proptest::option::of(json_value()),
                proptest::option::of(json_value()),
            )
                .prop_map(move |(kind, tool, uri, cli, http, input, output)| {
                    let mut mcp = serde_json::Map::new();
                    if let Some(tool) = tool {
                        mcp.insert("tool".into(), json!(tool));
                    }
                    if let Some(uri) = uri {
                        mcp.insert("resource".into(), json!({"uri": uri}));
                    }
                    let mut exposure = serde_json::Map::new();
                    exposure.insert("mcp".into(), Value::Object(mcp));
                    if let Some(path) = cli {
                        exposure.insert("cli".into(), json!({"path": path}));
                    }
                    if let Some((method, path)) = http {
                        exposure.insert("http".into(), json!({"method": method, "path": path}));
                    }
                    let mut c = json!({
                        "id": id,
                        "kind": kind,
                        "visibility": "public",
                        "exposure": exposure,
                    });
                    if let Some(schema) = input {
                        c["input"] = json!({"schema": schema});
                    }
                    if let Some(schema) = output {
                        c["output"] = json!({"schema": schema});
                    }
                    c
                })
        }

        /// A registry's capability list: distinct ids, in id order.
        fn registry(sizes: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Value>> {
            prop::collection::btree_set("[a-c]\\.[a-z]{1,5}", sizes)
                .prop_flat_map(|ids| ids.into_iter().map(capability).collect::<Vec<_>>())
        }

        /// The same value with every object's keys in reverse order, at every depth: a
        /// generator that emits them differently.
        fn reverse_keys(v: &Value) -> Value {
            match v {
                Value::Object(map) => Value::Object(
                    map.iter()
                        .rev()
                        .map(|(k, v)| (k.clone(), reverse_keys(v)))
                        .collect(),
                ),
                Value::Array(items) => Value::Array(items.iter().map(reverse_keys).collect()),
                other => other.clone(),
            }
        }

        /// The impact a list of changes amounts to.
        fn worst(found: &[SurfaceChange]) -> Impact {
            found.iter().map(|c| c.impact).max().unwrap_or(Impact::None)
        }

        /// Whether a prose key survives anywhere in a value.
        fn carries_prose(v: &Value) -> bool {
            const PROSE: &[&str] = &["description", "title", "$comment", "examples", "example"];
            match v {
                Value::Object(map) => map
                    .iter()
                    .any(|(k, v)| PROSE.contains(&k.as_str()) || carries_prose(v)),
                Value::Array(items) => items.iter().any(carries_prose),
                _ => false,
            }
        }

        proptest! {
            /// A surface diffed with itself names no change, whatever it carries.
            #[test]
            fn a_surface_diffed_with_itself_is_empty(caps in registry(0..6)) {
                let s = surface(Value::Array(caps));
                let found = diff(&s, &s);
                prop_assert!(found.is_empty(), "{found:?}");
            }

            /// The registry's enumeration order, and a schema's key order, are not the
            /// contract: the same capabilities in another order are no change.
            #[test]
            fn reordering_a_surface_is_no_change(
                (caps, shuffled) in registry(0..6)
                    .prop_flat_map(|caps| (Just(caps.clone()), Just(caps).prop_shuffle()))
            ) {
                let reordered: Vec<Value> = shuffled.iter().map(reverse_keys).collect();
                let found = changes(Value::Array(caps), Value::Array(reordered));
                prop_assert!(found.is_empty(), "{found:?}");
            }

            /// A capability that was not there before, or a binding a capability did not
            /// have, breaks nobody and still moves the contract: at least a minor, under
            /// either policy.
            #[test]
            fn adding_a_distinct_atom_is_at_least_minor(
                caps in registry(0..6),
                extra in "new\\.[a-z]{1,5}".prop_flat_map(capability),
                at in any::<prop::sample::Index>(),
                tool in "fresh_[a-z]{1,6}",
            ) {
                let id = extra["id"].as_str().expect("an id").to_string();
                let mut grown = caps.clone();
                grown.insert(at.index(caps.len() + 1), extra);
                let found = changes(Value::Array(caps.clone()), Value::Array(grown));
                prop_assert!(worst(&found) >= Impact::Minor, "{found:?}");
                prop_assert!(
                    found.iter().any(|c| c.direction == Direction::Added && c.id == id),
                    "the new capability is named: {found:?}"
                );
                for base in ["0.5.0", "1.2.0"] {
                    let policy = Policy::for_version(Version::parse(base).expect("a version"));
                    prop_assert!(policy.required_of(worst(&found)) >= Impact::Minor);
                }

                // A binding added to a capability that already existed: the same law.
                let untooled = caps.iter().position(|c| c["exposure"]["mcp"].get("tool").is_none());
                if let Some(i) = untooled {
                    let mut bound = caps.clone();
                    bound[i]["exposure"]["mcp"]["tool"] = json!(tool);
                    let found = changes(Value::Array(caps), Value::Array(bound));
                    prop_assert!(worst(&found) >= Impact::Minor, "{found:?}");
                    prop_assert!(
                        found.iter().any(|c| c.direction == Direction::Added
                            && c.surface == SurfaceKind::McpTool
                            && c.id == tool),
                        "{found:?}"
                    );
                }
            }

            /// A capability, or a binding of one, that is gone breaks whoever held it: from
            /// 1.0.0 that is a major, and nothing less is allowed to ship it.
            #[test]
            fn removing_an_atom_is_at_least_major_from_1_0(
                caps in registry(1..6),
                at in any::<prop::sample::Index>(),
                (major, minor, patch) in (1u64..20, 0u64..50, 0u64..50),
            ) {
                let policy = Policy::for_version(
                    Version::parse(&format!("{major}.{minor}.{patch}")).expect("a version"),
                );
                prop_assert_eq!(policy.mode, Mode::Semver);

                let i = at.index(caps.len());
                let id = caps[i]["id"].as_str().expect("an id").to_string();
                let mut shrunk = caps.clone();
                shrunk.remove(i);
                let found = changes(Value::Array(caps.clone()), Value::Array(shrunk));
                prop_assert!(worst(&found) >= Impact::Major, "{found:?}");
                prop_assert_eq!(policy.required_of(worst(&found)), Impact::Major);
                prop_assert!(
                    found.iter().any(|c| c.direction == Direction::Removed && c.id == id),
                    "the removed capability is named: {found:?}"
                );

                // A binding taken from a capability that survives: the same law.
                if let Some(tool) = caps[i]["exposure"]["mcp"].get("tool").cloned() {
                    let mut unbound = caps.clone();
                    unbound[i]["exposure"]["mcp"]
                        .as_object_mut()
                        .expect("the mcp exposure is an object")
                        .remove("tool");
                    let found = changes(Value::Array(caps), Value::Array(unbound));
                    prop_assert!(worst(&found) >= Impact::Major, "{found:?}");
                    prop_assert_eq!(policy.required_of(worst(&found)), Impact::Major);
                    prop_assert!(
                        found.iter().any(|c| c.direction == Direction::Removed
                            && c.surface == SurfaceKind::McpTool
                            && Some(c.id.as_str()) == tool.as_str()),
                        "{found:?}"
                    );
                }
            }

            /// Normalisation is a fixed point: normalising its output changes nothing, and
            /// no prose key survives it at any depth.
            #[test]
            fn normalisation_is_idempotent(v in json_value()) {
                let once = normalise(&v);
                prop_assert_eq!(&normalise(&once), &once);
                prop_assert!(!carries_prose(&once), "{once}");
                // and the order a generator emitted keys in does not reach the result
                prop_assert_eq!(normalise(&reverse_keys(&v)), once);
            }
        }
    }
}
