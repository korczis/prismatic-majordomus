//! One collection of every source `mesh top` reads, gathered at once on threads of their
//! own, each through the bounded process runner ([`crate::process::run_bounded`]) with its
//! argument vector — never a shell string — and a time bound, in the repository it watches.
//!
//! The sources: the installed release (`mesh peers`, `nodes`, `status`, `state`, `monitor`,
//! `blackboard`), run without `MAJORDOMUS_SHARE` so that a checkout's environment never
//! points it at another share; `gh` for pull requests, runs, master and the last release
//! (the local `origin/master` is only as fresh as somebody's last fetch, and a monitor moves
//! no ref); `git` for master's merges and the worktrees; `tailscale status`; this machine's
//! counters (`/proc`, or `sysctl` and `memory_pressure` on macOS, and the repository's
//! file system); and a batch-mode `ssh` probe of every online machine of the mesh and every
//! one `MESHMON_SSH` names. A source that cannot answer answers `None`, and the probe of a
//! machine that cannot be read says why.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::model::{Collection, GitFacts, HostStats, Probe, TailnetNode};
use super::store::{now, Store};

/// The probe a machine runs over ssh: cores, the one-minute load, total and used MiB, `df`'s
/// line for the data volume and the seconds since boot, on Linux and on macOS. It is the one
/// argument ssh hands the remote shell; nothing local interprets it.
pub const PROBE: &str = "if [ -r /proc/loadavg ]; then nproc; cut -d' ' -f1 /proc/loadavg; \
free -m | awk '/Mem:/{print $2, $3}'; df -k / | tail -1; cut -d' ' -f1 /proc/uptime; \
else sysctl -n hw.ncpu; sysctl -n vm.loadavg | awk '{print $2}'; \
t=$(($(sysctl -n hw.memsize)/1048576)); \
f=$(memory_pressure 2>/dev/null | awk '/free percentage/{print $5}' | tr -d %); \
echo $t $((t*(100-${f:-0})/100)); df -k /System/Volumes/Data 2>/dev/null | tail -1; \
echo $(($(date +%s)-$(sysctl -n kern.boottime | sed 's/.*sec = \\([0-9]*\\).*/\\1/'))); fi";

/// Where and how `mesh top` collects, read from the `MESHMON_*` environment.
#[derive(Debug, Clone)]
pub struct Config {
    /// The repository watched (`MESHMON_REPO`).
    pub repo: PathBuf,
    /// The majordomus that answers the mesh reads (`MESHMON_MAJORDOMUS`, else the installed
    /// release in `~/.local/bin`, else the one on `PATH`).
    pub majordomus: String,
    /// Machines probed whether the mesh names them online or not (`MESHMON_SSH`).
    pub ssh_hosts: Vec<String>,
    /// A recorded collection drawn instead of a new one (`MESHMON_REPLAY`).
    pub replay: Option<PathBuf>,
    /// Where this machine's counters are read on Linux (`MESHMON_PROC`, else `/proc`).
    pub proc_dir: PathBuf,
    /// Long machine names shown short (`MESHMON_ALIASES=long=short,other=o`).
    pub aliases: BTreeMap<String, String>,
    /// `PATH` with the usual homes of the tools added last, for a launcher that starts this
    /// with a bare one.
    pub path: OsString,
    /// Where history and the change log are kept.
    pub store: Store,
}

