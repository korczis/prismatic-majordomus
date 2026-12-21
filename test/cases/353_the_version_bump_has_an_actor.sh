# majordomus-covers: none
# The version bump has something that performs it, not only something that judges it, and
# which actor that is follows the policy's `release.allocation` (ADR 0134).
#
# This repository measures the version from its public contract rather than from commit
# subjects (ADR 0051). That machinery is complete and it works:
#
#   - the judge: `release analyze` compares every capability, route, MCP tool, command and
#     both schemas of each against the last release. Run against this repository's own history
#     on 2026-09-15 it answered `none` since v0.6.0, `minor` since v0.5.0 and `minor, breaking`
#     since v0.3.1 — real movement, measured, not a fixture;
#   - the gate: `scripts/ci/version-matches-surface`, in the `rust` job;
#   - the writer: `majordomus release bump`, which raises every site that states a version at
#     once, and which test/cases/112 drives against a real fixture — including the refusal
#     paths, where a refused bump must write nothing.
#
# **Nothing ran the writer.** A repository-wide search found `release bump` only in error
# messages advising a person. So the surface could move, the gate would correctly refuse the
# next pull request that happened to notice, and in between the tree carried a version its own
# contract called too low — for as long as nobody looked. test/cases/112's own header names the
# older form of this defect: "the writer runs when a person raises the version and the gate ran
# afterwards, if at all." The gate was fixed to agree with the writer; nobody then arranged for
# the writer to run.
#
# What is asserted here is the wiring, because the tool's behaviour is 112's to hold:
#
#   1. something runs the judge on its own, on a clock as well as on a push;
#   2. it performs the bump with the tool rather than editing a version by hand;
#   3. it does NOT tag or release — the mutation, and the point. `release.yml` triggers on a
#      `v*` tag; creating that tag is a decision, and an automation that made it would be
#      deleting a decision somebody is entitled to make;
#   4. it does not propose the same version twice;
#   5. it proposes only under `release.allocation: off`. Under `landing` the integration
#      executor raises the version in the refresh before a pull request lands (ADR 0134), so a
#      bump pull request from this workflow would itself be a hand bump. There the workflow
#      opens nothing, and an owed version on master fails the run with both numbers and the
#      reason, that a landing bypassed the allocation. Asserted from the YAML and driven: the
#      `ask` step runs over a stand-in tool for every (allocation, owed) pair, the step
#      conditions are evaluated on its outputs, and the refusal step is executed. It fails
#      closed: an allocation it does not know, or a `release next` that fails, ends the step
#      before any allocation is written. The CI model (.ai/repo/ci/version.yaml) states the
#      same phases, and is read too;
#   6. the decision rule is the one the tool states;
#   7. the workflow's own `release next` line, run by the real executable in a fixture
#      repository, reads `off` and `landing` from the policy, so a flag renamed in the tool
#      fails here and not on the next push to master.
#
# Until I4841 the raise step ran on `owed == 'yes'` alone, and 5 failed on it. The review of
# I4841 found that the stand-in passed a workflow without the fail-closed branch, one that
# turned a failed `release next` into `off`, and one with a renamed flag: 5 and 7 fail on each.
. "$ROOT/test/lib.sh"
mj_runs python3 -c 'import yaml' || skip "python3 has no yaml module ($(mj_runs_why python3))"

WF="$ROOT/.github/workflows/version.yml"
[ -f "$WF" ] || { echo "    no .github/workflows/version.yml: the version is measured and gated,"
                  echo "    and nothing performs the bump it requires"; exit 1; }

python3 - "$WF" "$ROOT" <<'PY' || exit 1
import re, sys, yaml
wf = yaml.safe_load(open(sys.argv[1], encoding='utf-8'))
root = sys.argv[2]
on = wf.get(True) or wf.get('on') or {}
jobs = wf.get('jobs') or {}
steps = [s for j in jobs.values() for s in (j.get('steps') or [])]
runs = '\n'.join(str(s.get('run', '')) for s in steps)

# --- 1. it asks on its own
if 'schedule' not in on:
    print("    the workflow runs on no schedule: a push whose run was cancelled, or which"
          " failed for an unrelated reason, would skip the question silently and nothing"
          " would ask again")
    sys.exit(1)
if 'push' not in on:
    print("    the workflow does not run on a push, so a surface that moves waits for a clock")
    sys.exit(1)
print("    it asks on a push and on a clock, so a cancelled run does not skip the question")

