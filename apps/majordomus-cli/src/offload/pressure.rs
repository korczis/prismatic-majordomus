//! Host pressure: what a host's cores, load, memory, swap and held lock say about whether it
//! may take new work, judged against the limits `.ai/repo/offload/derive.yaml` declares
//! (I5134, ADR 0253).
//!
//! One measurement and one judge serve three moments: the choice of a host before a derive
//! is queued ([`super::host::choose`]), the last look after the wait and before the derive
//! starts, and the watch that keeps measuring the host while the derive runs
//! ([`Watch`]). A reading that passes at admission and fails later is therefore seen, and a
//! derive that keeps a host over its limits yields instead of running on.
//!
//! The measurement is [`PROBE`], a POSIX shell fragment that prints one `key value` line per
//! figure on Linux (`/proc`) and macOS (`sysctl`, `vm_stat`); a figure a host cannot give is
//! left out, and a missing figure is never a breach on its own: the limit it feeds is
//! reported as unmeasured.
//!
//! lundra on 2026-12-10 is the case the limits were set against: load 50 on 8 cores (6.3 per
//! core, over 3.0) and swap 15.5 of 17.9 GiB (86 %, over 80 %) are two breaches, each named
//! with its figure, so the host takes no new derive and a derive running there yields.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The limits a host must stay within to take new work. Every field has a default, so a
/// declaration that names none still guards; a host may override any of them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, default)]
pub struct Limits {
    /// The 1-minute load average per core above which a host is pressured (default 3.0).
    pub max_load_per_core: f64,
    /// The share of swap in use, in percent, above which a host is pressured (default 80).
    pub max_swap_used_pct: u8,
    /// The memory available, in MiB, below which a host is pressured (default 512).
    pub min_mem_available_mib: u64,
    /// How long, in minutes, a derive may hold a host's lock before the host is called
    /// stalled and takes no new work (default 120).
    pub max_job_minutes: u64,
    /// Seconds between two looks at a host while its derive runs (default 60).
    pub watch_seconds: u64,
    /// How many looks in a row must breach before a running derive yields (default 3), so a
    /// passing spike never stops a derive.
    pub sustained: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_load_per_core: 3.0,
            max_swap_used_pct: 80,
            min_mem_available_mib: 512,
            max_job_minutes: 120,
            watch_seconds: 60,
            sustained: 3,
        }
    }
}

/// A host's own overrides of the declaration's [`Limits`]; an absent field keeps the
/// declaration's value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitOverrides {
    /// Overrides [`Limits::max_load_per_core`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_load_per_core: Option<f64>,
    /// Overrides [`Limits::max_swap_used_pct`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_swap_used_pct: Option<u8>,
    /// Overrides [`Limits::min_mem_available_mib`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_mem_available_mib: Option<u64>,
    /// Overrides [`Limits::max_job_minutes`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_job_minutes: Option<u64>,
}

impl Limits {
    /// These limits with a host's overrides applied.
    pub fn with(self, o: &LimitOverrides) -> Limits {
        Limits {
            max_load_per_core: o.max_load_per_core.unwrap_or(self.max_load_per_core),
            max_swap_used_pct: o.max_swap_used_pct.unwrap_or(self.max_swap_used_pct),
            min_mem_available_mib: o
                .min_mem_available_mib
                .unwrap_or(self.min_mem_available_mib),
            max_job_minutes: o.max_job_minutes.unwrap_or(self.max_job_minutes),
            ..self
        }
    }