impl Config {
    /// The configuration `env` describes, watching `repo` unless `MESHMON_REPO` names
    /// another.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>, repo: &Path) -> Config {
        let set = |k: &str| env(k).filter(|v| !v.is_empty());
        let home = set("HOME").map(PathBuf::from);
        let installed = home.as_ref().map(|h| h.join(".local/bin/majordomus"));
        let majordomus = set("MESHMON_MAJORDOMUS").unwrap_or_else(|| {
            installed
                .filter(|p| is_executable(p))
                .map_or_else(|| "majordomus".into(), |p| p.display().to_string())
        });
        let mut path: Vec<PathBuf> =
            std::env::split_paths(&set("PATH").unwrap_or_default()).collect();
        if let Some(h) = &home {
            path.push(h.join(".local/bin"));
        }
        for extra in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/Applications/Tailscale.app/Contents/MacOS",
        ] {
            path.push(PathBuf::from(extra));
        }
        Config {
            repo: set("MESHMON_REPO").map_or_else(|| repo.to_path_buf(), PathBuf::from),
            majordomus,
            ssh_hosts: set("MESHMON_SSH")
                .unwrap_or_default()
                .split(',')
                .filter(|h| !h.is_empty())
                .map(str::to_string)
                .collect(),
            replay: set("MESHMON_REPLAY").map(PathBuf::from),
            proc_dir: set("MESHMON_PROC").map_or_else(|| PathBuf::from("/proc"), PathBuf::from),
            aliases: set("MESHMON_ALIASES")
                .unwrap_or_default()
                .split(',')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            path: std::env::join_paths(path).unwrap_or_default(),
            store: Store::from_env(env),
        }
    }

    /// Run `argv` in the repository within `limit`: what it printed, or why it did not run.
    pub fn run(&self, argv: &[&str], limit: Duration) -> Result<(String, String), String> {
        let mut cmd = Command::new(argv[0]);
        cmd.args(&argv[1..])
            .current_dir(&self.repo)
            .env("PATH", &self.path)
            .env_remove("MAJORDOMUS_SHARE");
        let out = crate::process::run_bounded(&mut cmd, limit, Duration::from_millis(20))
            .map_err(|e| format!("{}: {e}", argv[0]))?;
        if out.status.is_none() {
            return Err("timeout".into());
        }
        Ok((
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ))
    }

    /// What `argv` printed, or nothing.
    fn out(&self, argv: &[&str], secs: u64) -> String {
        self.run(argv, Duration::from_secs(secs))
            .map(|(o, _)| o)
            .unwrap_or_default()
    }

    /// What `argv` printed as JSON, or `None` when it printed something else.
    fn json(&self, argv: &[&str], secs: u64) -> Option<Value> {
        serde_json::from_str(&self.out(argv, secs)).ok()
    }

    fn mj(&self, args: &[&str], secs: u64) -> Option<Value> {
        let mut argv = vec![self.majordomus.as_str()];
        argv.extend_from_slice(args);
        self.json(&argv, secs)
    }
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// One collection: a recorded one when `MESHMON_REPLAY` names it, else every source now.
pub fn collect(cfg: &Config) -> Result<Collection, String> {
    if let Some(path) = &cfg.replay {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        return serde_json::from_str(&text)
            .map_err(|e| format!("cannot read {}: {e}", path.display()));
    }
    let t0 = Instant::now();
    let mut c = Collection {
        hostname: hostname(),
        ..Collection::default()
    };
    std::thread::scope(|s| {
        let peers = s.spawn(|| cfg.mj(&["mesh", "peers", "--format", "json"], 40));
        let nodes = s.spawn(|| cfg.mj(&["mesh", "nodes", "--format", "json"], 40));
        let status = s.spawn(|| cfg.mj(&["mesh", "status", "--format", "json"], 40));
        let state = s.spawn(|| cfg.mj(&["mesh", "state", "--format", "json"], 40));
        let monitor = s.spawn(|| {
            cfg.mj(
                &[
                    "monitor", "--since", "60m", "--limit", "80", "--format", "json",
                ],
                60,
            )
        });
        let blackboard = s.spawn(|| cfg.mj(&["blackboard", "--format", "json"], 60));
        let prs = s.spawn(|| {
            cfg.json(
                &[
                    "gh",
                    "pr",
                    "list",
                    "--state",
                    "open",
                    "--limit",
                    "400",
                    "--json",
                    "number,title,mergeStateStatus,isDraft,headRefName,updatedAt",
                ],
                40,
            )
        });
        let runs = s.spawn(|| {
            cfg.json(
                &[
                    "gh",
                    "run",
                    "list",
                    "--limit",
                    "60",
                    "--json",
                    "status,conclusion,name,headBranch,createdAt,databaseId,event",
                ],
                40,
            )
        });
        let queued = s.spawn(|| {
            cfg.json(
                &[
                    "gh",
                    "run",
                    "list",
                    "--status",
                    "queued",
                    "--limit",
                    "100",
                    "--json",
                    "name,headBranch,createdAt,databaseId",
                ],
                40,
            )
        });
        let merges = s.spawn(|| merges(cfg));
        let tailnet = s.spawn(|| tailnet(&cfg.out(&["tailscale", "status"], 8)));
        let local = s.spawn(|| local_stats(cfg));
        let git = s.spawn(|| git_facts(cfg));
        let probes = s.spawn(|| probe_all(cfg, &cfg.ssh_hosts));
        c.peers = peers.join().ok().flatten();
        c.nodes = nodes.join().ok().flatten();
        c.status = status.join().ok().flatten();
        c.state = state.join().ok().flatten();
        c.monitor = monitor.join().ok().flatten();
        c.blackboard = blackboard.join().ok().flatten();
        c.prs = prs.join().ok().flatten();
        c.runs = runs.join().ok().flatten();
        c.queued = queued.join().ok().flatten();
        c.merges = merges.join().unwrap_or_default();
        c.tailnet = tailnet.join().unwrap_or_default();
        c.local = local.join().ok();
        c.git = git.join().ok().flatten();
        c.probes = probes.join().unwrap_or_default();
    });
    c.coordination = cfg.store.coordination();
    // every online machine of the mesh is probed, not only the ones MESHMON_SSH names
    let more: Vec<String> = mesh_hosts(&c)
        .into_iter()
        .filter(|h| !c.probes.contains_key(h))
        .collect();
    c.probes.extend(probe_all(cfg, &more));
    c.elapsed = t0.elapsed().as_secs_f64();
    c.at = Some(now());
    Ok(c)
}