# --- 2. the tool decides and the tool writes
if not re.search(r'release analyze', runs):
    print("    nothing in the workflow runs `release analyze`; the decision would be its own")
    sys.exit(1)
if not re.search(r'release bump', runs):
    print("    nothing in the workflow runs `release bump`: it can judge and not act, which is"
          " the defect it exists to remove")
    sys.exit(1)
# a workflow writing a version itself would put back the two-writers defect ADR 0051 removed
for bad in (r'sed -i.*version', r'>\s*.*Cargo\.toml', r'MJ_VERSION='):
    if re.search(bad, runs):
        print(f"    the workflow writes a version itself ({bad}); `release bump` exists because"
              " two writers disagreeing is the defect ADR 0051 removed")
        sys.exit(1)
print("    the tool measures and the tool writes; the workflow edits no version by hand")

# --- 3. THE MUTATION: it must not tag or release
for bad in (r'git tag', r'gh release create', r'refs/tags'):
    if re.search(bad, runs):
        print(f"    the workflow tags or releases ({bad}). release.yml triggers on a `v*` tag,"
              " so this would turn a decision into a side effect — and make it automatically,"
              " on a schedule, without anybody choosing it")
        sys.exit(1)
if not re.search(r'gh pr create', runs):
    print("    the workflow neither tags nor opens a pull request, so the bump it performs"
          " reaches nobody")
    sys.exit(1)
print("    it proposes and does not tag: the release stays a decision a person makes")

# --- 4. it does not propose the same version twice
if not re.search(r'gh pr list', runs):
    print("    the workflow does not look for an open proposal before opening one; every push"
          " would raise another, burying the review the first is waiting for")
    sys.exit(1)
print("    an open proposal for the same version is not raised again")

# --- 5. the proposal belongs to `allocation: off`; `landing` proposes nothing and refuses
def when(step):
    return str(step.get('if', ''))
ask = [s for s in steps if s.get('id') == 'ask']
ask_run = str(ask[0].get('run', '')) if ask else ''
if not re.search(r'release next[^\n]*--format json', ask_run) or 'allocation=' not in ask_run:
    print("    the ask step does not read release.allocation (release next ... allocation=);"
          " the workflow cannot tell whether it is the actor (ADR 0134)")
    sys.exit(1)
acting = [s for s in steps
          if re.search(r'gh pr create|release bump|git push', str(s.get('run', '')))]
for s in acting:
    if not re.search(r"steps\.ask\.outputs\.allocation\s*==\s*'off'", when(s)):
        print(f"    the step '{s.get('name')}' proposes a bump on `{when(s) or 'every run'}`,"
              " not only under allocation off: under landing that pull request is a hand bump"
              " (ADR 0134)")
        sys.exit(1)
landing = [s for s in steps
           if re.search(r"steps\.ask\.outputs\.allocation\s*==\s*'landing'", when(s))
           and re.search(r"steps\.ask\.outputs\.owed\s*==\s*'yes'", when(s))]
if not landing:
    print("    no step acts on an owed version under allocation landing: master owing one"
          " would pass silently, though it means a landing bypassed the allocation")
    sys.exit(1)
for s in landing:
    run = str(s.get('run', ''))
    if re.search(r'gh pr|release bump|git (push|commit|checkout)|scripts/derive', run):
        print(f"    the landing step '{s.get('name')}' writes or proposes; under landing it"
              " opens nothing")
        sys.exit(1)
    if '::error::' not in run or not re.search(r'\bexit 1\b', run):
        print(f"    the landing step '{s.get('name')}' does not fail the run with an ::error::")
        sys.exit(1)
print("    the proposal is gated on allocation off; under landing a step opens nothing and fails")

model = yaml.safe_load(open(f"{root}/.ai/repo/ci/version.yaml", encoding='utf-8'))
phases = {p['id']: p for p in model.get('phases') or []}
if 'allocation is off' not in str(phases.get('raise', {}).get('when', '')) \
        or 'allocation is landing' not in str(phases.get('refuse', {}).get('when', '')) \
        or 'open a bump proposal under allocation: landing' not in (model.get('forbidden') or []):
    print("    .ai/repo/ci/version.yaml does not state the allocation: raise when off, refuse"
          " when landing, and no proposal under landing; the workflow is its adapter")
    sys.exit(1)
print("    and the CI model states the same phases")
PY

