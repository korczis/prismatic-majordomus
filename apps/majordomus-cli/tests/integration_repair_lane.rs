//! `majordomus prs repair --lane` through the real command line (I4998): the repair lane walks
//! every open pull request in the queue's rank order, rescues and repairs the ones whose only
//! quarrel with master is derived, and tells the owner of an authored conflict, against a bare
//! origin and a scripted `gh`.
//!
//! The harness is tests/integration_repair.rs's, copied as that file copies the executor's, with
//! the forge's label and comment writes added. test/cases/4998 drives the same command from a
//! shell; this file drives it from the test harness, so the executable that runs is the
//! instrumented one and the integrator's rescue, hold and owner paths are measured.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.com", "-c", "user.name=t"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The scripted forge. `@STATE@`, `@ORIGIN@` and `@WORK@` are replaced with the test's paths.
/// A file under the state directory changes an answer: `down` refuses every call,
/// `protection.json` holding `FAIL` or `TRANSIENT` refuses the protection read, `view-fails`
/// every `pr view`, `view-transient` the view of a successor; `view-<n>.json` is the successor
/// `n` as the forge shows it; `forget` and `unfetchable` lose the observation or the origin as
/// a merge is looked at. The declarations read (`api graphql`) answers that every listed pull
/// request is its owner's and that nothing mentions it.
const GH: &str = r#"#!/bin/sh
S="@STATE@"; O="@ORIGIN@"; W="@WORK@"
echo "$*" >> "$S/log"
if [ -f "$S/down" ]; then echo 'HTTP 401: Bad credentials' >&2; exit 1; fi
case "$1 $2" in
  "repo view") echo '{"nameWithOwner":"o/r","defaultBranchRef":{"name":"master"}}' ;;
  "api repos/o/r") echo '{"allow_merge_commit":true,"allow_squash_merge":true,"allow_rebase_merge":false}' ;;
  "api repos/o/r/commits/master") printf '{"sha":"%s"}\n' "$(git -C "$O" rev-parse master)" ;;
  "api repos/o/r/branches/master/protection")
    if grep -q TRANSIENT "$S/protection.json" 2>/dev/null; then echo 'gh: HTTP 503: Service Unavailable' >&2; exit 1
    elif grep -q FAIL "$S/protection.json" 2>/dev/null; then echo 'gh: Resource not accessible by integration (HTTP 403)' >&2; exit 1
    elif [ -f "$S/protection.json" ]; then cat "$S/protection.json"
    else echo 'gh: Branch not protected (HTTP 404)' >&2; exit 1; fi ;;
  "api repos/o/r/rules/branches/master")
    if grep -q FAIL "$S/rules.json" 2>/dev/null; then echo 'gh: Resource not accessible by integration (HTTP 403)' >&2; exit 1; fi
    cat "$S/rules.json" 2>/dev/null || echo '[]' ;;
  "api graphql") jq -c --slurpfile gone "$S/gone.json" '{data:{repository:{pullRequests:{pageInfo:{hasNextPage:false,endCursor:null},nodes:[.[]|select(.number as $n|($gone[0]|index($n))|not)|{number,authorAssociation:"OWNER",isCrossRepository:false,timelineItems:{pageInfo:{hasNextPage:false,endCursor:null},nodes:[]}}]}}}}' "$S/prs.json" ;;
  "pr list")
    case " $* " in
      *" --state closed "*) echo UNEXPECTED >> "$S/log"; exit 1 ;;
      *) jq -c --slurpfile gone "$S/gone.json" '[.[] | select(.number as $n | ($gone[0] | index($n)) | not)]' "$S/prs.json" ;;
    esac ;;
  "pr merge")
    n="$3"; mode="$(cat "$S/merge-mode" 2>/dev/null || echo ok)"
    if [ "$mode" = silent ]; then exit 1; fi
    if [ "$mode" = noop ]; then exit 0; fi
    if [ "$mode" = foreign ]; then
      t="$(mktemp -d)"; git clone -q "$O" "$t/f" 2>/dev/null
      (cd "$t/f" && echo "foreign before $n" >> foreign.txt && git -c user.email=f@example.com -c user.name=f add foreign.txt \
        && git -c user.email=f@example.com -c user.name=f commit -qm foreign && git push -q origin HEAD:master)
    fi
    t="$(mktemp -d)"
    git clone -q "$O" "$t/c" 2>/dev/null && cd "$t/c" && git fetch -q origin "refs/pull/$n/head" \
      && git -c user.email=f@example.com -c user.name=forge merge -q --no-ff FETCH_HEAD -m "Merge pull request #$n" \
      && git push -q origin HEAD:master || exit 1
    jq -c --argjson n "$n" '. + [$n]' "$S/gone.json" > "$S/gone.tmp" && mv "$S/gone.tmp" "$S/gone.json"
    touch "$S/merged-$n"
    if [ "$mode" = lost ]; then echo 'Post "https://api.github.com/graphql": net/http: request canceled (Client.Timeout exceeded) timed out' >&2; exit 1; fi ;;
  "pr view")
    if [ -f "$S/view-fails" ]; then echo 'HTTP 403: Resource not accessible by integration' >&2; exit 1; fi
    case " $* " in
      *" --json number,state,headRefOid,body,mergeCommit,baseRefName,author,isCrossRepository,changedFiles "*)
        if [ -f "$S/view-transient" ]; then echo 'HTTP 502: Bad Gateway' >&2; exit 1
        elif [ -f "$S/view-$3.json" ]; then cat "$S/view-$3.json"
        else echo "no pull requests found for #$3" >&2; exit 1; fi ;;
      *" --json state,headRefOid "*)
        if [ -f "$S/closed-$3" ]; then echo "CLOSED x"
        elif [ -f "$S/moved-$3" ]; then echo "OPEN $(cat "$S/moved-$3")"
        else jq -r --argjson n "$3" '.[] | select(.number == $n) | "OPEN " + .headRefOid' "$S/prs.json"; fi ;;
      *) if [ -f "$S/forget" ]; then rm -f "$W/.ai/local/state/integration/observation.json"; fi
         if [ -f "$S/unfetchable" ] && [ -d "$O" ]; then mv "$O" "$O.away"; fi
         if [ -f "$S/merged-$3" ]; then echo MERGED; else echo OPEN; fi ;;
    esac ;;
  "pr close") touch "$S/closed-$3"
    jq -c --argjson n "$3" '. + [$n]' "$S/gone.json" > "$S/gone.tmp" && mv "$S/gone.tmp" "$S/gone.json" ;;
  "api repos/{owner}/{repo}/issues/"*)
    n="$(echo "$2" | cut -d/ -f5)"; cat "$S/comments-$n" 2>/dev/null || true ;;
  "api -X")
    if [ -f "$S/tell-fails" ]; then echo 'HTTP 403: Resource not accessible by integration' >&2; exit 1; fi
    n="$(echo "$4" | cut -d/ -f5)"
    case "$4" in
      */labels) echo "$6" >> "$S/labels-$n" ;;
      */comments) printf '%s\n' "$6" | sed '1s/^body=//' >> "$S/comments-$n" ;;
      *) echo UNEXPECTED >> "$S/log"; exit 1 ;;
    esac ;;
  *) echo UNEXPECTED >> "$S/log"; exit 1 ;;
