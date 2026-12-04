//! Acting on findings: one bounded recovery, then escalation off the watched host.
//!
//! The only recovery is `rerun-failed-jobs` of a trunk check run whose first attempt
//! failed, at most once per run: GitHub's attempt counter says whether it was retried, and
//! this machine's ledger says so too, so neither a lagging API nor a second watchdog makes
//! it twice. A run that publishes (a release, a deploy) is never rerun; a second publish is
//! worse than a stall.
//!
//! Escalation goes where the watched work does not run: one open GitHub issue labelled
//! `watchdog` collects a comment per new finding, with the `stalled` label on it while
//! anything is overdue and off it once nothing is, and — when this process holds the mesh —
//! a review request into the mesh journal, which every linked machine's monitor shows. Each
//! finding is escalated once per key: the key changes when the work changes state, so a run
//! that goes from queued to running and then stalls again is escalated again, and one that
//! stays stalled is not repeated every five minutes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::{human, Action, Finding, Standing};
use super::sources::gh;

/// The label of the one issue escalations are collected on.
pub(crate) const ISSUE_LABEL: &str = "watchdog";
/// The label that says something is stalled right now.
pub(crate) const STALLED_LABEL: &str = "stalled";
/// The title of that issue when the watchdog has to open it.
const ISSUE_TITLE: &str = "watchdog: stalled work";

/// What was done about one finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "WatchdogAct")]
pub struct Act {
    /// The finding's key.
    pub key: String,
    /// `rerun`, `escalated`, `already` (escalated or rerun before), `planned` (a dry run) or
    /// `failed`.
    pub did: String,
    /// Where, or why not.
    pub detail: String,
}

/// The ledger of what this machine already did, by finding key: what keeps a recovery
/// bounded and an escalation single when the channel cannot be read back.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Ledger {
    #[serde(default)]
    done: BTreeMap<String, u64>,
    /// Where it is kept; a ledger with none (a test's, a dry run's) is never written.
    #[serde(skip)]
    at: Option<PathBuf>,
}

impl Ledger {
    fn path() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("MAJORDOMUS_WATCHDOG_DIR").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(dir).join("ledger.json"));
        }
        crate::mesh::identity::default_state_dir().map(|d| d.join("watchdog").join("ledger.json"))
    }

    pub(crate) fn load() -> Ledger {
        let at = Self::path();
        let mut ledger: Ledger = at
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        ledger.at = at;
        ledger
    }

    fn save(&self) {
        let Some(path) = self.at.clone() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    fn has(&self, key: &str) -> bool {
        self.done.contains_key(key)
    }

    fn mark(&mut self, key: &str, at: u64) {
        self.done.insert(key.to_string(), at);
        // keep a month: a key is a state of one piece of work, and old ones never return
        let floor = at.saturating_sub(30 * 86_400);
        self.done.retain(|_, t| *t >= floor);
    }
}

/// The channel that carries actions out: GitHub through `gh`, and the mesh when present.
pub(crate) trait Channel {
    /// Rerun the failed jobs of run `id`.
    fn rerun_failed(&mut self, id: u64) -> Result<(), String>;
    /// The keys already escalated on the escalation issue, and its number (opening it when
    /// there is none and `open` is true).
    fn issue(&mut self, open: bool) -> Result<Option<(u64, Vec<String>)>, String>;
    /// Comment `body` on issue `number`.
    fn comment(&mut self, number: u64, body: &str) -> Result<String, String>;
    /// Put the `stalled` label on issue `number`, or take it off.
    fn stalled(&mut self, number: u64, on: bool) -> Result<(), String>;
    /// Say it on the mesh, when this process holds it; `Ok(false)` when it does not.
    fn mesh(&mut self, finding: &Finding) -> Result<bool, String>;
}

/// The login an escalation names when it is given none: the repository's owner, so that an
/// escalation is a notification and not one more record nobody reads.
pub(crate) fn owner(program: &str, root: &Path) -> Option<String> {
    gh(program, root, &["repos/{owner}/{repo}"])
        .ok()
        .and_then(|v| v["owner"]["login"].as_str().map(str::to_string))
}