    /// Every limit `p` breaches, each naming the limit and the figure that broke it; empty
    /// when the host may take new work.
    pub fn judge(&self, p: &Pressure) -> Vec<Breach> {
        let mut out = Vec::new();
        if let Some(per_core) = p.load_per_core() {
            if per_core > self.max_load_per_core {
                out.push(Breach {
                    limit: "max_load_per_core",
                    detail: format!(
                        "load {:.1} on {} cores is {per_core:.1} per core, over {:.1}",
                        p.load1.unwrap_or_default(),
                        p.cores.unwrap_or_default(),
                        self.max_load_per_core
                    ),
                });
            }
        }
        if let Some(pct) = p.swap_used_pct() {
            if pct > u64::from(self.max_swap_used_pct) {
                out.push(Breach {
                    limit: "max_swap_used_pct",
                    detail: format!(
                        "swap {pct}% used ({} of {} MiB), over {}%",
                        p.swap_used_kib.unwrap_or_default() / 1024,
                        p.swap_total_kib.unwrap_or_default() / 1024,
                        self.max_swap_used_pct
                    ),
                });
            }
        }
        if let Some(kib) = p.mem_available_kib {
            if kib / 1024 < self.min_mem_available_mib {
                out.push(Breach {
                    limit: "min_mem_available_mib",
                    detail: format!(
                        "{} MiB available, under {}",
                        kib / 1024,
                        self.min_mem_available_mib
                    ),
                });
            }
        }
        if let Some(age) = p.lock_age_seconds {
            if age / 60 > self.max_job_minutes {
                out.push(Breach {
                    limit: "max_job_minutes",
                    detail: format!(
                        "a derive has held the lock {} min, over {}",
                        age / 60,
                        self.max_job_minutes
                    ),
                });
            }
        }
        out
    }
}

/// One limit a host is over, and the figure that put it there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Breach {
    /// The limit's key in the declaration, e.g. `max_swap_used_pct`.
    pub limit: &'static str,
    /// The measured figure against the limit, in words.
    pub detail: String,
}

/// Join breaches into one line for a log or a refusal.
pub fn describe(breaches: &[Breach]) -> String {
    breaches
        .iter()
        .map(|b| b.detail.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

/// What [`PROBE`] measured on a host; a figure the host could not give is `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Pressure {
    /// Online cores.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cores: Option<u32>,
    /// The 1-minute load average.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load1: Option<f64>,
    /// Memory available to new work, KiB (`MemAvailable`; free, inactive and purgeable
    /// pages on macOS).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mem_available_kib: Option<u64>,
    /// Swap configured, KiB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swap_total_kib: Option<u64>,
    /// Swap in use, KiB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub swap_used_kib: Option<u64>,
    /// How long the derive lock has been held, seconds, when it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_age_seconds: Option<u64>,
}

impl Pressure {
    /// Take one `key value` line of [`PROBE`]; answers whether the line was a pressure line.
    pub fn take(&mut self, key: &str, value: &str) -> bool {
        match key {
            "cores" => self.cores = value.parse().ok(),
            "load1" => self.load1 = value.parse().ok(),
            "mem_available_kib" => self.mem_available_kib = value.parse().ok(),
            "swap_total_kib" => self.swap_total_kib = value.parse().ok(),
            "swap_used_kib" => self.swap_used_kib = value.parse().ok(),
            "lock_age" => self.lock_age_seconds = value.parse().ok(),
            _ => return false,
        }
        true
    }

    /// The 1-minute load per core, when both are known and the core count is not zero.
    pub fn load_per_core(&self) -> Option<f64> {
        match (self.load1, self.cores) {
            (Some(l), Some(c)) if c > 0 => Some(l / f64::from(c)),
            _ => None,
        }
    }

    /// The share of swap in use, percent rounded down, when swap is configured.
    pub fn swap_used_pct(&self) -> Option<u64> {
        match (self.swap_used_kib, self.swap_total_kib) {
            (Some(u), Some(t)) if t > 0 => Some(u * 100 / t),
            _ => None,
        }
    }

    /// One number to order eligible hosts by: the load per core, unknown last.
    pub fn score(&self) -> f64 {
        self.load_per_core().unwrap_or(f64::MAX)
    }
}

/// Print a host's pressure, one `key value` line per figure it can give. Argument: the lock
/// directory, whose age is printed as `lock_age` when it exists.
///
/// `$MAJORDOMUS_PROC` names another `/proc` (a `loadavg`, a `meminfo` and a `cpuinfo`), so a
/// test can stand a host over its limits; nothing sets it over ssh.
pub const PROBE: &str = r#"pl=$1
pp=${MAJORDOMUS_PROC:-/proc}
if [ -r "$pp/loadavg" ]; then
  n=$(grep -c '^processor' "$pp/cpuinfo" 2>/dev/null)
  [ "${n:-0}" -gt 0 ] || n=$(getconf _NPROCESSORS_ONLN 2>/dev/null || nproc 2>/dev/null)
  echo "cores $n"
  echo "load1 $(cut -d' ' -f1 "$pp/loadavg")"
  awk '/^MemAvailable:/{print "mem_available_kib", $2} /^SwapTotal:/{print "swap_total_kib", $2}
       /^SwapTotal:/{t=$2} /^SwapFree:/{f=$2} END{if (t != "") print "swap_used_kib", t-f}' "$pp/meminfo"
elif command -v sysctl >/dev/null 2>&1; then
  echo "cores $(sysctl -n hw.ncpu 2>/dev/null)"
  echo "load1 $(sysctl -n vm.loadavg 2>/dev/null | awk '{print $2}')"
  vm_stat 2>/dev/null | awk '/page size of/{ps=$8} /Pages free/{f=$3} /Pages inactive/{i=$3}
    /Pages purgeable/{p=$3} END{if (ps != "") printf "mem_available_kib %d\n", (f+i+p)*ps/1024}'
  sysctl -n vm.swapusage 2>/dev/null | awk '{t=$3; u=$6; sub(/M/,"",t); sub(/M/,"",u);
    printf "swap_total_kib %d\nswap_used_kib %d\n", t*1024, u*1024}'