esac
"#;

struct Forge {
    _tmp: tempfile::TempDir,
    origin: PathBuf,
    work: PathBuf,
    bin: PathBuf,
    state: PathBuf,
}

impl Forge {
    /// A bare origin with a base commit, a clone of it, and a forge with no pull request open.
    fn new() -> Forge {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path().canonicalize().expect("canonical tempdir");
        let origin = base.join("origin.git");
        let work = base.join("work");
        let bin = base.join("bin");
        let state = base.join("state");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        git(
            &base,
            &["init", "-q", "--bare", "-b", "master", "origin.git"],
        );
        git(&base, &["clone", "-q", "origin.git", "work"]);
        // the person's identity, in the clone: the executor's own merges and commits run here,
        // and a machine with none configured (a CI runner) must not decide the outcome
        git(&work, &["config", "user.email", "t@example.com"]);
        git(&work, &["config", "user.name", "t"]);
        std::fs::write(work.join("a.txt"), "base\n").unwrap();
        git(&work, &["add", "a.txt"]);
        git(&work, &["commit", "-q", "-m", "base"]);
        git(&work, &["push", "-q", "origin", "HEAD:master"]);
        let script = GH
            .replace("@STATE@", &state.display().to_string())
            .replace("@ORIGIN@", &origin.display().to_string())
            .replace("@WORK@", &work.display().to_string());
        let gh = bin.join("gh");
        std::fs::write(&gh, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(state.join("gone.json"), "[]").unwrap();
        std::fs::write(
            state.join("protection.json"),
            r#"{"required_status_checks":{"strict":true,"contexts":["ci"]}}"#,
        )
        .unwrap();
        let f = Forge {
            _tmp: tmp,
            origin,
            work,
            bin,
            state,
        };
        f.open(&[]);
        f
    }

    /// A branch from the current master with one commit, pushed as pull request `n`'s head.
    fn branch(&self, n: u64) -> String {
        git(&self.work, &["fetch", "-q", "origin"]);
        git(
            &self.work,
            &[
                "checkout",
                "-q",
                "-B",
                &format!("feature/{n}"),
                "origin/master",
            ],
        );
        std::fs::write(self.work.join(format!("{n}.txt")), format!("{n}\n")).unwrap();
        git(&self.work, &["add", &format!("{n}.txt")]);
        git(&self.work, &["commit", "-q", "-m", &format!("change {n}")]);
        git(
            &self.work,
            &[
                "push",
                "-q",
                "origin",
                &format!("HEAD:refs/heads/feature/{n}"),
                &format!("HEAD:refs/pull/{n}/head"),
            ],
        );
        let head = git(&self.work, &["rev-parse", "HEAD"]);
        git(&self.work, &["checkout", "-q", "--detach", "origin/master"]);
        head
    }

    /// The open pull requests: (number, head), each with a passed `ci`.
    fn open(&self, prs: &[(u64, &str)]) {
        let list: Vec<Value> = prs
            .iter()
            .map(|(n, head)| {
                serde_json::json!({
                    "number": n, "title": format!("change {n}"), "author": {"login": "someone"},
                    "headRefName": format!("feature/{n}"), "headRefOid": head, "baseRefName": "master",
                    "isDraft": false, "labels": [], "createdAt": format!("2026-09-0{n}T00:00:00Z"),
                    "updatedAt": format!("2026-09-0{n}T00:00:00Z"), "body": "",
                    "statusCheckRollup": [{"__typename": "CheckRun", "name": "ci", "status": "COMPLETED",
                        "conclusion": "SUCCESS", "completedAt": "2026-09-01T00:05:00Z"}],
                    "reviewDecision": "", "latestReviews": [], "reviewRequests": [],
                    "autoMergeRequest": null, "isCrossRepository": false
                })
            })
            .collect();
        std::fs::write(
            self.state.join("prs.json"),
            serde_json::to_string(&list).unwrap(),
        )
        .unwrap();
    }

    fn set(&self, file: &str, text: &str) {
        std::fs::write(self.state.join(file), text).unwrap();
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.state.join("log")).unwrap_or_default()
    }