/// The marker a comment carries for each finding it escalates.
fn marker(key: &str) -> String {
    format!("<!-- watchdog:{key} -->")
}

/// The keys a body's markers name.
fn markers(body: &str) -> Vec<String> {
    body.match_indices("<!-- watchdog:")
        .filter_map(|(i, _)| {
            let rest = &body[i + "<!-- watchdog:".len()..];
            rest.find(" -->").map(|end| rest[..end].to_string())
        })
        .collect()
}

/// Act on `findings`: recover what is safe to repeat, escalate the rest, once each. A dry
/// run says what it would do and touches nothing, the ledger included.
pub(crate) fn act(
    findings: &[Finding],
    channel: &mut dyn Channel,
    ledger: &mut Ledger,
    now: u64,
    dry_run: bool,
    mention: Option<&str>,
) -> Vec<Act> {
    let mut acts = Vec::new();
    let mut to_escalate: Vec<&Finding> = Vec::new();
    for f in findings {
        match &f.action {
            Action::Nothing => {}
            Action::RerunFailed { run } => {
                let key = format!("rerun:{run}");
                if ledger.has(&key) {
                    // rerun once already, from here: whatever it is now goes to a person
                    to_escalate.push(f);
                    continue;
                }
                if dry_run {
                    acts.push(planned(
                        f,
                        format!("would rerun the failed jobs of run {run}"),
                    ));
                    continue;
                }
                match channel.rerun_failed(*run) {
                    Ok(()) => {
                        ledger.mark(&key, now);
                        acts.push(Act {
                            key: f.key.clone(),
                            did: "rerun".into(),
                            detail: format!("the failed jobs of run {run} were rerun, once"),
                        });
                    }
                    Err(why) => {
                        acts.push(Act {
                            key: f.key.clone(),
                            did: "failed".into(),
                            detail: format!("rerun of {run} refused: {why}; escalating"),
                        });
                        to_escalate.push(f);
                    }
                }
            }
            Action::Escalate => to_escalate.push(f),
        }
    }

    let fresh: Vec<&Finding> = to_escalate
        .into_iter()
        .filter(|f| {
            if ledger.has(&f.key) {
                acts.push(Act {
                    key: f.key.clone(),
                    did: "already".into(),
                    detail: "escalated before from this machine".into(),
                });
                false
            } else {
                true
            }
        })
        .collect();
    let anything_stalled = findings.iter().any(|f| f.standing != Standing::Waiting);

    if dry_run {
        acts.extend(fresh.iter().map(|f| {
            planned(
                f,
                "would escalate on the watchdog issue and the mesh".into(),
            )
        }));
        return acts;
    }

    // the issue is opened only when there is something to say on it
    let issue = match channel.issue(!fresh.is_empty()) {
        Ok(issue) => issue,
        Err(why) => {
            for f in &fresh {
                acts.push(Act {
                    key: f.key.clone(),
                    did: "failed".into(),
                    detail: format!("the watchdog issue could not be read: {why}"),
                });
            }
            ledger.save();
            return acts;
        }
    };
    let Some((number, said)) = issue else {
        ledger.save();
        return acts;
    };
    let mut new: Vec<&Finding> = Vec::new();
    for f in fresh {
        if said.contains(&f.key) {
            ledger.mark(&f.key, now);
            acts.push(Act {
                key: f.key.clone(),
                did: "already".into(),
                detail: format!("escalated before on issue #{number}"),
            });
        } else {
            new.push(f);
        }
    }
    if !new.is_empty() {
        let body = comment_body(&new, mention);
        match channel.comment(number, &body) {
            Ok(url) => {
                for f in &new {
                    ledger.mark(&f.key, now);
                    let mesh = match channel.mesh(f) {
                        Ok(true) => " and the mesh",
                        Ok(false) => "",
                        Err(_) => " (the mesh refused it)",
                    };
                    acts.push(Act {
                        key: f.key.clone(),
                        did: "escalated".into(),
                        detail: format!("{url}{mesh}"),
                    });
                }
            }
            Err(why) => {
                for f in &new {
                    acts.push(Act {
                        key: f.key.clone(),
                        did: "failed".into(),
                        detail: format!("comment on #{number} refused: {why}"),
                    });
                }
            }
        }
    }
    if let Err(why) = channel.stalled(number, anything_stalled) {
        acts.push(Act {
            key: format!("label:{STALLED_LABEL}"),
            did: "failed".into(),
            detail: why,
        });
    }
    ledger.save();
    acts
}