fi
if [ -n "$pl" ] && [ -d "$pl" ]; then
  m=$(stat -c %Y "$pl" 2>/dev/null || stat -f %m "$pl" 2>/dev/null)
  [ -n "$m" ] && echo "lock_age $(( $(date +%s) - m ))"
fi
:"#;

/// Run [`PROBE`] on this machine and read what it printed; `None` when `sh` could not run
/// it. A line the probe does not write is ignored here, never misread.
pub fn measure_here() -> Option<Pressure> {
    let out = std::process::Command::new("sh")
        .args(["-c", PROBE, "probe", ""])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| read(&String::from_utf8_lossy(&out.stdout)))
}

/// Read [`PROBE`]'s lines.
pub fn read(text: &str) -> Pressure {
    let mut p = Pressure::default();
    for line in text.lines() {
        let mut w = line.split_whitespace();
        if let (Some(k), Some(v)) = (w.next(), w.next()) {
            p.take(k, v);
        }
    }
    p
}

/// What a running derive's watch decides after one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The host is within its limits, or has not breached long enough to yield.
    Continue,
    /// The host has breached on [`Limits::sustained`] looks in a row: the derive yields.
    Yield(String),
}

/// The watch over a running derive: it counts looks in a row that breach, and yields once
/// the count reaches the declared `sustained`. A look within the limits resets the count,
/// and a look that could not be taken counts as neither.
#[derive(Debug, Clone)]
pub struct Watch {
    limits: Limits,
    in_a_row: u32,
}

impl Watch {
    /// A watch judging against `limits`.
    pub fn new(limits: Limits) -> Watch {
        Watch {
            limits,
            in_a_row: 0,
        }
    }

