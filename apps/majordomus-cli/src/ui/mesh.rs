//! Mesh: the machines working on this repository, their runtimes and sessions, and what the
//! mesh recorded. Read from `mesh.peers` and `mesh.events`.
//!
//! The topology is a graph of what the mesh runtime observed: a machine runs runtimes, a
//! runtime holds sessions. Every node is selectable; the selection is in the URL (`?node=`),
//! so it survives a reload and the browser's Back, and opens the inspector of that machine.
//! Liveness is the mesh runtime's own word per runtime; nothing here decides that a machine
//! is up, and discovery grants no authority (docs/MESH.md), so the inspector shows what a
//! node is and does, and offers no action the executor would not authorise.

use serde_json::Value;

use crate::capability::Context;
use crate::cockpit::html::{el, El};
use crate::cockpit::view::word_badge;

use super::dashboard::ROWS;
use super::shell::View;
use super::source::{ask_all, Answer, Source};
use super::view::{
    command, graph, hero, kpi, kpi_count, kpi_not_observed, list, not_observed, nothing, panel,
    table, text, unanswered, wide, GraphNode, Layout,
};

/// The route of the screen.
pub const ROUTE: &str = "/ui/mesh";

const PEERS: Source = Source::of("mesh.peers");
/// The journal as it stands now: its newest events, not the first page from its beginning.
const EVENTS: Source = Source::with("mesh.events", r#"{"newest":true}"#);
/// Every claim that still holds, with its scope, mode, session and intent: what the seats
/// are read from.
const CLAIMS: Source = Source::with(
    "mesh.state",
    r#"{"view":"full","kind":"claims","open":true}"#,
);
/// SSH between the nodes as the trunk declares it, and how this machine's ~/.ssh stands
/// against it (I5130).
const SSH: Source = Source::of("mesh.ssh");

/// A seat of the cooperation model and the claim scope that holds it
/// (`project.the-cooperation-model-is-the-owners-word`, ADR 0167). A `*` stands for one or
/// more characters. A session holds a seat by holding an exclusive claim on its scope, so
/// who holds it is read from the live claims, never from a list of names.
struct Seat {
    name: &'static str,
    scope: &'static str,
    does: &'static str,
}

/// The seats, in the order the rule lists them. Any other exclusive claim is a worker's.
const SEATS: &[Seat] = &[
    Seat {
        name: "Landing seat",
        scope: "campaign/*/landing",
        does: "lands every green head, alone, pinned to the head CI judged",
    },
    Seat {
        name: "Release seat",
        scope: "release/seat",
        does: "bumps, tags, records and verifies the site after landings",
    },
    Seat {
        name: "Repair lane",
        scope: "refs/heads/*",
        does: "merges master into a conflicting pull request, on its own branch",
    },
];

/// Whether a claimed path is a seat's scope: equal, or, with a `*`, the same text around it
/// with at least one character in its place.
fn seat_matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == path,
        Some((head, tail)) => {
            path.len() > head.len() + tail.len() && path.starts_with(head) && path.ends_with(tail)
        }
    }
}

/// The seat an exclusive claim holds, or `None` for a worker's claim; an advisory claim
/// holds no seat.
fn seat_of(claim: &Value) -> Option<&'static Seat> {
    if claim.get("mode").and_then(Value::as_str) != Some("exclusive") {
        return None;
    }
    let paths: Vec<&str> = claim
        .get("scope")
        .and_then(Value::as_array)
        .map(|s| s.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    SEATS
        .iter()
        .find(|seat| paths.iter().any(|p| seat_matches(seat.scope, p)))
}

/// The tone a runtime's liveness is drawn in: presentation of the runtime's own word.
fn liveness_tone(word: &str) -> &'static str {
    match word {
        "own" => "blue",
        "live" => "green",
        "expired" | "gone" | "dead" => "rose",
        _ => "orange",
    }
}

