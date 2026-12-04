//! `majordomus self update`: report or apply an upgrade to the published stable release.
//!
//! The command line of `self.update`, run through the one executor. The text rendering
//! prints the running and the stable version, the verdict and its reason, and under
//! `--apply` the version the launcher reports afterwards; the exit status is the
//! capability's own: 0 nothing to do or done, 10 refused or the installer failed, 12 not
//! answered.

use std::io::Write;

use serde_json::{json, Value};

use crate::app::App;
use crate::capability::{CapabilityError, CapabilityRegistry};
use crate::cli::{OutputFormat, SelfArgs, SelfCommand};
use crate::error::{Error, Result};

/// Run `majordomus self`.
pub fn run(args: SelfArgs) -> Result<u8> {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    run_to(args, &mut out)
}

/// [`run`], writing the report to `out`.
fn run_to(args: SelfArgs, out: &mut dyn Write) -> Result<u8> {
    let app = App::load(&args.repo)?;
    let ctx = &app.context;
    let SelfCommand::Update {
        check: _,
        apply,
        version,
        base_url,
        timeout,
        require_provenance,
    } = args.command;
    // what was asked, and nothing for what was not
    let input: serde_json::Map<String, Value> = [
        ("apply", json!(apply)),
        ("version", json!(version)),
        ("base_url", json!(base_url)),
        ("timeout_seconds", json!(timeout)),
        ("require_provenance", json!(require_provenance)),
    ]
    .into_iter()
    .filter(|(_, x)| !x.is_null())
    .map(|(k, x)| (k.to_string(), x))
    .collect();
    let v = ctx
        .execute(update_capability(&ctx.registry), Value::Object(input))
        .map_err(protocol)?;
    match args.format {
        OutputFormat::Json => writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&v).unwrap_or_default()
        ),
        OutputFormat::Text => write!(out, "{}", text(&v)),
    }
    .map_err(Error::Transport)?;
    Ok(u8::try_from(v["exit_code"].as_i64().unwrap_or(12)).unwrap_or(12))
}

/// The capability `majordomus self update` is the command line of: the one the registry
/// exposes there, else `self.update` by its id, which a registry without it refuses as not
/// found when it is executed.
fn update_capability(registry: &CapabilityRegistry) -> &str {
    registry
        .by_cli(&["self".to_string(), "update".to_string()])
        .map_or(SELF_UPDATE, |c| c.id.as_str())
}

/// The id of the capability `majordomus self update` runs.
const SELF_UPDATE: &str = "self.update";

/// A capability's refusal as the command line's error: its own words when it refused what
/// was asked, its description otherwise.
fn protocol(e: CapabilityError) -> Error {
    match e {
        CapabilityError::InvalidInput(reason) | CapabilityError::Refused(reason) => {
            Error::Protocol { reason }
        }
        other => Error::Protocol {
            reason: other.to_string(),
        },
    }
}