    /// Judge one look at the host. The lock's age is left out: the running derive holds the
    /// lock, and its age is the budget [`Limits::max_job_minutes`] states for admission.
    pub fn look(&mut self, p: Option<&Pressure>) -> Verdict {
        let Some(p) = p else {
            return Verdict::Continue;
        };
        let p = Pressure {
            lock_age_seconds: None,
            ..*p
        };
        let breaches = self.limits.judge(&p);
        if breaches.is_empty() {
            self.in_a_row = 0;
            return Verdict::Continue;
        }
        self.in_a_row += 1;
        if self.in_a_row >= self.limits.sustained.max(1) {
            Verdict::Yield(format!(
                "{} looks in a row over its limits: {}",
                self.in_a_row,
                describe(&breaches)
            ))
        } else {
            Verdict::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024;

    fn calm() -> Pressure {
        Pressure {
            cores: Some(12),
            load1: Some(4.1),
            mem_available_kib: Some(8 * GIB),
            swap_total_kib: Some(2 * GIB),
            swap_used_kib: Some(GIB / 4),
            lock_age_seconds: None,
        }
    }

    /// lundra on 2026-12-10 ~02:00 local: load 50 on 8 cores, swap 15.5 of 17.9 GiB.
    fn lundra() -> Pressure {
        Pressure {
            cores: Some(8),
            load1: Some(50.3),
            mem_available_kib: Some(3 * GIB),
            swap_total_kib: Some(17_900 * 1024),
            swap_used_kib: Some(15_500 * 1024),
            lock_age_seconds: None,
        }
    }

    #[test]
    fn a_calm_host_breaches_nothing() {
        assert!(Limits::default().judge(&calm()).is_empty());
    }

    #[test]
    fn lundra_saturated_breaches_load_and_swap_naming_each() {
        let b = Limits::default().judge(&lundra());
        let limits: Vec<_> = b.iter().map(|b| b.limit).collect();
        assert_eq!(limits, ["max_load_per_core", "max_swap_used_pct"]);
        assert!(
            b[0].detail.contains("6.3 per core, over 3.0"),
            "{}",
            b[0].detail
        );
        assert!(b[1].detail.contains("86% used"), "{}", b[1].detail);
    }

    #[test]
    fn low_memory_and_an_old_lock_are_breaches() {
        let p = Pressure {
            mem_available_kib: Some(200 * 1024),
            lock_age_seconds: Some(3 * 3600),
            ..calm()
        };
        let b = Limits::default().judge(&p);
        let limits: Vec<_> = b.iter().map(|b| b.limit).collect();
        assert_eq!(limits, ["min_mem_available_mib", "max_job_minutes"]);
        assert!(describe(&b).contains("200 MiB available, under 512"));
        assert!(describe(&b).contains("held the lock 180 min, over 120"));
    }

    #[test]
    fn a_missing_figure_is_never_a_breach() {
        assert!(Limits::default().judge(&Pressure::default()).is_empty());
        let no_swap = Pressure {
            swap_total_kib: Some(0),
            swap_used_kib: Some(0),
            ..calm()
        };
        assert_eq!(no_swap.swap_used_pct(), None);
        let no_cores = Pressure {
            cores: Some(0),
            ..lundra()
        };
        assert_eq!(no_cores.load_per_core(), None);
        assert_eq!(no_cores.score(), f64::MAX);
    }

    #[test]
    fn overrides_replace_only_what_they_name() {
        let o = LimitOverrides {
            max_load_per_core: Some(8.0),
            max_swap_used_pct: Some(95),
            min_mem_available_mib: Some(100),
            max_job_minutes: Some(600),
        };
        let l = Limits::default().with(&o);
        assert_eq!(l.max_load_per_core, 8.0);
        assert_eq!(l.max_swap_used_pct, 95);
        assert_eq!(l.min_mem_available_mib, 100);
        assert_eq!(l.max_job_minutes, 600);
        assert_eq!(l.sustained, Limits::default().sustained);
        assert!(l.judge(&lundra()).is_empty());
        assert_eq!(
            Limits::default().with(&LimitOverrides::default()),
            Limits::default()
        );
    }

    #[test]
    fn every_probe_line_is_taken_and_others_are_not() {
        let mut p = Pressure::default();
        for (k, v) in [
            ("cores", "8"),
            ("load1", "50.33"),
            ("mem_available_kib", "3145728"),
            ("swap_total_kib", "18350080"),
            ("swap_used_kib", "15872000"),
            ("lock_age", "7200"),
        ] {
            assert!(p.take(k, v), "{k}");
        }
        assert!(!p.take("free", "1"));
        assert_eq!(p.cores, Some(8));
        assert_eq!(p.lock_age_seconds, Some(7200));
        assert_eq!(p.swap_used_pct(), Some(86));
    }

    /// The owner's case (2026-12-10): a reading that passes at admission and fails later is
    /// seen, and the derive yields only once the breach is sustained.
    #[test]
    fn a_reading_that_passes_at_admission_and_fails_later_yields() {
        let mut w = Watch::new(Limits::default());
        assert_eq!(w.look(Some(&calm())), Verdict::Continue, "admission passes");
        assert_eq!(
            w.look(Some(&lundra())),
            Verdict::Continue,
            "one breach is a spike"
        );
        assert_eq!(
            w.look(None),
            Verdict::Continue,
            "a lost look counts as neither"
        );
        assert_eq!(w.look(Some(&lundra())), Verdict::Continue);
        match w.look(Some(&lundra())) {
            Verdict::Yield(why) => {
                assert!(why.starts_with("3 looks in a row"), "{why}");
                assert!(why.contains("per core"), "{why}");
            }
            v => panic!("a sustained breach must yield, got {v:?}"),
        }
    }

    #[test]
    fn a_calm_look_resets_the_count_and_the_lock_age_is_not_judged_while_running() {
        let mut w = Watch::new(Limits {
            sustained: 2,
            ..Limits::default()
        });
        assert_eq!(w.look(Some(&lundra())), Verdict::Continue);
        assert_eq!(w.look(Some(&calm())), Verdict::Continue);
        assert_eq!(w.look(Some(&lundra())), Verdict::Continue);
        let old_lock = Pressure {
            lock_age_seconds: Some(10 * 3600),
            ..calm()
        };
        assert_eq!(w.look(Some(&old_lock)), Verdict::Continue);
        assert!(matches!(w.look(Some(&lundra())), Verdict::Continue));
        assert!(matches!(w.look(Some(&lundra())), Verdict::Yield(_)));
    }

    /// A stand-in `/proc` is read as a Linux host's own: cores from `cpuinfo`, the load,
    /// memory and swap, so a host over its limits can be stood up anywhere.
    #[test]
    fn the_probe_reads_a_stand_in_proc_as_a_linux_host() {
        let dir = std::env::temp_dir().join(format!("pressure-proc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("loadavg"), "50.31 44.10 40.02 31/900 1234\n").unwrap();
        std::fs::write(dir.join("cpuinfo"), "processor\t: 0\nprocessor\t: 1\n").unwrap();
        std::fs::write(
            dir.join("meminfo"),
            "MemTotal: 16000000 kB\nMemAvailable: 300000 kB\nSwapTotal: 18000000 kB\n\
             SwapFree: 2000000 kB\n",
        )
        .unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", PROBE, "probe", ""])
            .env("MAJORDOMUS_PROC", &dir)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let p = read(&String::from_utf8_lossy(&out.stdout));
        assert_eq!(p.cores, Some(2));
        assert_eq!(p.load1, Some(50.31));
        assert_eq!(p.mem_available_kib, Some(300_000));
        assert_eq!(p.swap_used_kib, Some(16_000_000));
        assert_eq!(p.lock_age_seconds, None, "no lock directory, no age");
        let b = Limits::default().judge(&p);
        assert_eq!(b.len(), 3, "{b:?}");
        assert!(measure_here().is_some_and(|p| p.cores.is_some()));
    }

    /// The probe is POSIX shell that prints only lines `take` knows, on this machine.
    #[test]
    fn the_probe_runs_here_and_prints_only_known_lines() {
        let dir = std::env::temp_dir().join(format!("pressure-probe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", PROBE, "probe"])
            .arg(&dir)
            .output()
            .expect("sh runs");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8(out.stdout).unwrap();
        let mut p = Pressure::default();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let (Some(k), Some(v)) = (w.next(), w.next()) else {
                panic!("a probe line without a value: {line:?}");
            };
            assert!(
                p.take(k, v),
                "the probe printed a line take does not know: {line:?}"
            );
        }
        assert!(p.cores.unwrap_or(0) > 0, "cores measured: {text}");
        assert!(p.load1.is_some(), "load measured: {text}");
        assert!(
            p.lock_age_seconds.is_some(),
            "the lock's age is printed: {text}"
        );
    }
}
