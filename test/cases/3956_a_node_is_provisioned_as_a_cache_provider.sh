# majordomus-covers: capability:mesh.build_cache.provision
# majordomus-timeout: 300
# The build host is provisioned idempotently, with no secret in the repository or in any
# answer, and the declared policy names no machine as the store (I2674, I5198, ADR 0157).
# The mesh's store is the NAS-backed one homenet provisions (its ADR 0005); a host that serves
# a store of its own declares it in `store`, and that path (one identity and 0600 credential
# per node, secret on stdin) is proved by the unit tests of mesh::cache_provision.
#
# Never run against a real host: every step below reads or writes a temporary root, and the
# one step on `/` is the refusal a non-root caller gets before anything is touched.
#
#   1. the plan over an empty root owes every file, declares no store, plans no store
#      identity, bucket or client env, and carries no secret;
#   2. --apply into the staging root writes the files, generates no credential, and the
#      plan after it owes nothing;
#   3. a second apply writes nothing and generates nothing;
#   4. a drifted file is put back, and a cargo rustc-wrapper line is rewritten once;
#   5. no answer holds a credential's secret, and no tracked file of the repository does;
#   6. --apply on the real root without root is refused with nothing written.
. "$ROOT/test/lib.sh"
command -v jq >/dev/null 2>&1 || skip "no jq"
RB="$(rust_bin)" || rust_bin_exit $?
MAJORDOMUS_SHARE="$ROOT/share"; MAJORDOMUS_LOG=error; export MAJORDOMUS_SHARE MAJORDOMUS_LOG
S="$(mktemp -d "${TMPDIR:-/tmp}/mj3956.XXXXXX")"
trap 'rm -rf "$S"' EXIT
prov() { ( cd "$ROOT" && "$RB" mesh build-cache provision --format json "$@" ); }
fail() { echo "    $1"; shift; for f in "$@"; do [ -f "$f" ] && cat "$f"; done; exit 1; }

# ---------------------------------------------------------------- 1. the plan
prov --dry-run --root "$S/host" > "$S/plan.json" 2> "$S/err" || fail "the plan failed" "$S/err"
jq -e '.mode == "plan" and .apply == null and .ok == true' "$S/plan.json" >/dev/null \
  || fail "a dry run is not a plan that changed nothing" "$S/plan.json"
jq -e '.plan.changes > 0 and (.plan.files | all(.state == "missing"))' "$S/plan.json" >/dev/null \
  || fail "an empty root does not owe every file" "$S/plan.json"
[ ! -e "$S/host" ] || fail "a plan created its root"
jq -e '.policy.store == null' "$S/plan.json" >/dev/null \
  || fail "the declared policy names a store: nothing canonical names a machine as the store" "$S/plan.json"
jq -e '.plan.files | all(.path | (startswith("/etc/majordomus/mesh-build-cache/") or endswith("/.config/mesh-build-cache/env") or endswith("/.config/mesh-build-cache/credentials")) | not)' \
  "$S/plan.json" >/dev/null || fail "a plan without a store writes a store identity or a client env" "$S/plan.json"
jq -e '.plan.steps | all(.line | contains(" mc ") | not)' "$S/plan.json" >/dev/null \
  || fail "a plan without a store runs mc" "$S/plan.json"
jq -e '.plan.steps | any(.id == "guard-timer") and any(.id == "observe-timer") and any(.id == "guard-run")' \
  "$S/plan.json" >/dev/null || fail "the disk guard is missing from the plan"
! grep -q 'aws_secret_access_key' "$S/plan.json" || fail "a plan names a secret"

# ---------------------------------------------------------------- 2. apply into a staging root
prov --apply --root "$S/host" > "$S/apply1.json" 2> "$S/err" || fail "the staged apply failed" "$S/err" "$S/apply1.json"
jq -e '.ok == true and (.apply.written | length) > 0 and (.apply.generated | length) == 0 and .apply.after.changes == 0' \
  "$S/apply1.json" >/dev/null || fail "the staged apply did not bring the root to the policy" "$S/apply1.json"
[ ! -e "$S/host/etc/majordomus/mesh-build-cache" ] || fail "a credential directory was made without a store"

# ---------------------------------------------------------------- 3. the second apply changes nothing
prov --apply --root "$S/host" > "$S/apply2.json" 2> "$S/err" || fail "the second apply failed" "$S/err" "$S/apply2.json"
jq -e '.ok == true and (.apply.written | length) == 0 and (.apply.generated | length) == 0 and .plan.changes == 0' \
  "$S/apply2.json" >/dev/null || fail "a second apply changed something" "$S/apply2.json"

# ---------------------------------------------------------------- 4. drift and the cargo wrapper
printf '{}' > "$S/host/etc/docker/daemon.json"
mkdir -p "$S/host/home/korczis/.cargo"
printf '[build]\nrustc-wrapper = "/home/korczis/.cargo/bin/sccache"\n' > "$S/host/home/korczis/.cargo/config.toml"
prov --dry-run --root "$S/host" > "$S/drift.json" 2> "$S/err" || fail "the drift plan failed" "$S/err"
jq -e '.plan.changes == 2' "$S/drift.json" >/dev/null || fail "drift and the wrapper edit are not both owed" "$S/drift.json"
prov --apply --root "$S/host" > "$S/apply3.json" 2> "$S/err" || fail "the repair failed" "$S/err" "$S/apply3.json"
grep -q 'sccache-mesh' "$S/host/home/korczis/.cargo/config.toml" || fail "the wrapper line was not rewritten"
! grep -q '\.cargo/bin/sccache"' "$S/host/home/korczis/.cargo/config.toml" || fail "the old wrapper line remains"
cmp -s "$S/host/etc/docker/daemon.json" "$ROOT/apps/majordomus-cli/assets/mesh-cache-provider/daemon.json" || fail "daemon.json was not put back"
prov --apply --root "$S/host" > "$S/apply4.json" 2> "$S/err" || fail "a fourth apply failed" "$S/err"
jq -e '(.apply.written | length) == 0' "$S/apply4.json" >/dev/null || fail "the repair is not idempotent" "$S/apply4.json"

# ---------------------------------------------------------------- 5. no secret anywhere
for f in "$S"/*.json; do
  ! grep -q 'aws_secret_access_key' "$f" || fail "an answer holds a credential: $f"
done
! ( cd "$ROOT" && git grep -nE 'aws_secret_access_key *= *[0-9a-f]{20,}' -- . ':!test/cases/3956*' ) \
  || fail "a tracked file holds a credential"

# ---------------------------------------------------------------- 6. the real root refuses without root
if [ "$(id -u)" -ne 0 ]; then
  rc=0; prov --apply > "$S/refused.json" 2> "$S/err" || rc=$?
  [ "$rc" -eq 10 ] || fail "applying on / without root did not exit 10 (exit $rc)" "$S/err" "$S/refused.json"
  jq -e '.ok == false and (.apply.refused | contains("needs root")) and (.apply.written | length) == 0 and (.apply.ran | length) == 0' \
    "$S/refused.json" >/dev/null || fail "the refusal is not the whole answer" "$S/refused.json"
fi