/// The report as a person reads it.
///
/// ```ignore
/// // exercised through the binary by test/cases/2720_self_update_wraps_the_installer.sh
/// ```
fn text(v: &Value) -> String {
    let s = |p: &str| {
        v.pointer(p)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let mut lines = vec![
        format!("running      v{}", s("/running")),
        format!(
            "stable       {}",
            v["stable"]
                .as_str()
                .map_or("unread".to_string(), |x| format!("v{x}"))
        ),
        format!("metadata     {}", s("/metadata_url")),
        format!(
            "verdict      {}  {}",
            s("/decision/verdict"),
            s("/decision/reason")
        ),
        format!(
            "applies      {}",
            if v["applies"] == json!(true) {
                "yes"
            } else {
                "no"
            }
        ),
    ];
    if let Some(why) = v["not_installed"].as_str() {
        lines.push(format!("installation none: {why}"));
    } else if let Some(at) = v.get("installation").filter(|x| !x.is_null()) {
        lines.push(format!(
            "installation {} (launchers in {})",
            at["prefix"].as_str().unwrap_or("?"),
            at["install_dir"].as_str().unwrap_or("?")
        ));
    }
    if let Some(a) = v.get("applied").filter(|x| !x.is_null()) {
        let argv: Vec<&str> = a["argv"]
            .as_array()
            .map(|x| x.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        lines.push(format!("ran          {}", argv.join(" ")));
        lines.push(format!(
            "installer    exit {}",
            a["status"]
                .as_i64()
                .map_or("by signal".into(), |c| c.to_string())
        ));
        lines.push(format!(
            "installed    {}",
            a["installed"]
                .as_str()
                .map_or("nothing read back".to_string(), |x| format!("v{x}"))
        ));
        if let Some(verified) = a["verified"].as_str() {
            lines.push(format!("verified     {verified}"));
        }
        if a["status"].as_i64() == Some(0)
            && crate::release::self_update::checksum_only(a["verified"].as_str())
        {
            lines.push(
                "warning      installed on the checksum alone: provenance was not verified; \
                 --require-provenance refuses instead (I4728)"
                    .into(),
            );
        }
        if a["provenance_refused"] == json!(true) {
            lines.push(
                "refused      the archive's provenance could not be verified, and provenance \
                 was required: nothing was installed (I4728)"
                    .into(),
            );
        }
        if a["status"].as_i64() != Some(0) {
            for l in a["output"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                lines.push(format!("  {l}"));
            }
        }
    }
    if let Some(f) = v.get("firewall").filter(|x| !x.is_null()) {
        lines.push(format!(
            "firewall     {}: {}",
            f["state"].as_str().unwrap_or("?"),
            f["detail"].as_str().unwrap_or("")
        ));
        if f["state"] == json!("needs_person") {
            for c in f["commands"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                lines.push(format!("  {c}"));
            }
        }
    }
    if let Some(f) = v.get("follower").filter(|x| !x.is_null()) {
        if f["enabled"] == json!(true) {
            let m = &f["mode"];
            lines.push(format!(
                "follower     {} every {}s, dirty checkout {} ({})",
                m["follow"].as_str().unwrap_or("?"),
                m["interval_seconds"].as_u64().unwrap_or_default(),
                if m["dirty_consent"] == json!(true) {
                    "applied over"
                } else {
                    "defers"
                },
                m["source"].as_str().unwrap_or("")
            ));
        } else {
            lines.push(format!(
                "follower     off: {}",
                f["why_not"].as_str().unwrap_or("")
            ));
        }
        if let Some(last) = f.get("last").filter(|x| !x.is_null()) {
            lines.push(format!(
                "last round   {}  {}",
                last["step"].as_str().unwrap_or("?"),
                last["reason"].as_str().unwrap_or("")
            ));
            if let Some(h) = last["handover"].as_str() {
                lines.push(format!("handover     {h}"));
            }
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upgrade_the_firewall_no_longer_admits_names_the_commands_that_admit_it() {
        let v = json!({
            "running": "1.4.0", "stable": "1.5.0", "metadata_url": "http://x/releases/latest.json",
            "decision": {"verdict": "upgrade", "reason": "newer"}, "applies": true,
            "applied": {"argv": ["sh", "install.sh"], "status": 0, "output": [], "installed": "1.5.0"},
            "firewall": {"state": "needs_person", "detail": "not admitted",
                "commands": ["sudo /usr/libexec/ApplicationFirewall/socketfilterfw --add /p/versions/1.5.0/libexec/majordomus-cli"]},
            "exit_code": 0
        });
        let t = text(&v);
        assert!(t.contains("firewall     needs_person: not admitted"), "{t}");
        assert!(
            t.contains("  sudo /usr/libexec/ApplicationFirewall/socketfilterfw --add /p/versions/1.5.0/libexec/majordomus-cli"),
            "{t}"
        );
        let mut done = v.clone();
        done["firewall"] =
            json!({"state": "readmitted", "detail": "admitted", "commands": ["sudo -n x"]});
        let t = text(&done);
        assert!(
            t.contains("firewall     readmitted: admitted") && !t.contains("sudo -n x"),
            "{t}"
        );
    }

    #[test]
    fn an_applied_upgrade_names_what_ran_and_what_it_reads_back() {
        let v = json!({
            "running": "0.9.0", "stable": "1.0.0", "metadata_url": "http://x/releases/latest.json",
            "decision": {"verdict": "upgrade", "reason": "newer"}, "applies": true,
            "installation": {"prefix": "/p", "install_dir": "/b", "tree": "/p/versions/0.9.0", "version": "0.9.0"},
            "applied": {"argv": ["sh", "install.sh", "--version", "v1.0.0"], "status": 0, "output": [], "installed": "1.0.0"},
            "exit_code": 0
        });
        let t = text(&v);
        assert!(t.contains("running      v0.9.0"), "{t}");
        assert!(t.contains("verdict      upgrade"), "{t}");
        assert!(
            t.contains("ran          sh install.sh --version v1.0.0"),
            "{t}"
        );
        assert!(t.contains("installed    v1.0.0"), "{t}");
        assert!(
            !t.contains("warning"),
            "no verification report, no warning: {t}"
        );

        // a person's update on the checksum alone installs and says so
        let mut checksum = v.clone();
        checksum["applied"]["verified"] = json!("checksum only — provenance not verified: no gh");
        let t = text(&checksum);
        assert!(t.contains("verified     checksum only"), "{t}");
        assert!(
            t.contains("warning      installed on the checksum alone"),
            "{t}"
        );
        // a run that required provenance and did not get it says why nothing was installed
        let mut refused = v.clone();
        refused["applied"] = json!({"argv": ["sh"], "status": 1, "provenance_refused": true,
            "output": ["the archive's provenance could not be verified"]});
        let t = text(&refused);
        assert!(t.contains("refused      the archive's provenance"), "{t}");
        assert!(!t.contains("warning"), "{t}");
    }

    #[test]
    fn the_follower_is_reported_with_its_mode_and_its_last_round() {
        let v = json!({
            "running": "1.2.0", "stable": "1.3.0", "metadata_url": "x",
            "decision": {"verdict": "upgrade", "reason": "newer"}, "applies": true,
            "follower": {"enabled": true,
                "mode": {"follow": "stable", "interval_seconds": 300, "dirty_consent": false,
                         "source": "the mesh declaration"},
                "last": {"checked_at_unix": 1, "running": "1.2.0", "step": "hold",
                         "reason": "the checkout has uncommitted changes"}},
            "exit_code": 0
        });
        let t = text(&v);
        assert!(
            t.contains("follower     stable every 300s, dirty checkout defers"),
            "{t}"
        );
        assert!(
            t.contains("last round   hold  the checkout has uncommitted changes"),
            "{t}"
        );
        let off = json!({"running": "1.2.0", "decision": {}, "follower": {"enabled": false,
            "why_not": "the mesh declaration is disabled"}});
        assert!(text(&off).contains("follower     off: the mesh declaration is disabled"));
    }

    #[test]
    fn a_follower_that_consents_and_handed_over_says_both() {
        let v = json!({"running": "1.2.0", "decision": {}, "follower": {"enabled": true,
            "mode": {"follow": "stable", "interval_seconds": 60, "dirty_consent": true,
                     "source": "MAJORDOMUS_SELF_UPDATE=follow-dirty"},
            "last": {"step": "apply", "reason": "installed", "handover": "serve ensure: ready"}}});
        let t = text(&v);
        assert!(
            t.contains("follower     stable every 60s, dirty checkout applied over"),
            "{t}"
        );
        assert!(t.contains("handover     serve ensure: ready"), "{t}");
    }

    /// A writer that refuses every byte, as a closed standard output does.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "closed",
            ))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn args(repo: &std::path::Path, format: OutputFormat, base_url: Option<&str>) -> SelfArgs {
        SelfArgs {
            repo: crate::cli::RepoArgs {
                repo: Some(repo.to_path_buf()),
                discovery: crate::cli::DiscoveryMode::Filesystem,
                share: Some(crate::synthetic::crate_share()),
                ..crate::cli::RepoArgs::default()
            },
            command: SelfCommand::Update {
                check: true,
                apply: false,
                version: None,
                base_url: base_url.map(str::to_string),
                timeout: Some(2),
                require_provenance: false,
            },
            format,
        }
    }

    /// The command line end to end in this process: the report in either shape with the
    /// capability's exit status, a refused input and an unwritable output as errors, and a
    /// repository that is not there as one too. The base is a port nothing listens on, so
    /// nothing reads the network.
    #[test]
    fn the_command_reports_in_either_shape_and_says_what_it_could_not_do() {
        let repo = crate::synthetic::SyntheticRepository::small().unwrap();
        let nobody = Some("https://127.0.0.1:9");
        let mut json_out = Vec::new();
        let code = run_to(args(repo.root(), OutputFormat::Json, nobody), &mut json_out).unwrap();
        let v: Value = serde_json::from_slice(&json_out).unwrap();
        assert_eq!(i64::from(code), v["exit_code"].as_i64().unwrap(), "{v}");
        // the process's own standard output answers the same
        assert_eq!(
            run(args(repo.root(), OutputFormat::Json, nobody)).unwrap(),
            code
        );
        let mut text_out = Vec::new();
        run_to(args(repo.root(), OutputFormat::Text, nobody), &mut text_out).unwrap();
        assert!(
            String::from_utf8_lossy(&text_out).contains("running"),
            "{}",
            String::from_utf8_lossy(&text_out)
        );
        let unwritable = run_to(args(repo.root(), OutputFormat::Text, nobody), &mut Closed);
        assert!(
            matches!(unwritable, Err(Error::Transport(_))),
            "{unwritable:?}"
        );
        // plain http without the installer's switch is refused before anything is read
        let refused = run_to(
            args(repo.root(), OutputFormat::Json, Some("http://127.0.0.1:9")),
            &mut Vec::new(),
        );
        assert!(
            matches!(refused, Err(Error::Protocol { .. })),
            "{refused:?}"
        );
        // a directory no repository is discovered from
        let nowhere = tempfile::tempdir().unwrap();
        let gone = run_to(
            args(&nowhere.path().join("nothing"), OutputFormat::Json, nobody),
            &mut Vec::new(),
        );
        assert!(gone.is_err());
    }

    #[test]
    fn a_registry_without_the_command_and_every_refusal_are_named() {
        let empty = CapabilityRegistry::builder().build().unwrap();
        assert_eq!(update_capability(&empty), SELF_UPDATE);
        let full = CapabilityRegistry::builder()
            .with_builtin(crate::capability::builtin::all())
            .build()
            .unwrap();
        assert_eq!(update_capability(&full), SELF_UPDATE);
        for e in [
            CapabilityError::InvalidInput("bad base".into()),
            CapabilityError::Refused("bad base".into()),
        ] {
            assert!(matches!(protocol(e), Error::Protocol { reason } if reason == "bad base"));
        }
        let other = protocol(CapabilityError::Internal("broke".into()));
        assert!(matches!(other, Error::Protocol { reason } if reason == "internal: broke"));
    }
}