# --- 5, driven: the ask step over a stand-in tool, the conditions on its outputs, the refusal
# The step's own script runs, unedited, in a fixture whose `cargo` builds nothing and whose
# `majordomus` answers analyze and next as told. The conditions are the workflow's own `if`s,
# evaluated over the outputs the step wrote, so what is asserted is what GitHub would run.
mj_runs jq || skip "$(mj_runs_why jq)"
F="$T/drive"; mkdir -p "$F/bin" "$F/apps/majordomus-cli/target/debug"
printf '#!/bin/sh\nexit 0\n' > "$F/bin/cargo"
cat > "$F/apps/majordomus-cli/target/debug/majordomus" <<'SH'
#!/bin/sh
case "$2" in
  analyze) printf '{"declared_version":"%s","required_version":"%s"}\n' "$DECL" "$REQ"
           [ "$DECL" = "$REQ" ] || exit 10 ;;
  next) [ -z "${NEXT_RC:-}" ] || exit "$NEXT_RC"
        printf '{"allocation":"%s","next_version":"%s"}\n' "$ALLOC" "$REQ" ;;
  *) exit 2 ;;
esac
SH
chmod +x "$F/bin/cargo" "$F/apps/majordomus-cli/target/debug/majordomus"
python3 - "$WF" "$F" <<'PY' || exit 1
import os, re, subprocess, sys, yaml
wf = yaml.safe_load(open(sys.argv[1], encoding='utf-8'))
fx = sys.argv[2]
steps = [s for j in wf['jobs'].values() for s in j.get('steps') or []]
ask = next(s for s in steps if s.get('id') == 'ask')

def run_ask(alloc, decl, req, next_rc=''):
    out = os.path.join(fx, 'out')
    open(out, 'w').close()
    env = dict(os.environ, PATH=f"{fx}/bin:{os.environ['PATH']}", GITHUB_OUTPUT=out,
               ALLOC=alloc, DECL=decl, REQ=req, NEXT_RC=next_rc)
    p = subprocess.run(['bash', '-e', '-c', ask['run']], cwd=fx, env=env,
                       capture_output=True, text=True)
    vals = dict(l.split('=', 1) for l in open(out).read().splitlines() if '=' in l)
    return p.returncode, vals, p.stdout + p.stderr

def runs(step, outs):
    cond = str(step.get('if', '')).strip()
    if not cond:
        return True
    for term in cond.split('&&'):
        m = re.fullmatch(r"\s*steps\.ask\.outputs\.(\w+)\s*==\s*'([^']*)'\s*", term)
        if not m:
            print(f"    a condition this case cannot evaluate: {cond}")
            sys.exit(1)
        if outs.get(m.group(1)) != m.group(2):
            return False
    return True

def acts(step):
    return bool(re.search(r'gh pr create|release bump', str(step.get('run', ''))))

for alloc, decl, req in (('off', '1.4.0', '1.5.0'), ('landing', '1.4.0', '1.5.0'),
                         ('off', '1.4.0', '1.4.0'), ('landing', '1.4.0', '1.4.0')):
    rc, outs, log = run_ask(alloc, decl, req)
    if rc != 0 or outs.get('allocation') != alloc:
        print(f"    the ask step under {alloc} exited {rc} with outputs {outs}:\n{log}")
        sys.exit(1)
    later = [s for s in steps if s.get('id') != 'ask' and s.get('run') and runs(s, outs)]
    owed = decl != req
    proposing = [s for s in later if acts(s)]
    if (alloc == 'off' and owed) != bool(proposing):
        print(f"    allocation {alloc}, owed {owed}: the steps that would run are"
              f" {[s.get('name') for s in later]}; a proposal belongs to off and owed alone")
        sys.exit(1)
    if alloc == 'landing' and owed:
        refusal = [s for s in later if not acts(s)]
        if not refusal:
            print("    allocation landing with an owed version runs no step: it passes silently")
            sys.exit(1)
        for s in refusal:
            env = dict(os.environ, DECLARED=decl, REQUIRED=req)
            p = subprocess.run(['bash', '-e', '-c', s['run']], env=env,
                               capture_output=True, text=True)
            said = p.stdout + p.stderr
            if p.returncode == 0 or '::error::' not in said or decl not in said \
                    or req not in said or 'ADR 0134' not in said:
                print(f"    the step '{s.get('name')}' exited {p.returncode} saying:"
                      f" {said.strip()}; it must fail with an ::error:: naming both versions"
                      " and ADR 0134")
                sys.exit(1)
    if not owed and later:
        print(f"    nothing is owed under {alloc} and {[s.get('name') for s in later]} still run")
        sys.exit(1)