    /// `majordomus prs --repo <work> <args>`, with the scripted forge first on the PATH.
    fn prs(&self, args: &[&str]) -> (i32, String, String) {
        let path = format!(
            "{}:{}",
            self.bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = common::majordomus()
            .arg("prs")
            .arg("--repo")
            .arg(&self.work)
            .args(args)
            .env("PATH", path)
            .env("MAJORDOMUS_SHARE", common::dist_share())
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .expect("majordomus runs");
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn events(&self) -> Vec<Value> {
        let (code, out, err) = self.prs(&["events", "--format", "json"]);
        assert_eq!(code, 0, "events: {err}");
        serde_json::from_str::<Value>(&out)
            .expect("events as JSON")
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn last(&self, action: &str) -> Option<Value> {
        self.events()
            .into_iter()
            .rev()
            .find(|e| e["action"] == action)
    }
}

impl Forge {
    /// A no-op `scripts/derive` on master: a fixture with no derived files has nothing to
    /// regenerate, and the repair runs the derive of the tree it merged.
    fn derives(&self) {
        let dir = self.work.join("scripts");
        std::fs::create_dir_all(&dir).unwrap();
        let derive = dir.join("derive");
        std::fs::write(&derive, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&derive, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        git(&self.work, &["config", "user.email", "t@example.com"]);
        git(&self.work, &["config", "user.name", "t"]);
        git(&self.work, &["fetch", "-q", "origin"]);
        git(&self.work, &["checkout", "-q", "--detach", "origin/master"]);
        git(&self.work, &["add", "scripts/derive"]);
        git(&self.work, &["commit", "-q", "-m", "derive"]);
        git(&self.work, &["push", "-q", "origin", "HEAD:master"]);
    }

    /// Pull request `n` changes the authored a.txt, and master changes it too afterwards.
    fn authored_conflict(&self, n: u64) -> String {
        git(&self.work, &["fetch", "-q", "origin"]);
        git(
            &self.work,
            &[
                "checkout",
                "-q",
                "-B",
                &format!("feature/{n}"),
                "origin/master",
            ],
        );
        std::fs::write(self.work.join("a.txt"), "the branch's\n").unwrap();
        git(
            &self.work,
            &["commit", "-q", "-am", "the branch rewrites a.txt"],
        );
        git(
            &self.work,
            &[
                "push",
                "-q",
                "origin",
                &format!("HEAD:refs/heads/feature/{n}"),
                &format!("HEAD:refs/pull/{n}/head"),
            ],
        );
        let head = git(&self.work, &["rev-parse", "HEAD"]);
        git(&self.work, &["checkout", "-q", "--detach", "origin/master"]);
        std::fs::write(self.work.join("a.txt"), "master's\n").unwrap();
        git(
            &self.work,
            &["commit", "-q", "-am", "master rewrites a.txt"],
        );
        git(&self.work, &["push", "-q", "origin", "HEAD:master"]);
        git(&self.work, &["fetch", "-q", "origin"]);
        head
    }

    fn origin_ref(&self, name: &str) -> String {
        git(&self.origin, &["rev-parse", name])
    }
}

impl Forge {
    /// Pull request `n` behind master by one commit, as `branch` makes it, with its draft flag.
    fn set_draft(&self, n: u64) {
        let prs = std::fs::read_to_string(self.state.join("prs.json")).unwrap();
        let mut list: Vec<Value> = serde_json::from_str(&prs).unwrap();
        for pr in &mut list {
            if pr["number"] == n {
                pr["isDraft"] = Value::Bool(true);
            }
        }
        self.set("prs.json", &serde_json::to_string(&list).unwrap());
    }

    fn lane(&self, args: &[&str]) -> (i32, Value, String) {
        let mut all = vec!["repair", "--lane"];
        all.extend_from_slice(args);
        all.extend_from_slice(&["--format", "json"]);
        let (code, out, err) = self.prs(&all);
        let report = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}{err}"));
        (code, report, err)
    }

    fn state_file(&self, name: &str) -> String {
        std::fs::read_to_string(self.state.join(name)).unwrap_or_default()
    }
}

/// The lane's word on pull request `n`.
fn word(report: &Value, n: u64) -> String {
    report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["pr"] == n)
        .map(|e| e["action"].as_str().unwrap().to_string())
        .unwrap_or_else(|| panic!("#{n} is not in the report: {report}"))
}

/// #1, #2 and #3 behind master, clean but for what the regeneration settles; #4 conflicting
/// with master on the authored a.txt; #5 a draft, behind.
fn queue() -> (Forge, Vec<(u64, String)>) {
    let f = Forge::new();
    f.derives();
    let heads: Vec<(u64, String)> = [1, 2, 3].iter().map(|&n| (n, f.branch(n))).collect();
    let h5 = f.branch(5);
    let h4 = f.authored_conflict(4);
    let mut all = heads.clone();
    all.push((4, h4));
    all.push((5, h5));
    let open: Vec<(u64, &str)> = all.iter().map(|(n, h)| (*n, h.as_str())).collect();
    f.open(&open);
    f.set_draft(5);
    (f, all)
}

#[test]
fn the_dry_run_decides_every_pull_request_in_rank_order_and_moves_nothing() {
    let (f, _) = queue();
    assert_eq!(f.prs(&["refresh"]).0, 0);
    let before = f.log();
    let (code, report, err) = f.lane(&["--max", "2"]);
    assert_eq!(code, 0, "{report}{err}");
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["max"], 2);
    let repairs: Vec<String> = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_string())
        .filter(|a| a == "would_repair" || a == "deferred")
        .collect();
    assert_eq!(repairs, ["would_repair", "would_repair", "deferred"]);
    assert_eq!(word(&report, 4), "would_tell_owner");
    assert_eq!(word(&report, 5), "draft");
    // the text a person reads: one line each, and the tally
    let (code, out, err) = f.prs(&["repair", "--lane", "--max", "2"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("repair lane (dry run) against master"),
        "{out}"
    );
    assert!(out.contains("would tell #4 (feature/4)"), "{out}");
    assert!(out.contains("draft #5 (feature/5)"), "{out}");
    assert!(
        out.contains("0 repaired, 2 would repair, 1 deferred"),
        "{out}"
    );
    // without a bound the default is three
    let (_, report, _) = f.lane(&[]);
    assert_eq!(report["max"], 3);
    assert_eq!(f.log(), before, "a dry run asked the forge");
    assert!(git(&f.origin, &["for-each-ref", "refs/rescue"]).is_empty());
}

#[test]
fn applying_rescues_repairs_tells_and_says_nothing_twice() {
    let (f, heads) = queue();
    let (code, report, err) = f.lane(&["--max", "2", "--apply"]);
    assert_eq!(code, 0, "{report}{err}");
    assert_eq!(report["dry_run"], false);
    let repaired: Vec<&Value> = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "repaired")
        .collect();
    assert_eq!(repaired.len(), 2, "{report}");
    for e in &repaired {
        let n = e["pr"].as_u64().unwrap();
        let old = &heads.iter().find(|(m, _)| *m == n).unwrap().1;
        let rescue = e["rescue"].as_str().unwrap();
        assert_eq!(rescue, format!("refs/rescue/repair-lane/pr-{n}/{old}"));
        assert_eq!(&f.origin_ref(rescue), old, "the rescue is not the old head");
        let now = f.origin_ref(&format!("refs/heads/feature/{n}"));
        assert_eq!(e["head_after"], Value::from(now.clone()));
        git(&f.origin, &["merge-base", "--is-ancestor", old, &now]);
        git(&f.origin, &["merge-base", "--is-ancestor", "master", &now]);
    }
    // the authored conflict: labelled, and its owner told the path at this head
    assert_eq!(word(&report, 4), "owner_told");
    assert_eq!(
        f.state_file("labels-4").trim(),
        "labels[]=conflict:authored"
    );
    let told = f.state_file("comments-4");
    let h4 = &heads.iter().find(|(m, _)| *m == 4).unwrap().1;
    assert!(
        told.contains(&format!("<!-- majordomus-repair-lane head={h4} -->")),
        "{told}"
    );
    assert!(told.contains("- `a.txt`"), "{told}");
    // the draft was left alone
    let h5 = &heads.iter().find(|(m, _)| *m == 5).unwrap().1;
    assert_eq!(&f.origin_ref("refs/heads/feature/5"), h5);
    // the trail: each attempt names its rescue
    let attempts: Vec<Value> = f
        .events()
        .into_iter()
        .filter(|e| e["action"] == "repair_attempted")
        .collect();
    assert_eq!(attempts.len(), 2);
    assert!(attempts.iter().all(|e| e["detail"]
        .as_str()
        .unwrap()
        .contains("rescued at refs/rescue/")));
    // the forge serves the heads the lane pushed, as GitHub would
    let now: Vec<(u64, String)> = heads
        .iter()
        .map(|(n, _)| {
            let head = f.origin_ref(&format!("refs/heads/feature/{n}"));
            git(
                &f.origin,
                &["update-ref", &format!("refs/pull/{n}/head"), &head],
            );
            (*n, head)
        })
        .collect();
    let open: Vec<(u64, &str)> = now.iter().map(|(n, h)| (*n, h.as_str())).collect();
    f.open(&open);
    f.set_draft(5);
    // the next run takes the deferred one and tells nobody twice
    let (code, out, err) = f.prs(&["repair", "--lane", "--max", "2", "--apply"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("already told #4 (feature/4)"), "{out}");
    assert!(out.contains("1 repaired"), "{out}");
    assert_eq!(
        f.state_file("comments-4")
            .matches("majordomus-repair-lane head=")
            .count(),
        1
    );
    assert_eq!(f.state_file("labels-4").lines().count(), 1);
}

#[test]
fn a_rescue_origin_refuses_is_a_refused_act_and_nothing_is_pushed() {
    let (f, heads) = queue();
    // origin takes no rescue ref, as a forge whose token may not write refs/rescue would
    let hook = f.origin.join("hooks/pre-receive");
    std::fs::write(
        &hook,
        "#!/bin/sh\nwhile read -r _ _ ref; do case \"$ref\" in refs/rescue/*) echo 'refused' >&2; exit 1;; esac; done\nexit 0\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (code, report, err) = f.lane(&["--max", "1", "--apply"]);
    assert_eq!(code, 10, "a refused act is a finding: {report}{err}");
    let refused = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["action"] == "refused" && e["refusal"]["kind"] == "act_failed")
        .unwrap_or_else(|| panic!("{report}"));
    assert!(
        refused["refusal"]["reason"]
            .as_str()
            .unwrap()
            .contains("no rescue ref could be proven"),
        "{refused}"
    );
    for (n, old) in &heads {
        assert_eq!(
            &f.origin_ref(&format!("refs/heads/feature/{n}")),
            old,
            "#{n} was pushed"
        );
    }
    assert!(f.events().iter().all(|e| e["action"] != "repair_attempted"));
    let (code, out, _) = f.prs(&["repair", "--lane", "--max", "1", "--apply"]);
    assert_eq!(code, 10);
    assert!(out.contains("REFUSE #"), "{out}");
}

#[test]
fn an_owner_the_forge_will_not_let_the_lane_tell_is_reported() {
    let (f, _) = queue();
    f.set("tell-fails", "");
    let (code, report, err) = f.lane(&["--max", "0", "--apply"]);
    // the lane's refusal of an authored conflict is the owner's, not a failed act
    assert_eq!(code, 0, "{report}{err}");
    assert_eq!(word(&report, 4), "refused");
    let refused = f.last("repair_refused").expect("on the trail");
    assert!(
        refused["detail"]
            .as_str()
            .unwrap()
            .contains("its owner could not be told"),
        "{refused}"
    );
    assert!(f.state_file("comments-4").is_empty());
}

#[test]
fn a_lane_with_nothing_observed_a_stale_observation_or_no_forge_says_so_by_its_exit() {
    let (f, _) = queue();
    // nothing observed: no queue to walk, a finding
    let (code, out, err) = f.prs(&["repair", "--lane"]);
    assert_eq!(code, 10, "{out}{err}");
    // observed, and then master moved past the observation: said on standard error, exit 10
    assert_eq!(f.prs(&["refresh"]).0, 0);
    std::fs::write(f.work.join("later.txt"), "later\n").unwrap();
    git(&f.work, &["add", "later.txt"]);
    git(&f.work, &["commit", "-q", "-m", "later"]);
    git(&f.work, &["push", "-q", "origin", "HEAD:master"]);
    git(&f.work, &["fetch", "-q", "origin"]);
    let (code, out, err) = f.prs(&["repair", "--lane"]);
    assert_eq!(code, 10, "{out}{err}");
    assert!(err.starts_with("! "), "{err}");
    // the forge cannot be read: the act cannot be taken
    f.set("down", "");
    let (code, out, err) = f.prs(&["repair", "--lane", "--apply"]);
    assert_eq!(code, 12, "{out}{err}");
}