/// Probe each of `hosts` at once.
fn probe_all(cfg: &Config, hosts: &[String]) -> BTreeMap<String, Probe> {
    std::thread::scope(|s| {
        let handles: Vec<_> = hosts
            .iter()
            .map(|h| (h.clone(), s.spawn(move || probe(cfg, h))))
            .collect();
        handles
            .into_iter()
            .map(|(h, j)| (h, j.join().unwrap_or_default()))
            .collect()
    })
}

/// This machine's short host name, lower case.
pub fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: gethostname writes at most the given length into the buffer, which it owns.
    let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
    let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    let name = if ok {
        String::from_utf8_lossy(&buf[..end]).into_owned()
    } else {
        String::new()
    };
    name.split('.').next().unwrap_or("").to_lowercase()
}

/// A machine's counters over batch-mode ssh, or why there are none.
pub fn probe(cfg: &Config, host: &str) -> Probe {
    let argv = [
        "ssh",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=4",
        host,
        PROBE,
    ];
    match cfg.run(&argv, Duration::from_secs(12)) {
        Err(e) if e == "timeout" => Probe {
            stats: None,
            err: Some("timeout".into()),
        },
        Err(_) => Probe {
            stats: None,
            err: Some("ssh failed".into()),
        },
        Ok((out, err)) => parse_probe(&out, &err),
    }
}

/// The probe's answer, or why it is not one.
pub fn parse_probe(out: &str, err: &str) -> Probe {
    let lines: Vec<&str> = out.trim().lines().collect();
    if lines.len() < 5 {
        let why = if err.contains("Host key verification") {
            "host key unknown"
        } else if err.contains("Permission denied") {
            "key refused"
        } else if err.contains("timed out") {
            "timeout"
        } else {
            "unreachable"
        };
        return Probe {
            stats: None,
            err: Some(why.into()),
        };
    }
    let parsed = (|| {
        let first = |l: &str| l.split_whitespace().next().map(str::to_string);
        let (tot, used) = lines[2].split_once(' ')?;
        let (tot, used): (f64, f64) = (tot.trim().parse().ok()?, used.trim().parse().ok()?);
        Some(HostStats {
            ncpu: Some(lines[0].trim().parse().ok()?),
            load: Some(first(lines[1])?.parse().ok()?),
            mem_used_pct: Some((100.0 * used / tot.max(1.0)).round()),
            disk_free_g: Some(
                lines[3].split_whitespace().nth(3)?.parse::<f64>().ok()? / 1_048_576.0,
            ),
            up_s: Some(first(lines[4])?.parse().ok()?),
            via: "ssh".into(),
        })
    })();
    match parsed {
        Some(stats) => Probe {
            stats: Some(stats),
            err: None,
        },
        None => Probe {
            stats: None,
            err: Some("unreadable answer".into()),
        },
    }
}

/// `tailscale status`: each address to its machine's name and whether it is online, the LAN
/// address of a direct peer included.
pub fn tailnet(out: &str) -> BTreeMap<String, TailnetNode> {
    let mut m = BTreeMap::new();
    for line in out.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 4 || !f[0].starts_with("100.") {
            continue;
        }
        let node = TailnetNode {
            name: f[1].to_string(),
            online: !line.contains("offline"),
        };
        if let Some(rest) = line.split("direct ").nth(1) {
            if let Some((ip, _)) = rest.split_once(':') {
                if ip.split('.').count() == 4 && ip.split('.').all(|p| p.parse::<u8>().is_ok()) {
                    m.insert(ip.to_string(), node.clone());
                }
            }
        }
        m.insert(f[0].to_string(), node);
    }
    m
}