fn planned(f: &Finding, detail: String) -> Act {
    Act {
        key: f.key.clone(),
        did: "planned".into(),
        detail,
    }
}

/// The comment that escalates `findings`: one line each with its evidence, where to look
/// and how to see it again, and the marker that keeps it from being said twice.
pub(crate) fn comment_body(findings: &[&Finding], mention: Option<&str>) -> String {
    let mut body = String::new();
    if let Some(who) = mention.filter(|m| !m.trim().is_empty()) {
        body.push_str(&format!("@{} ", who.trim().trim_start_matches('@')));
    }
    body.push_str(&format!(
        "{} piece(s) of work need a person:\n\n",
        findings.len()
    ));
    for f in findings {
        let deadline = f
            .deadline_seconds
            .map(|d| format!(", deadline {}", human(d)))
            .unwrap_or_default();
        body.push_str(&format!(
            "- **{}** {} — `{}` for {}{}: {}{}\n  reproduce: `{}`\n  {}\n",
            f.standing.as_str(),
            f.subject,
            f.state,
            human(f.age_seconds),
            deadline,
            f.evidence,
            f.link
                .as_deref()
                .map(|l| format!(" ({l})"))
                .unwrap_or_default(),
            f.reproduce,
            marker(&f.key),
        ));
    }
    body.push_str(
        "\nThe watchdog reran nothing it could not rerun safely; it says each state of each \
         piece of work once (`majordomus watchdog status`, docs/WATCHDOG.md).\n",
    );
    body
}

/// The channel of a real run: `gh api` against the repository at `root`, and the mesh
/// cooperation when this process holds one.
pub(crate) struct GithubChannel<'a> {
    pub(crate) program: String,
    pub(crate) root: &'a Path,
    pub(crate) cooperation: Option<std::sync::Arc<crate::mesh::cooperation::Cooperation>>,
}