/// The liveness words of a machine's runtimes, as the mesh runtime observed them.
fn livenesses(m: &Value) -> Vec<String> {
    m.get("runtimes")
        .and_then(Value::as_array)
        .map(|rs| {
            rs.iter()
                .filter_map(|r| r.get("liveness").and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Where selecting a machine leads: this screen, with the machine in the URL.
/// How many characters of a session's intent its row shows; the rest is in the row's title.
const INTENT: usize = 160;

fn select(name: &str) -> String {
    format!("{ROUTE}?node={name}#node")
}

/// A short form of a long runtime or stream id, for a label: its last segment.
fn short(id: &str) -> String {
    id.rsplit('-')
        .next()
        .unwrap_or(id)
        .chars()
        .take(10)
        .collect()
}

/// Why this process observed no mesh, when `mesh.peers` answered that cooperation does not
/// run here: the runtime's absence, never an empty mesh. A published snapshot is read on a
/// runner that is on no mesh, and drawing that as `Mesh active: no` and `Machines: 0` states a
/// measurement nobody made (I2943). `None` when the mesh runs or the answer says nothing.
pub(crate) fn unobserved(peers: &Answer) -> Option<String> {
    let v = peers.ok()?;
    if v.get("active").and_then(Value::as_bool) != Some(false) {
        return None;
    }
    let why = v
        .get("reason")
        .and_then(Value::as_str)
        .filter(|r| !r.is_empty())
        .unwrap_or("cooperation does not run in this process");
    Some(format!("this runtime is not on the mesh ({why})"))
}

/// The Mesh screen; `query` may select one machine (`node`).
pub fn screen(ctx: &Context, query: &[(String, String)]) -> View {
    let answers = ask_all(ctx, &[PEERS, EVENTS, CLAIMS, SSH]);
    let selected = query
        .iter()
        .find(|(k, _)| k == "node")
        .map(|(_, v)| v.as_str());
    let host = query
        .iter()
        .find(|(k, _)| k == "ssh")
        .map(|(_, v)| v.as_str());
    let mut view = render(
        &answers[&PEERS],
        &answers[&EVENTS],
        &answers[&CLAIMS],
        selected,
    );
    view.main = view.main.child(
        el("div").class("mj-ui-grid").child(wide(panel(
            "SSH access",
            "Who may log in to every node and which node is which, declared under .ai/repo/mesh/ssh on the trunk and put in force by `majordomus mesh ssh apply` (the hub's hourly update runs it). Select a node or a key to drill in; the selection is in the URL.",
            ssh(&answers[&SSH], host),
            &[&answers[&SSH]],
        ))),
    );
    view
}

/// Where selecting a node or a key of the SSH panel leads: this screen, with it in the URL.
fn ssh_select(name: &str) -> String {
    format!("{ROUTE}?ssh={name}#ssh")
}

/// The SSH panel: a graph of the declared keys and nodes (every key may log in to every
/// node), the keys-by-nodes matrix with this machine's files under it, and, when one is
/// selected, the node or key drilled into.
fn ssh(answer: &Answer, selected: Option<&str>) -> El {
    unanswered(answer).unwrap_or_else(|| {
        let keys = list(answer, "/keys");
        let hosts = list(answer, "/hosts");
        if answer
            .ok()
            .and_then(|v| v.get("declared"))
            .and_then(Value::as_bool)
            != Some(true)
        {
            return el("div")
                .child(nothing(&text(
                    answer.ok().unwrap_or(&Value::Null),
                    "verdict",
                )))
                .child(command("majordomus mesh ssh enrol"));
        }
        let mut nodes: Vec<GraphNode> = Vec::new();
        let mut edges: Vec<(String, String)> = Vec::new();
        for h in &hosts {
            let name = text(h, "name");
            nodes.push(GraphNode {
                id: format!("host:{name}"),
                label: if h.get("this_machine").and_then(Value::as_bool) == Some(true) {
                    format!("{name} (this machine)")
                } else {
                    name.clone()
                },
                tone: "cyan",
                href: ssh_select(&name),
                kind: "node",
            });
        }
        for k in &keys {
            let label = text(k, "label");
            nodes.push(GraphNode {
                id: format!("key:{label}"),
                label: label.clone(),
                tone: "violet",
                href: ssh_select(&label),
                kind: "leaf",
            });
            for h in &hosts {
                edges.push((format!("key:{label}"), format!("host:{}", text(h, "name"))));
            }
        }
        let header: Vec<String> = std::iter::once("Node".to_string())
            .chain(keys.iter().map(|k| text(k, "label")))
            .collect();
        let header: Vec<&str> = header.iter().map(String::as_str).collect();
        let rows: Vec<El> = hosts
            .iter()
            .map(|h| {
                let name = text(h, "name");
                el("tr")
                    .child(
                        el("td").child(
                            el("a")
                                .class("mj-ui-row-link")
                                .attr("href", ssh_select(&name))
                                .child(
                                    el("span")
                                        .class("mj-ui-mono mj-ui-cell-title")
                                        .text(name.clone()),
                                ),
                        ),
                    )
                    .children(keys.iter().map(|_| el("td").child(word_badge("granted"))))
            })
            .collect();
        let matrix = table(&header, rows, "No node is declared.");
        let mut body = el("div").child(graph(
            "SSH: the declared keys and the nodes each may log in to",
            Layout::Force,
            &nodes,
            &edges,
            matrix,
        ));
        if let Some(name) = selected {
            body = body.child(ssh_inspector(name, &hosts, &keys));
        }
        let files: Vec<El> = list(answer, "/files")
            .iter()
            .map(|f| {
                el("tr")
                    .child(el("td").text(text(f, "role")))
                    .child(el("td").class("mj-ui-mono").text(text(f, "path")))
                    .child(el("td").child(word_badge(&text(f, "state"))))
            })
            .collect();
        let v = answer.ok().unwrap_or(&Value::Null);
        body.child(table(&["This machine's file", "Path", "State"], files, ""))
            .children(list(answer, "/pending").iter().map(|p| {
                el("p")
                    .class("mj-ui-dim")
                    .text(format!("pending: {}", p.as_str().unwrap_or_default()))
            }))
            .children(list(answer, "/refused").iter().map(|r| {
                el("p")
                    .class("mj-ui-dim")
                    .text(format!("refused: {}", r.as_str().unwrap_or_default()))
            }))
            .child(el("p").text(text(v, "verdict")))
            .child(
                el("p")
                    .class("mj-ui-dim")
                    .text(format!("next: {}", text(v, "next"))),
            )
    })
}

/// One node or key of the SSH panel drilled into: a node's names, addresses, login and host
/// key fingerprints with the command that reaches it; a key's fingerprint and the nodes it
/// opens. A name the answer does not hold is said to be unknown.
fn ssh_inspector(name: &str, hosts: &[Value], keys: &[Value]) -> El {
    let card = el("div").attr("id", "ssh").class("mj-ui-card");
    if let Some(h) = hosts.iter().find(|h| text(h, "name") == name) {
        let names = std::iter::once(name.to_string())
            .chain(list_strings(h, "aliases"))
            .collect::<Vec<_>>()
            .join(", ");
        let addresses = std::iter::once(text(h, "address"))
            .chain(list_strings(h, "addresses"))
            .collect::<Vec<_>>()
            .join(", ");
        return card
            .child(el("h3").text(format!("Node {name}")))
            .child(el("p").text(format!("names: {names}")))
            .child(
                el("p")
                    .class("mj-ui-mono")
                    .text(format!("addresses: {addresses}")),
            )
            .child(el("p").text(format!("login: {}", text(h, "user"))))
            .children(
                list_strings(h, "host_keys")
                    .into_iter()
                    .map(|k| el("p").class("mj-ui-mono").text(format!("host key {k}"))),
            )
            .child(command(&format!("ssh {name}")));
    }
    if let Some(k) = keys.iter().find(|k| text(k, "label") == name) {
        return card
            .child(el("h3").text(format!("Key {name}")))
            .child(el("p").class("mj-ui-mono").text(format!(
                "{} {}",
                text(k, "kind"),
                text(k, "fingerprint")
            )))
            .child(el("p").text(format!(
                "opens {} node(s): {}",
                hosts.len(),
                hosts.iter().map(|h| text(h, "name")).collect::<Vec<_>>().join(", ")
            )))
            .child(el("p").class("mj-ui-dim").text(text(k, "path")));
    }
    card.child(nothing(&format!("{name} is not a declared node or key")))
}

/// The strings of one array field of an entry.
fn list_strings(entry: &Value, key: &str) -> Vec<String> {
    entry
        .get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// The screen drawn from the three answers it reads, with `selected` the machine to inspect.
fn render(peers: &Answer, events: &Answer, claims: &Answer, selected: Option<&str>) -> View {
    let machines = list(peers, "/machines");
    let absent = unobserved(peers);

    let top = hero(
        "nodes",
        "cyan",
        "Mesh",
        "The machines working on this repository, and what they told each other.",
        "Select a machine, a runtime or a session to inspect it: what it runs, how alive each runtime is, who is working there and what the mesh recorded from it.",
        match &absent {
            Some(why) => vec![kpi_not_observed("Mesh", why, &peers.read("/active"))],
            None => vec![
                kpi("Mesh active", &peers.read("/active")),
                kpi_count("Machines", &peers.read("/machines")),
                kpi_count("Refused links", &peers.read("/refused")),
                kpi("Journal clock", &events.read("/lamport")),
            ],
        },
    );

    let topology = unanswered(peers)
        .or_else(|| absent.as_ref().map(|why| not_observed("The mesh", why)))
        .unwrap_or_else(|| {
            let mut nodes: Vec<GraphNode> = Vec::new();
            let mut edges: Vec<(String, String)> = Vec::new();
            for m in &machines {
                let name = text(m, "name");
                let words = livenesses(m);
                let alive = words.iter().any(|w| w == "live" || w == "own");
                let machine_id = format!("machine:{name}");
                nodes.push(GraphNode {
                    id: machine_id.clone(),
                    label: if m.get("local").and_then(Value::as_bool) == Some(true) {
                        format!("{name} (this machine)")
                    } else {
                        name.clone()
                    },
                    tone: if alive { "cyan" } else { "rose" },
                    href: select(&name),
                    kind: "node",
                });
                for r in m
                    .get("runtimes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let rid = text(r, "runtime");
                    let runtime_id = format!("runtime:{rid}");
                    nodes.push(GraphNode {
                        id: runtime_id.clone(),
                        label: short(&rid),
                        tone: liveness_tone(&text(r, "liveness")),
                        href: select(&name),
                        kind: "node",
                    });
                    edges.push((machine_id.clone(), runtime_id.clone()));
                    for s in r
                        .get("sessions")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        let key = text(s, "key");
                        let session_id = format!("session:{key}");
                        let label = s
                            .pointer("/info/session")
                            .and_then(Value::as_str)
                            .unwrap_or("session")
                            .to_string();
                        nodes.push(GraphNode {
                            id: session_id.clone(),
                            label,
                            tone: "violet",
                            href: select(&name),
                            kind: "leaf",
                        });
                        edges.push((runtime_id.clone(), session_id));
                    }
                }
            }
            let rows = machines.iter().map(machine_row).collect::<Vec<_>>();
            graph(
                "The mesh: machines, the runtimes they run and the sessions those runtimes hold",
                Layout::Force,
                &nodes,
                &edges,
                table(
                    &["Machine", "Where", "Runtimes"],
                    rows,
                    "No machine is known to the mesh runtime.",
                ),
            )
        });

    let mut grid = el("div").class("mj-ui-grid");
    if let Some(name) = selected {
        grid = grid.child(wide(inspector(name, &machines, peers, events)));
    }
    grid = grid
        .child(wide(panel(
            "Topology",
            "Every machine, runtime and session the mesh runtime knows; select one to inspect it.",
            topology,
            &[peers],
        )))
        .child(wide(panel(
            "Seats",
            "Who holds each seat of the cooperation model now, read from the live exclusive claims (rule project.the-cooperation-model-is-the-owners-word, ADR 0167). A seat nobody claims is said as vacant.",
            seats(claims),
            &[claims],
        )))
        .child(panel(
            "Journal",
            "The latest events the mesh recorded, newest first.",
            absent
                .as_ref()
                .map(|why| not_observed("The journal", why))
                .unwrap_or_else(|| journal(events, None)),
            &[events],
        ))
        .child(panel(
            "Refused links",
            "Links this runtime would not make, and why.",
            absent
                .as_ref()
                .map(|why| not_observed("Refused links", why))
                .unwrap_or_else(|| refused(peers)),
            &[peers],
        ));

    View::new(
        "Mesh",
        el("div").class("mj-ui-stack").child(top).child(grid),
    )
}

/// One machine as a table row that selects it.
fn machine_row(m: &Value) -> El {
    let name = text(m, "name");
    el("tr")
        .child(
            el("td").child(
                el("a")
                    .class("mj-ui-row-link")
                    .attr("href", select(&name))
                    .child(
                        el("span")
                            .class("mj-ui-mono mj-ui-cell-title")
                            .text(name.clone()),
                    ),
            ),
        )
        .child(
            el("td").text(match m.get("local").and_then(Value::as_bool) {
                Some(true) => "this machine",
                Some(false) => "remote",
                None => "unknown",
            }),
        )
        .child(
            el("td")
                .class("mj-ui-badges")
                .children(livenesses(m).iter().map(|w| word_badge(w))),
        )
}

/// How many claims a session holds. The summary view of `mesh.peers` counts them in
/// `claims_held` and leaves the `claims` list empty; an answer without the count lists them.
fn live_claims(session: &Value) -> u64 {
    session
        .get("claims_held")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| {
            session
                .get("claims")
                .and_then(Value::as_array)
                .map_or(0, |c| c.len() as u64)
        })
}

/// The inspector of one machine: what it is, its runtimes, the sessions they hold, their
/// claims, and the events the journal holds from it.
fn inspector(name: &str, machines: &[Value], peers: &Answer, events: &Answer) -> El {
    let Some(m) = machines.iter().find(|m| text(m, "name") == name) else {
        return panel(
            name,
            "The mesh runtime knows no machine by this name.",
            nothing("It may have left the mesh since the link was made; the topology below is what is known now."),
            &[peers],
        )
        .attr("id", "node");
    };
    let node = text(m, "node");
    let runtimes = m
        .get("runtimes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let runtime_rows = runtimes
        .iter()
        .map(|r| {
            let beat = r.get("last_beat_ms").and_then(Value::as_u64).map_or_else(
                || "unknown".to_string(),
                |ms| format!("{} s ago", ms / 1000),
            );
            let sessions = r
                .get("sessions")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            el("tr")
                .child(
                    el("td")
                        .class("mj-ui-mono")
                        .text(short(&text(r, "runtime"))),
                )
                .child(el("td").child(word_badge(&text(r, "liveness"))))
                .child(el("td").class("mj-ui-mono mj-ui-dim").text(beat))
                .child(el("td").class("mj-ui-mono").text(sessions.to_string()))
        })
        .collect::<Vec<_>>();
    let session_rows = runtimes
        .iter()
        .flat_map(|r| {
            r.get("sessions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .map(|s| {
            let info = |k: &str| {
                s.pointer(&format!("/info/{k}"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let claims = live_claims(&s);
            // a long intent is cut for the row and said whole in its title
            let said = info("intent");
            let intent: String = if said.chars().count() > INTENT {
                format!("{}…", said.chars().take(INTENT).collect::<String>())
            } else if said.is_empty() {
                "none".into()
            } else {
                said.clone()
            };
            // how long since the worker last showed progress, and what it said it was doing,
            // beside its name: its exclusive claims exclude by the first (I3990)
            let mut session = info("session");
            if let Some(ms) = s.get("progress_ms").and_then(Value::as_u64) {
                session.push_str(&format!(" · progress {} s ago", ms / 1000));
            }
            if let Some(phase) = s.get("phase").and_then(Value::as_str) {
                session.push_str(&format!(" · {phase}"));
            }
            el("tr")
                .child(el("td").class("mj-ui-mono").text(session))
                .child(
                    el("td").text(
                        format!("{} {}", info("worker"), info("client"))
                            .trim()
                            .to_string(),
                    ),
                )
                .child(el("td").class("mj-ui-mono").text(claims.to_string()))
                .child(
                    el("td")
                        .class("mj-ui-dim")
                        .attr_if("title", (!said.is_empty()).then_some(said))
                        .text(intent),
                )
        })
        .collect::<Vec<_>>();
    let body = el("div")
        .class("mj-ui-stack")
        .child(
            el("dl").class("mj-ui-facts").children(
                [
                    ("node", node.clone()),
                    (
                        "where",
                        match m.get("local").and_then(Value::as_bool) {
                            Some(true) => "this machine".into(),
                            Some(false) => "remote".into(),
                            None => "unknown".into(),
                        },
                    ),
                    ("runtimes", runtimes.len().to_string()),
                ]
                .into_iter()
                .map(|(k, v)| {
                    el("div")
                        .class("mj-ui-fact")
                        .child(el("dt").text(k))
                        .child(el("dd").class("mj-ui-mono").text(v))
                }),
            ),
        )
        .child(table(
            &["Runtime", "Liveness", "Last beat", "Active sessions"],
            runtime_rows,
            "It runs no runtime the mesh knows.",
        ))
        .child(table(
            &["Session", "Worker", "Claims held", "What it said"],
            session_rows,
            "No session is open on it.",
        ))
        .child(el("h3").class("mj-ui-panel-title").text("Its events"))
        .child(journal(events, Some(&node)));
    panel(
        name,
        "One machine of the mesh, as the mesh runtime observed it. Discovery grants no authority: what it may run is the executor's decision, not this page's.",
        body,
        &[peers, events],
    )
    .attr("id", "node")
}

/// The journal's latest events, newest first; with `node`, only the streams of that node.
fn journal(events: &Answer, node: Option<&str>) -> El {
    unanswered(events).unwrap_or_else(|| {
        let from_here: Vec<Value> = list(events, "/events")
            .into_iter()
            .rev()
            .filter(|e| node.is_none_or(|n| text(e, "stream").starts_with(n)))
            .collect();
        let rows = from_here
            .iter()
            .take(ROWS * 2)
            .map(|e| {
                let kind = e
                    .pointer("/body/kind")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string();
                // the journal stamps an event in seconds since the epoch, UTC
                let at = e
                    .get("at")
                    .and_then(Value::as_u64)
                    .map(|s| {
                        crate::peers::rfc3339(
                            std::time::UNIX_EPOCH + std::time::Duration::from_secs(s),
                        )
                    })
                    .unwrap_or_else(|| "unknown".into());
                el("tr")
                    .child(el("td").class("mj-ui-mono mj-ui-dim").text(at))
                    .child(el("td").text(kind))
                    .child(el("td").class("mj-ui-mono").text(short(&text(e, "stream"))))
            })
            .collect::<Vec<_>>();
        el("div")
            .child(table(
                &["At", "Event", "Stream"],
                rows,
                "The journal holds no event from here.",
            ))
            .children(super::view::more(
                (ROWS * 2).min(from_here.len()),
                from_here.len(),
                None,
            ))
    })
}

/// A claim's intent cut for its row, and the whole of it for the row's title.
fn said(claim: &Value) -> (String, Option<String>) {
    let whole = text(claim, "intent");
    if whole.is_empty() {
        return ("none".into(), None);
    }
    let cut = if whole.chars().count() > INTENT {
        format!("{}…", whole.chars().take(INTENT).collect::<String>())
    } else {
        whole.clone()
    };
    (cut, Some(whole))
}

/// One row of the seat table: the seat, who holds it, what it claims and what it said.
fn seat_row(seat: &str, holder: Option<&Value>, scope: String) -> El {
    let (who, intent, title) = match holder {
        Some(c) => {
            let session = text(c, "session");
            let who = session.rsplit('/').next().unwrap_or(&session).to_string();
            let (intent, title) = said(c);
            (who, intent, title)
        }
        None => ("vacant".into(), "nobody holds this claim now".into(), None),
    };
    el("tr")
        .child(el("td").class("mj-ui-cell-title").text(seat))
        .child(el("td").class("mj-ui-mono").text(who))
        .child(el("td").class("mj-ui-mono mj-ui-dim").text(scope))
        .child(
            el("td")
                .class("mj-ui-dim")
                .attr_if("title", title)
                .text(intent),
        )
}

/// The seats and who holds each, then every worker's exclusive claim: all of it read from
/// the live claims, so a seat moves when its claim moves and a crashed holder's seat falls
/// vacant when its claim expires.
fn seats(claims: &Answer) -> El {
    unanswered(claims).unwrap_or_else(|| {
        if claims
            .ok()
            .and_then(|v| v.get("active"))
            .and_then(Value::as_bool)
            != Some(true)
        {
            return nothing(
                "The mesh does not run here, so no seat can be held and none is drawn.",
            );
        }
        let live = list(claims, "/state/claims");
        let mut rows: Vec<El> = Vec::new();
        for seat in SEATS {
            let holders: Vec<&Value> = live
                .iter()
                .filter(|c| seat_of(c).is_some_and(|s| s.name == seat.name))
                .collect();
            if holders.is_empty() {
                rows.push(seat_row(seat.name, None, seat.scope.into()).attr("title", seat.does));
            }
            for c in holders {
                let scope = c
                    .get("scope")
                    .and_then(Value::as_array)
                    .and_then(|s| {
                        s.iter()
                            .filter_map(Value::as_str)
                            .find(|p| seat_matches(seat.scope, p))
                    })
                    .unwrap_or(seat.scope)
                    .to_string();
                rows.push(seat_row(seat.name, Some(c), scope));
            }
        }
        let workers: Vec<&Value> = live
            .iter()
            .filter(|c| {
                c.get("mode").and_then(Value::as_str) == Some("exclusive") && seat_of(c).is_none()
            })
            .collect();
        for c in workers.iter().take(ROWS * 2) {
            let scope = c
                .get("scope")
                .and_then(Value::as_array)
                .map(|s| {
                    let paths: Vec<&str> = s.iter().filter_map(Value::as_str).collect();
                    match paths.len() {
                        0 => String::new(),
                        1 => paths[0].to_string(),
                        n => format!("{} and {} more", paths[0], n - 1),
                    }
                })
                .unwrap_or_default();
            rows.push(seat_row("Worker", Some(c), scope));
        }
        el("div")
            .child(table(
                &["Seat", "Held by", "Claims", "What it said"],
                rows,
                "",
            ))
            .children(super::view::more(
                (ROWS * 2).min(workers.len()),
                workers.len(),
                None,
            ))
    })
}

fn refused(peers: &Answer) -> El {
    unanswered(peers).unwrap_or_else(|| {
        let rows = list(peers, "/refused")
            .iter()
            .map(|r| {
                el("tr")
                    .child(el("td").class("mj-ui-mono").text(text(r, "endpoint")))
                    .child(el("td").text(text(r, "direction")))
                    .child(
                        el("td").class("mj-ui-dim").text(
                            r.pointer("/refusal/detail")
                                .and_then(Value::as_str)
                                .unwrap_or_default(),
                        ),
                    )
            })
            .collect::<Vec<_>>();
        table(
            &["Endpoint", "Direction", "Why"],
            rows,
            "No link was refused.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A runtime's tone is its own word's presentation; an unknown word never reads as alive.
    #[test]
    fn an_unknown_liveness_is_never_drawn_as_alive() {
        assert_eq!(liveness_tone("live"), "green");
        assert_eq!(liveness_tone("own"), "blue");
        assert_eq!(liveness_tone("expired"), "rose");
        assert_eq!(liveness_tone("something-new"), "orange");
    }

    /// The summary view counts a session's claims and lists none; the count is what is drawn.
    #[test]
    fn a_session_shows_the_claims_the_summary_counts() {
        let summarised = serde_json::json!({ "claims": [], "claims_held": 3 });
        assert_eq!(live_claims(&summarised), 3);
        let listed = serde_json::json!({ "claims": [{}, {}] });
        assert_eq!(live_claims(&listed), 2);
        assert_eq!(live_claims(&serde_json::json!({})), 0);
    }

    /// Selecting a machine is a URL, so it survives a reload and the browser's Back.
    #[test]
    fn a_selection_is_a_url() {
        assert_eq!(select("641bdb94"), "/ui/mesh?node=641bdb94#node");
    }

    /// A machine the mesh does not know is said to be unknown, not drawn from nothing.
    #[test]
    fn an_unknown_machine_says_so() {
        let peers = Answer {
            source: PEERS,
            route: None,
            exposure: Default::default(),
            value: Ok(serde_json::json!({ "machines": [] }).into()),
            took: std::time::Duration::ZERO,
            standing: crate::ui::source::Standing::NOW,
        };
        let html = inspector("nowhere", &[], &peers, &peers).render();
        assert!(html.contains("knows no machine by this name"), "{html}");
    }

    fn answer(source: Source, value: Result<Value, String>) -> Answer {
        Answer {
            source,
            route: None,
            exposure: Default::default(),
            value: value.map(Into::into),
            took: std::time::Duration::ZERO,
            standing: crate::ui::source::Standing::NOW,
        }
    }

    /// A `mesh.peers` answer in the shape `MachineNode`/`RuntimeNode`/`SessionNode` serialise
    /// to: this machine with an own and an expired runtime, a remote machine that beats, one
    /// whose only runtime is gone, and one that says neither where it is nor what it runs.
    fn ssh_answer(declared: bool) -> Answer {
        answer(
            SSH,
            Ok(serde_json::json!({
                "declared": declared,
                "keys": [{"label": "cluster", "kind": "ssh-ed25519", "fingerprint": "SHA256:abc", "path": ".ai/repo/mesh/ssh/keys/cluster.pub"}],
                "hosts": [
                    {"name": "imac-4", "aliases": ["imac"], "address": "100.122.86.48", "addresses": ["192.168.100.50"],
                     "user": "korczis", "host_keys": ["ssh-ed25519 SHA256:h"], "this_machine": true},
                    {"name": "rpi4", "aliases": [], "address": "100.122.140.61", "addresses": [], "host_keys": []}
                ],
                "files": [{"role": "known_hosts", "path": "/h/.ssh/known_hosts", "state": "current", "lines": 3}],
                "pending": ["p"], "refused": ["r"],
                "verdict": if declared { "1 key(s) and 2 host(s) from origin/master are in force here" } else { "master declares no SSH access" },
                "next": "nothing"
            })),
        )
    }

    /// The SSH panel draws every declared node and key, the matrix, this machine's files,
    /// what is pending or refused and the next step; a selection drills into a node or a key,
    /// and a repository that declares nothing says so and names enrolment.
    #[test]
    fn the_ssh_panel_draws_the_declaration_and_drills_into_a_node_or_a_key() {
        let html = ssh(&ssh_answer(true), None).render();
        for part in [
            "imac-4 (this machine)",
            "cluster",
            "/ui/mesh?ssh=rpi4#ssh",
            "known_hosts",
            "pending: p",
            "refused: r",
            "next: nothing",
            "in force here",
        ] {
            assert!(html.contains(part), "{part}");
        }
        let node = ssh(&ssh_answer(true), Some("imac-4")).render();
        assert!(node.contains("Node imac-4") && node.contains("192.168.100.50"));
        assert!(node.contains("ssh imac-4") && node.contains("host key ssh-ed25519 SHA256:h"));
        let key = ssh(&ssh_answer(true), Some("cluster")).render();
        assert!(key.contains("Key cluster") && key.contains("opens 2 node(s): imac-4, rpi4"));
        let unknown = ssh(&ssh_answer(true), Some("ghost")).render();
        assert!(unknown.contains("ghost is not a declared node or key"));
        let none = ssh(&ssh_answer(false), None).render();
        assert!(none.contains("declares no SSH access") && none.contains("mesh ssh enrol"));
        assert_eq!(ssh_select("a"), "/ui/mesh?ssh=a#ssh");
    }

    fn peers() -> Answer {
        answer(
            PEERS,
            Ok(serde_json::json!({
                "active": true,
                "machines": [
                    {
                        "node": "641bdb94aa",
                        "name": "studio",
                        "local": true,
                        "runtimes": [
                            {
                                "runtime": "641bdb94aa-r1abcdef1234",
                                "this_runtime": true,
                                "liveness": "own",
                                "last_beat_ms": 4200,
                                "sessions": [
                                    {
                                        "key": "641bdb94aa-r1abcdef1234/s-1",
                                        "info": {
                                            "session": "s-1",
                                            "worker": "claude-code",
                                            "client": "2.1",
                                            "intent": "build the ui"
                                        },
                                        "state": "open",
                                        "claims": [{ "path": "a" }, { "path": "b" }],
                                        "reviews": []
                                    },
                                    {
                                        "key": "641bdb94aa-r1abcdef1234/anon",
                                        "info": {},
                                        "state": "open",
                                        "claims": [],
                                        "reviews": []
                                    }
                                ]
                            },
                            {
                                "runtime": "641bdb94aa-r2",
                                "this_runtime": false,
                                "liveness": "expired",
                                "sessions": []
                            }
                        ]
                    },
                    {
                        "node": "77aa",
                        "name": "lundra",
                        "local": false,
                        "runtimes": [
                            { "runtime": "77aa-r9", "liveness": "live", "last_beat_ms": 1000, "sessions": [] }
                        ]
                    },
                    {
                        "node": "88bb",
                        "name": "attic",
                        "local": false,
                        "runtimes": [{ "runtime": "88bb-r3", "liveness": "gone", "sessions": [] }]
                    },
                    { "node": "99cc", "name": "ghost" }
                ],
                "refused": [
                    {
                        "endpoint": "10.0.0.9:7000",
                        "direction": "outbound",
                        "refusal": { "detail": "not on the trust list" }
                    },
                    { "endpoint": "10.0.0.10:7000", "direction": "inbound" }
                ]
            })),
        )
    }

    /// A `mesh.events` answer: one event of this machine's runtime with its time and kind, and
    /// one of the remote runtime that says neither.
    fn events() -> Answer {
        answer(
            EVENTS,
            Ok(serde_json::json!({
                "lamport": 42,
                "events": [
                    {
                        "stream": "641bdb94aa-r1abcdef1234",
                        "at": 1_760_000_000u64,
                        "body": { "kind": "session.opened" }
                    },
                    { "stream": "77aa-r9", "body": {} }
                ]
            })),
        )
    }

    /// A `mesh.state` answer of live claims in the shape `CooperationState` serialises to: the
    /// landing seat held, the release seat vacant, a repair lane on one branch, a worker on
    /// two paths, and an advisory announcement that holds no seat.
    fn claims() -> Answer {
        answer(
            CLAIMS,
            Ok(serde_json::json!({
                "active": true,
                "view": "full",
                "state": {
                    "claims": [
                        {
                            "session": "641bdb94aa-r1abcdef1234/board-a3",
                            "scope": ["campaign/majordomus-autonomous-convergence/landing"],
                            "mode": "exclusive",
                            "intent": "landing top 70"
                        },
                        {
                            "session": "77aa-r9/board-p1",
                            "scope": ["refs/heads/fix/a", "refs/heads/fix/b"],
                            "mode": "exclusive",
                            "intent": "repair #1 and #2 against master"
                        },
                        {
                            "session": "77aa-r9/board-p2",
                            "scope": ["lib/a.sh", "test/cases/1_a.sh"],
                            "mode": "exclusive",
                            "intent": "I0001"
                        },
                        {
                            "session": "77aa-r9/board-p3",
                            "scope": ["release/seat"],
                            "mode": "advisory",
                            "intent": "only an announcement"
                        }
                    ]
                },
                "streams": []
            })),
        )
    }

    /// A claimed path is a seat's scope only where its pattern says: equal, or the same text
    /// around a `*` with something in its place.
    #[test]
    fn a_seat_is_matched_by_its_scope() {
        assert!(seat_matches("release/seat", "release/seat"));
        assert!(!seat_matches("release/seat", "release/seats"));
        assert!(seat_matches("campaign/*/landing", "campaign/x/landing"));
        assert!(!seat_matches("campaign/*/landing", "campaign//landing"));
        assert!(!seat_matches(
            "campaign/*/landing",
            "campaign/x/landing/more"
        ));
        assert!(seat_matches("refs/heads/*", "refs/heads/fix/a"));
        assert!(!seat_matches("refs/heads/*", "refs/heads/"));
    }

    /// The seats are read from the live claims: the held one names its session, the vacant
    /// one says so, a repair lane and a worker are drawn, and an advisory claim holds nothing.
    #[test]
    fn the_seats_are_read_from_the_live_claims() {
        let html = render(&peers(), &events(), &claims(), None).main.render();
        for drawn in [
            "Seats",
            "Landing seat",
            "board-a3",
            "campaign/majordomus-autonomous-convergence/landing",
            "landing top 70",
            "Release seat",
            ">vacant<",
            "Repair lane",
            "board-p1",
            "refs/heads/fix/a",
            "Worker",
            "board-p2",
            "lib/a.sh and 1 more",
        ] {
            assert!(html.contains(drawn), "{drawn} is not drawn: {html}");
        }
        assert!(
            !html.contains("only an announcement"),
            "an advisory claim holds no seat: {html}"
        );
    }

    /// A mesh that does not run draws no seat, and a claims source that cannot answer is said.
    #[test]
    fn no_seat_is_drawn_without_the_mesh() {
        let off = answer(
            CLAIMS,
            Ok(serde_json::json!({ "active": false, "view": "full" })),
        );
        let html = render(&peers(), &events(), &off, None).main.render();
        assert!(html.contains("no seat can be held"), "{html}");
        assert!(!html.contains(">vacant<"), "{html}");
        let failed = answer(CLAIMS, Err("no journal".into()));
        let html = render(&peers(), &events(), &failed, None).main.render();
        assert!(
            html.contains("mesh.state could not answer: no journal"),
            "{html}"
        );
    }

    /// Every seat the screen draws is a scope the rule names, in its own words; case 3150
    /// holds the converse.
    #[test]
    fn every_seat_is_named_by_the_rule() {
        let rule = include_str!(
            "../../../../.ai/repo/rules/project/the-cooperation-model-is-the-owners-word.v2.md"
        );
        for seat in SEATS {
            let row = format!("| {} | `{}` |", seat.name.to_lowercase(), seat.scope);
            assert!(
                rule.contains(&row),
                "the rule does not name the seat: {row}"
            );
        }
    }

    /// Every machine, runtime and session becomes a node of the graph and a row of its table,
    /// in the words the mesh runtime used, and the journal and the refused links are listed.
    #[test]
    fn the_topology_draws_every_machine_runtime_and_session() {
        let view = render(&peers(), &events(), &claims(), None);
        assert_eq!(view.status, 200);
        let html = view.main.render();
        // the graph: machines, their runtimes by short id, and the sessions those hold
        for drawn in [
            "machine:studio",
            "studio (this machine)",
            "runtime:641bdb94aa-r1abcdef1234",
            "r1abcdef12",
            "session:641bdb94aa-r1abcdef1234/s-1",
            "machine:lundra",
            "machine:attic",
            "rose",
        ] {
            assert!(
                html.contains(drawn),
                "the graph does not draw {drawn}: {html}"
            );
        }
        // the table under it: where each machine is, and its runtimes' own words
        for row in [
            "this machine",
            "remote",
            "unknown",
            "/ui/mesh?node=ghost#node",
        ] {
            assert!(html.contains(row), "no row says {row}");
        }
        for word in ["own", "expired", "live", "gone"] {
            assert!(html.contains(word), "the liveness {word} is not shown");
        }
        // no machine is selected, so there is no inspector
        assert!(!html.contains("id=\"node\""), "{html}");
        // the journal, newest first, with what it does not know said as unknown
        assert!(html.contains("session.opened"));
        assert!(
            html.contains("2025-10-09"),
            "the event's time is its own: {html}"
        );
        // the refused links, with the reason when the runtime gave one
        assert!(html.contains("10.0.0.9:7000") && html.contains("not on the trust list"));
        assert!(html.contains("10.0.0.10:7000") && html.contains("inbound"));
    }

    /// Selecting a machine opens its inspector: what it is, its runtimes with their beats,
    /// the sessions they hold with their claims, and only its own events.
    #[test]
    fn a_selected_machine_opens_its_inspector() {
        let html = render(&peers(), &events(), &claims(), Some("studio"))
            .main
            .render();
        assert!(html.contains("id=\"node\""), "{html}");
        assert!(html.contains("641bdb94aa"));
        assert!(
            html.contains("4 s ago"),
            "the beat is the runtime's own: {html}"
        );
        assert!(html.contains("claude-code 2.1"));
        assert!(html.contains("build the ui"));
        assert!(html.contains("Its events"));
        let inspector = html
            .split("Its events")
            .nth(1)
            .and_then(|rest| rest.split("Topology").next())
            .expect("the inspector's events");
        assert!(inspector.contains("session.opened"), "{inspector}");
        assert!(
            !inspector.contains("r9"),
            "another machine's event is not this machine's: {inspector}"
        );
    }

    /// A session that beat says beside its name how long ago its worker last made progress
    /// and what it said it was doing; one that never beat says neither (I3990).
    #[test]
    fn a_session_shows_its_progress_and_phase_beside_its_name() {
        let all = answer(
            PEERS,
            Ok(serde_json::json!({
                "active": true,
                "machines": [{
                    "node": "641bdb94aa",
                    "name": "studio",
                    "local": true,
                    "runtimes": [{
                        "runtime": "641bdb94aa-r1",
                        "liveness": "own",
                        "sessions": [
                            {
                                "key": "641bdb94aa-r1/board-p4",
                                "info": { "session": "board-p4", "client": "claude-code" },
                                "state": "active",
                                "claims": [],
                                "progress_ms": 12_400,
                                "phase": "waiting on CI run 42"
                            },
                            {
                                "key": "641bdb94aa-r1/lander",
                                "info": { "session": "lander", "client": "cli" },
                                "state": "active",
                                "claims": []
                            }
                        ]
                    }]
                }]
            })),
        );
        let machines = list(&all, "/machines");
        let html = inspector("studio", &machines, &all, &events()).render();
        assert!(
            html.contains("board-p4 · progress 12 s ago · waiting on CI run 42"),
            "{html}"
        );
        assert!(
            html.contains(">lander<"),
            "a silent name stands alone: {html}"
        );
    }

    /// A machine that says nothing about itself is shown with what is not known said so,
    /// never as a machine that runs nothing on purpose.
    #[test]
    fn a_machine_that_says_nothing_is_inspected_as_unknown() {
        let all = peers();
        let machines = list(&all, "/machines");
        let html = inspector("ghost", &machines, &all, &events()).render();
        assert!(html.contains("unknown"), "{html}");
        assert!(html.contains("It runs no runtime the mesh knows."));
        assert!(html.contains("No session is open on it."));
        assert!(html.contains("The journal holds no event from here."));
        // a remote machine is said to be remote, and a runtime with no beat has an unknown one
        let html = inspector("attic", &machines, &all, &events()).render();
        assert!(
            html.contains("remote") && html.contains("unknown"),
            "{html}"
        );
    }

    /// A source that could not answer is said to have failed, in every panel that reads it,
    /// and nothing is drawn from it.
    #[test]
    fn a_mesh_that_cannot_answer_is_said_and_never_drawn() {
        let peers = answer(PEERS, Err("the mesh is off".into()));
        let events = answer(EVENTS, Err("no journal".into()));
        let html = render(&peers, &events, &claims(), None).main.render();
        assert!(
            html.contains("mesh.peers could not answer: the mesh is off"),
            "{html}"
        );
        assert!(
            html.contains("mesh.events could not answer: no journal"),
            "{html}"
        );
        assert!(
            !html.contains("data-graph"),
            "a failed source draws no graph: {html}"
        );
    }

    /// An empty mesh says so in words rather than drawing an empty picture.
    #[test]
    fn an_empty_mesh_says_so() {
        let peers = answer(
            PEERS,
            Ok(serde_json::json!({ "machines": [], "refused": [] })),
        );
        let events = answer(EVENTS, Ok(serde_json::json!({ "events": [] })));
        let html = render(&peers, &events, &claims(), None).main.render();
        assert!(html.contains("No machine is known to the mesh runtime."));
        assert!(html.contains("No link was refused."));
        assert!(html.contains("The journal holds no event from here."));
    }

    /// A process on no mesh (a published snapshot's runner) says the mesh was not observed,
    /// with the runtime's own reason, and draws no count, no clock and no `no` (I2943).
    #[test]
    fn a_mesh_this_process_is_not_on_is_not_observed_never_zero() {
        let off = answer(
            PEERS,
            Ok(serde_json::json!({
                "active": false, "view": "summary", "reason": "not active: the mesh is not enabled",
                "machines": [], "refused": []
            })),
        );
        let events = answer(
            EVENTS,
            Ok(serde_json::json!({ "events": [], "lamport": 0 })),
        );
        let html = render(&off, &events, &claims(), None).main.render();
        assert!(html.contains(">not observed<"), "{html}");
        assert!(
            html.contains("this runtime is not on the mesh (not active: the mesh is not enabled)"),
            "{html}"
        );
        assert!(html.contains("The mesh was not observed here"), "{html}");
        assert!(html.contains("The journal was not observed here"), "{html}");
        for measured in [
            "Mesh active",
            "Journal clock",
            ">Machines<",
            "No machine is known",
        ] {
            assert!(
                !html.contains(measured),
                "{measured} drawn for an unobserved mesh: {html}"
            );
        }
        assert_eq!(unobserved(&peers()), None, "a running mesh is observed");
    }

    /// A label is the last segment of an id, at most ten characters, and the id itself when
    /// it has no segments.
    #[test]
    fn a_label_is_the_last_segment_of_an_id() {
        assert_eq!(short("641bdb94aa-r1abcdef1234"), "r1abcdef12");
        assert_eq!(short("77aa-r9"), "r9");
        assert_eq!(short("plain"), "plain");
        assert!(livenesses(&serde_json::json!({ "name": "ghost" })).is_empty());
    }

    /// A long intent is cut for its row and said whole in the row's title, a session that
    /// said nothing reads none, and a journal longer than its rows says how many it leaves out.
    #[test]
    fn a_long_intent_is_cut_and_said_whole_and_a_long_journal_counts_the_rest() {
        let long = "x".repeat(INTENT + 40);
        let peers = answer(
            PEERS,
            Ok(
                serde_json::json!({ "machines": [{ "node": "aa", "name": "studio", "runtimes": [{
                "runtime": "aa-r1", "liveness": "own",
                "sessions": [ { "info": { "session": "s-1", "intent": long } },
                              { "info": { "session": "s-2" } } ] }] }] }),
            ),
        );
        let many: Vec<Value> = (0..ROWS * 2 + 5)
            .map(|i| serde_json::json!({ "stream": "aa-r1", "at": 1_760_000_000u64 + i as u64, "body": { "kind": "beat" } }))
            .collect();
        let events = answer(EVENTS, Ok(serde_json::json!({ "events": many })));
        let html = render(&peers, &events, &claims(), Some("studio"))
            .main
            .render();
        assert!(
            html.contains(&format!("title=\"{long}\"")),
            "the whole intent is in the title"
        );
        assert!(
            html.contains(&format!("{}…", "x".repeat(INTENT))),
            "the row shows the cut"
        );
        assert!(html.contains("<td class=\"mj-ui-dim\">none</td>"), "{html}");
        assert!(html.contains("5 more not shown"), "{html}");
    }

    /// A worker that said nothing reads none, one that said much is cut and said whole in the
    /// row's title, and a worker's claim names no path, its one path, or its first and a count.
    #[test]
    fn a_workers_row_says_what_it_said_and_claims() {
        let long = "y".repeat(INTENT + 1);
        let claims = answer(
            CLAIMS,
            Ok(serde_json::json!({
                "active": true,
                "state": { "claims": [
                    { "session": "s/board-q1", "scope": [], "mode": "exclusive" },
                    { "session": "s/board-q2", "scope": ["only/one.rs"], "mode": "exclusive",
                      "intent": long },
                ]},
            })),
        );
        let html = seats(&claims).render();
        assert!(html.contains("board-q1"), "{html}");
        assert!(
            html.contains("<td class=\"mj-ui-mono mj-ui-dim\"></td>"),
            "a claim of no path names none: {html}"
        );
        assert!(html.contains(">none</td>"), "said nothing: {html}");
        assert!(html.contains(">only/one.rs</td>"), "{html}");
        assert!(!html.contains("only/one.rs and"), "{html}");
        assert!(html.contains(&format!("title=\"{long}\"")), "{html}");
        assert!(
            html.contains(&format!("{}…</td>", "y".repeat(INTENT))),
            "{html}"
        );
    }
}