/// The tailnet names of the mesh's machines that the tailnet sees online, this one left out.
pub fn mesh_hosts(c: &Collection) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let machines = c
        .peers
        .as_ref()
        .and_then(|p| p.get("machines"))
        .and_then(Value::as_array);
    let local = machines
        .into_iter()
        .flatten()
        .find(|m| m.get("local") == Some(&Value::Bool(true)))
        .and_then(|m| m.get("node"));
    let nodes = c
        .nodes
        .as_ref()
        .and_then(|n| n.get("nodes"))
        .and_then(Value::as_array);
    for n in nodes.into_iter().flatten() {
        if local.is_some() && n.get("node_id") == local {
            continue; // this machine is read here, not over ssh
        }
        for e in n
            .get("endpoints")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let ip = e.as_str().unwrap_or("");
            let ip = ip.rsplit_once(':').map_or(ip, |(h, _)| h);
            if let Some(t) = c.tailnet.get(ip) {
                if t.online && !ip.starts_with("127.") && t.name != c.hostname {
                    out.push(t.name.clone());
                }
            }
        }
    }
    crate::order::canonical_strings(&mut out);
    out.dedup();
    out
}

/// Commit times of master's first-parent history over the last seven days.
fn merges(cfg: &Config) -> Vec<u64> {
    let repo = cfg.repo.display().to_string();
    cfg.out(
        &[
            "git",
            "-C",
            &repo,
            "log",
            "origin/master",
            "--first-parent",
            "--since=7 days ago",
            "--format=%ct",
        ],
        40,
    )
    .split_whitespace()
    .filter_map(|x| x.parse().ok())
    .collect()
}

/// master's head and the last release, from GitHub, else from the local `origin/master`.
fn git_facts(cfg: &Config) -> Option<GitFacts> {
    let worktrees = cfg.out(&["git", "worktree", "list"], 40).lines().count() as u64;
    if let Some(g) = github_facts(cfg) {
        return Some(GitFacts { worktrees, ..g });
    }
    let head = cfg.out(
        &["git", "log", "-1", "--format=%h|%ct|%s", "origin/master"],
        40,
    );
    let mut f = head.trim().splitn(3, '|');
    let (sha, at, subject) = (f.next()?, f.next()?, f.next()?);
    let tag = cfg.out(
        &["git", "describe", "--tags", "--abbrev=0", "origin/master"],
        40,
    );
    let tag = tag.trim().to_string();
    let since = if tag.is_empty() {
        None
    } else {
        let range = format!("{tag}..origin/master");
        cfg.out(&["git", "rev-list", "--count", &range], 40)
            .trim()
            .parse()
            .ok()
    };
    Some(GitFacts {
        sha: sha.to_string(),
        at: at.parse().ok()?,
        subject: subject.to_string(),
        tag,
        since_tag: since,
        worktrees,
        via: "git".into(),
    })
}

/// master's head and the last release from GitHub.
fn github_facts(cfg: &Config) -> Option<GitFacts> {
    let head = cfg.json(
        &[
            "gh",
            "api",
            "repos/{owner}/{repo}/commits/master",
            "--jq",
            "{sha: .sha[0:11], at: .commit.committer.date, \
             subject: (.commit.message | split(\"\\n\")[0])}",
        ],
        20,
    )?;
    let sha = head
        .get("sha")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let at = crate::peers::parse_rfc3339(head.get("at").and_then(Value::as_str)?)?;
    let tag = cfg
        .run(
            &[
                "gh",
                "api",
                "repos/{owner}/{repo}/releases/latest",
                "--jq",
                ".tag_name",
            ],
            Duration::from_secs(20),
        )
        .map(|(o, _)| o.trim().to_string())
        .unwrap_or_default();
    let since = if tag.is_empty() {
        None
    } else {
        let compare = format!("repos/{{owner}}/{{repo}}/compare/{tag}...master");
        cfg.out(&["gh", "api", &compare, "--jq", ".ahead_by"], 20)
            .trim()
            .parse()
            .ok()
    };
    Some(GitFacts {
        sha: sha.to_string(),
        at,
        subject: head
            .get("subject")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        tag,
        since_tag: since,
        worktrees: 0,
        via: "github".into(),
    })
}