impl Channel for GithubChannel<'_> {
    fn rerun_failed(&mut self, id: u64) -> Result<(), String> {
        let path = format!("repos/{{owner}}/{{repo}}/actions/runs/{id}/rerun-failed-jobs");
        gh(&self.program, self.root, &["-X", "POST", &path]).map(|_| ())
    }

    fn issue(&mut self, open: bool) -> Result<Option<(u64, Vec<String>)>, String> {
        let list =
            format!("repos/{{owner}}/{{repo}}/issues?labels={ISSUE_LABEL}&state=open&per_page=10");
        let v = gh(&self.program, self.root, &[&list])?;
        let found = v
            .as_array()
            .into_iter()
            .flatten()
            .filter(|i| i["pull_request"].is_null())
            .find_map(|i| i["number"].as_u64());
        let number = match (found, open) {
            (Some(n), _) => n,
            (None, false) => return Ok(None),
            (None, true) => {
                let created = gh(
                    &self.program,
                    self.root,
                    &[
                        "-X",
                        "POST",
                        "repos/{owner}/{repo}/issues",
                        "-f",
                        &format!("title={ISSUE_TITLE}"),
                        "-f",
                        "body=Work the watchdog found stalled past its deadline, one comment per finding (docs/WATCHDOG.md). The `stalled` label is on while anything is overdue.",
                        "-f",
                        &format!("labels[]={ISSUE_LABEL}"),
                    ],
                )?;
                created["number"]
                    .as_u64()
                    .ok_or_else(|| "the new issue has no number".to_string())?
            }
        };
        let mut said = Vec::new();
        for page in 1..=10 {
            let path = format!(
                "repos/{{owner}}/{{repo}}/issues/{number}/comments?per_page=100&page={page}"
            );
            let v = gh(&self.program, self.root, &[&path])?;
            let comments = v.as_array().cloned().unwrap_or_default();
            for c in &comments {
                said.extend(markers(c["body"].as_str().unwrap_or_default()));
            }
            if comments.len() < 100 {
                break;
            }
        }
        Ok(Some((number, said)))
    }

    fn comment(&mut self, number: u64, body: &str) -> Result<String, String> {
        let path = format!("repos/{{owner}}/{{repo}}/issues/{number}/comments");
        let v: Value = gh(
            &self.program,
            self.root,
            &["-X", "POST", &path, "-f", &format!("body={body}")],
        )?;
        Ok(v["html_url"].as_str().unwrap_or("commented").to_string())
    }

    fn stalled(&mut self, number: u64, on: bool) -> Result<(), String> {
        if on {
            let path = format!("repos/{{owner}}/{{repo}}/issues/{number}/labels");
            gh(
                &self.program,
                self.root,
                &[
                    "-X",
                    "POST",
                    &path,
                    "-f",
                    &format!("labels[]={STALLED_LABEL}"),
                ],
            )
            .map(|_| ())
        } else {
            let path = format!("repos/{{owner}}/{{repo}}/issues/{number}/labels/{STALLED_LABEL}");
            // a label that is not on the issue answers 404: nothing to take off
            match gh(&self.program, self.root, &["-X", "DELETE", &path]) {
                Err(why) if !why.contains("Not Found") && !why.contains("404") => Err(why),
                _ => Ok(()),
            }
        }
    }

    fn mesh(&mut self, f: &Finding) -> Result<bool, String> {
        let Some(c) = &self.cooperation else {
            return Ok(false);
        };
        c.request_review(
            "watchdog",
            format!(
                "watchdog: {} {} — {}",
                f.standing.as_str(),
                f.subject,
                f.state
            ),
            Vec::new(),
            None,
            None,
            Some(format!("{}\nreproduce: {}", f.evidence, f.reproduce)),
        )
        .map(|_| true)
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::watchdog::model::StallKind;

    /// A channel that records what it was asked and answers from what a test put in it.
    #[derive(Default)]
    pub(crate) struct Recorded {
        pub(crate) issue: Option<u64>,
        pub(crate) said: Vec<String>,
        pub(crate) reruns: Vec<u64>,
        pub(crate) comments: Vec<String>,
        pub(crate) stalled: Option<bool>,
        pub(crate) refuse_rerun: bool,
    }

    impl Channel for Recorded {
        fn rerun_failed(&mut self, id: u64) -> Result<(), String> {
            if self.refuse_rerun {
                return Err("HTTP 403".into());
            }
            self.reruns.push(id);
            Ok(())
        }
        fn issue(&mut self, open: bool) -> Result<Option<(u64, Vec<String>)>, String> {
            if self.issue.is_none() && open {
                self.issue = Some(7);
            }
            Ok(self.issue.map(|n| (n, self.said.clone())))
        }
        fn comment(&mut self, _: u64, body: &str) -> Result<String, String> {
            self.comments.push(body.to_string());
            self.said.extend(markers(body));
            Ok("https://github.com/o/r/issues/7#c".into())
        }
        fn stalled(&mut self, _: u64, on: bool) -> Result<(), String> {
            self.stalled = Some(on);
            Ok(())
        }
        fn mesh(&mut self, _: &Finding) -> Result<bool, String> {
            Ok(false)
        }
    }

    pub(crate) fn finding(key: &str, action: Action) -> Finding {
        Finding {
            key: key.into(),
            kind: StallKind::TrunkRun,
            subject: "validate on master".into(),
            state: "queued".into(),
            standing: if action == Action::Nothing {
                Standing::Waiting
            } else {
                Standing::Overdue
            },
            age_seconds: 72_000,
            deadline_seconds: Some(7_200),
            action,
            evidence: "queued for 20h00m".into(),
            reproduce: "gh api ...".into(),
            link: None,
        }
    }

    #[test]
    fn an_escalation_is_said_once_and_the_label_follows_what_is_stalled() {
        let f = [finding("trunk_run:1:queued", Action::Escalate)];
        let mut ch = Recorded::default();
        let mut ledger = Ledger::default();
        let acts = act(&f, &mut ch, &mut ledger, 100, false, Some("owner"));
        assert_eq!(acts[0].did, "escalated", "{acts:?}");
        assert!(ch.comments[0].starts_with("@owner "), "{}", ch.comments[0]);
        assert!(ch.comments[0].contains("<!-- watchdog:trunk_run:1:queued -->"));
        assert_eq!(ch.stalled, Some(true));

        // the next run, from this machine or from one with no ledger, says nothing new
        let again = act(&f, &mut ch, &mut ledger, 200, false, None);
        assert_eq!(again[0].did, "already");
        let mut fresh = Ledger::default();
        let elsewhere = act(&f, &mut ch, &mut fresh, 200, false, None);
        assert_eq!(elsewhere[0].did, "already");
        assert_eq!(ch.comments.len(), 1);

        // nothing stalled: the label comes off, and no issue is opened for nothing
        act(
            &[finding("trunk_run:2:queued", Action::Nothing)],
            &mut ch,
            &mut ledger,
            300,
            false,
            None,
        );
        assert_eq!(ch.stalled, Some(false));
        let mut quiet = Recorded::default();
        act(&[], &mut quiet, &mut Ledger::default(), 0, false, None);
        assert_eq!(
            quiet.issue, None,
            "no issue is opened when there is nothing to say"
        );
    }

    #[test]
    fn a_failed_run_is_rerun_once_and_then_escalated() {
        let f = [finding(
            "trunk_run:5:failed:1",
            Action::RerunFailed { run: 5 },
        )];
        let mut ch = Recorded::default();
        let mut ledger = Ledger::default();
        assert_eq!(
            act(&f, &mut ch, &mut ledger, 1, false, None)[0].did,
            "rerun"
        );
        // GitHub has not caught up and still says attempt 1: the ledger keeps it to one
        let second = act(&f, &mut ch, &mut ledger, 2, false, None);
        assert_eq!(ch.reruns, vec![5]);
        assert_eq!(second[0].did, "escalated");
    }

    #[test]
    fn a_refused_rerun_is_escalated_and_a_dry_run_touches_nothing() {
        let f = [finding(
            "trunk_run:6:failed:1",
            Action::RerunFailed { run: 6 },
        )];
        let mut ch = Recorded {
            refuse_rerun: true,
            ..Recorded::default()
        };
        let acts = act(&f, &mut ch, &mut Ledger::default(), 1, false, None);
        let did: Vec<&str> = acts.iter().map(|a| a.did.as_str()).collect();
        assert_eq!(did, vec!["failed", "escalated"]);

        let mut ch = Recorded::default();
        let mut ledger = Ledger::default();
        let dry = act(&f, &mut ch, &mut ledger, 1, true, None);
        assert_eq!(dry[0].did, "planned");
        assert!(ch.reruns.is_empty() && ch.comments.is_empty() && ch.issue.is_none());
        assert!(!ledger.has("rerun:6"));
    }

    #[test]
    fn markers_are_read_back_from_a_body() {
        let body = comment_body(
            &[
                &finding("a:1", Action::Escalate),
                &finding("b:2", Action::Escalate),
            ],
            None,
        );
        assert_eq!(markers(&body), vec!["a:1", "b:2"]);
    }
}