print("    driven: off and owed proposes; landing and owed proposes nothing and fails naming"
      " both versions; nothing owed runs nothing, under either allocation")

# Fail closed: an allocation the workflow does not know, and a `release next` that fails, end
# the ask step before it writes an allocation, so no later step can run on a guessed one.
for label, alloc, next_rc, said in (("an empty allocation", '', '', 'named no allocation'),
                                    ("release next exiting 3", 'off', '3', '')):
    rc, outs, log = run_ask(alloc, '1.4.0', '1.5.0', next_rc)
    if rc == 0 or 'allocation' in outs or (said and said not in log):
        print(f"    {label}: the ask step exited {rc} with outputs {outs}; it must fail"
              f" without writing allocation={' and say ' + repr(said) if said else ''}:\n{log}")
        sys.exit(1)
print("    and fails closed: an unknown allocation or a failed release next writes none")
PY

# --- 6. the decision rule is the one the tool states, driven both ways
# The rule is a comparison of two fields the tool publishes. Driven here over both answers,
# because a rule only ever exercised on "nothing is owed" is a rule nobody has seen work.
decide() { [ "$1" = "$2" ] && echo no || echo yes; }
[ "$(decide 0.6.1 0.6.1)" = no ]  || { echo "    the rule proposes a bump when none is owed"; exit 1; }
[ "$(decide 0.6.1 0.7.0)" = yes ] || { echo "    the rule proposes nothing when a bump is owed"; exit 1; }
echo "    the rule proposes exactly when the required version differs from the declared one"

# and the workflow uses that comparison rather than a different one
grep -q 'declared" = "\$required\|declared" = "$required' "$WF" \
  || { echo "    the workflow's own comparison is not the one asserted above"; exit 1; }
echo "    and the workflow compares those two fields"

# --- 7. the workflow's own `release next` line, through the real executable
# The drive above answers `next` with a stand-in, so a flag renamed in the tool would pass it
# and fail the workflow on every push to master. The command is taken from the workflow as
# written and run in a fixture repository by the executable, which must answer `off` for a
# policy that says nothing and `landing` for one that says so. Last, because it is the one
# part that needs the executable.
RB="$(rust_bin)" || rust_bin_exit $?
line="$(grep -o '"\$BIN" release next [^)]*' "$WF" | head -n 1)"
[ -n "$line" ] || { echo "    the workflow has no \"\$BIN\" release next line to run"; exit 1; }
R="$T/real"; mkdir -p "$R"
(
  cd "$R" && git init -q . && git config user.email t@example.com && git config user.name t
  MAJORDOMUS_SHARE="$ROOT/share" "$MJ" init >/dev/null
  mkdir -p apps/majordomus-cli docs/generated
  printf '[package]\nname = "fixture"\nversion = "0.4.0"\nedition = "2021"\n' \
    > apps/majordomus-cli/Cargo.toml
  cp "$ROOT/docs/generated/registry.json" docs/generated/registry.json
  git add -A >/dev/null && git commit -qm trunk
) || { echo "    the fixture repository could not be made"; exit 1; }
allocation_of() {  # the allocation the workflow's line reads in $R, through the executable
  (cd "$R" && BIN="$RB" && MAJORDOMUS_SHARE="$ROOT/share" && export BIN MAJORDOMUS_SHARE \
    && eval "$line" 2>/dev/null) | jq -r '.allocation'
}
a="$(allocation_of)" || a="(release next failed)"
[ "$a" = off ] || { echo "    the workflow's line ($line) read '$a' where the policy says nothing;"
                    echo "    it should read off"; exit 1; }
(
  cd "$R/.ai/repo" \
    && awk '/^release:/{skip=1; next} skip && /^[^ ]/{skip=0} !skip' policy.yaml > policy.tmp \
    && printf '\nrelease:\n  allocation: landing\n  floor: none\n' >> policy.tmp \
    && mv policy.tmp policy.yaml && git commit -qam landing
) || { echo "    the landing policy could not be committed"; exit 1; }
a="$(allocation_of)" || a="(release next failed)"
[ "$a" = landing ] \
  || { echo "    the workflow's line read '$a' under allocation: landing"; exit 1; }
echo "    the workflow's own release next line, run by the executable, reads off and landing"

echo "    the version bump has an actor, and it proposes rather than releases"