/// Load, cores, memory, free disk and uptime of this machine, on Linux or macOS.
fn local_stats(cfg: &Config) -> HostStats {
    let mut load = [0f64; 3];
    // SAFETY: getloadavg writes at most the given count of doubles into the array it owns.
    let got = unsafe { libc::getloadavg(load.as_mut_ptr(), 3) };
    let mut st = HostStats {
        load: (got > 0).then_some(load[0]),
        ncpu: std::thread::available_parallelism()
            .ok()
            .map(|n| n.get() as u64),
        disk_free_g: disk_free_g(&cfg.repo),
        via: "local".into(),
        ..HostStats::default()
    };
    if let Ok(meminfo) = std::fs::read_to_string(cfg.proc_dir.join("meminfo")) {
        let kv = |k: &str| -> Option<f64> {
            let line = meminfo.lines().find(|l| l.starts_with(&format!("{k}:")))?;
            line.split_whitespace().nth(1)?.parse().ok()
        };
        if let (Some(avail), Some(total)) = (kv("MemAvailable"), kv("MemTotal")) {
            st.mem_used_pct = Some((100.0 - 100.0 * avail / total.max(1.0)).round());
        }
        st.up_s = std::fs::read_to_string(cfg.proc_dir.join("uptime"))
            .ok()
            .and_then(|u| u.split_whitespace().next()?.parse().ok());
    } else {
        let pressure = cfg.out(&["memory_pressure"], 10);
        st.mem_used_pct = pressure
            .split("free percentage: ")
            .nth(1)
            .and_then(|r| r.split('%').next()?.trim().parse::<f64>().ok())
            .map(|free| 100.0 - free);
        let boot = cfg.out(&["sysctl", "-n", "kern.boottime"], 10);
        st.up_s = boot
            .split("sec = ")
            .nth(1)
            .and_then(|r| {
                r.split(|c: char| !c.is_ascii_digit())
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .map(|b| now().saturating_sub(b) as f64);
    }
    st
}

/// Free space for an unprivileged user on the file system holding `path`, in GiB.
fn disk_free_g(path: &Path) -> Option<f64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: statvfs reads the NUL-terminated path and writes the struct this frame owns.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some(s.f_bavail as f64 * s.f_frsize as f64 / 1_073_741_824.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_answer_is_counters_or_why_there_are_none() {
        let ok = parse_probe(
            "8\n25.00 8.00\n16000 15000\n/dev/sda1 100 50 5242880 1% /\n100.5 7\n",
            "",
        );
        let s = ok.stats.unwrap();
        assert_eq!(
            (s.ncpu, s.load, s.mem_used_pct),
            (Some(8), Some(25.0), Some(94.0))
        );
        assert_eq!((s.disk_free_g, s.up_s), (Some(5.0), Some(100.5)));
        let why = |err: &str| parse_probe("", err).err.unwrap();
        assert_eq!(why("Host key verification failed."), "host key unknown");
        assert_eq!(why("Permission denied (publickey)."), "key refused");
        assert_eq!(
            why("ssh: connect to host x: Connection timed out"),
            "timeout"
        );
        assert_eq!(why(""), "unreachable");
        assert_eq!(
            parse_probe("x\ny\nz\nw\nv\n", "").err.as_deref(),
            Some("unreadable answer")
        );
    }

    #[test]
    fn the_tailnet_names_every_address_and_whether_it_is_online() {
        let t = tailnet(
            "100.64.0.1 alpha u@ macOS -\n\
             100.64.0.2 bravo u@ linux active; direct 192.168.1.2:41641, tx 1\n\
             100.64.0.9 foxtrot u@ iOS offline\n\
             # Health check:\n10.0.0.1 x y z\n",
        );
        assert_eq!(t.len(), 4);
        assert!(t["100.64.0.1"].online);
        assert_eq!(t["192.168.1.2"].name, "bravo");
        assert!(!t["100.64.0.9"].online);
    }

    #[test]
    fn the_environment_configures_every_source() {
        let pairs = [
            ("HOME", "/nohome"),
            ("PATH", "/bin"),
            ("MESHMON_SSH", "a,,b"),
            ("MESHMON_ALIASES", "long=l,bad"),
            ("MESHMON_PROC", "/p"),
            ("MESHMON_REPLAY", "/r.json"),
        ];
        let env = |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        };
        let cfg = Config::from_env(&env, Path::new("/repo"));
        assert_eq!(cfg.repo, Path::new("/repo"));
        assert_eq!(
            cfg.majordomus, "majordomus",
            "no installed release: the one on PATH"
        );
        assert_eq!(cfg.ssh_hosts, ["a", "b"]);
        assert_eq!(cfg.aliases.get("long").map(String::as_str), Some("l"));
        assert_eq!(cfg.proc_dir, Path::new("/p"));
        assert_eq!(cfg.replay.as_deref(), Some(Path::new("/r.json")));
        let path = cfg.path.to_string_lossy().into_owned();
        assert!(path.starts_with("/bin:/nohome/.local/bin:"), "{path}");
        assert!(!hostname().contains('.'));
        assert!(disk_free_g(Path::new("/")).is_some());
        assert!(disk_free_g(Path::new("/no/such/dir")).is_none());
        assert!(disk_free_g(Path::new("a\0b")).is_none());
    }
}
