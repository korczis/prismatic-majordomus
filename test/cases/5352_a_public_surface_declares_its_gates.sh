# majordomus-covers: doctor
# majordomus-negative: doctor
# A repository that publishes a surface declares a site-audit gate and a Markdown gate in its
# CI model, or says in its policy that it publishes nothing and why (I5242). Before it doctor
# reported 0 failures for a repository that deployed a site no gate ever audited, and the
# fleet rule fleet.public-surfaces-stay-modern was prose.
#
#   no surface is INFO; a Pages deploy, ui.publish, a deployment object or a gh-pages branch is
#   a surface, and each is named;
#   a surface with no CI model, or a model without both checks, FAILs naming what is missing;
#   a gate counts by its id (site-audit, markdown) or by `public_surface: [<check>]`;
#   surfaces.public: none needs surfaces.because, and stops the judgement (WARN when a
#   surface is there anyway); any other word is refused.
. "$ROOT/test/lib.sh"
"$MJ" init >/dev/null; "$MJ" update >/dev/null
mkdir -p src && echo a > src/a && git add . && git commit -q -m base
# the two hook lines init advises, so the wiring doctor proves is not what fails here
printf '#!/bin/sh\nMAJORDOMUS_DOCTOR_CONTEXT=commit %s doctor || exit $?\n' "$MJ" > .git/hooks/pre-commit
printf '#!/bin/sh\n%s finish --check || exit $?\n' "$MJ" > .git/hooks/pre-push
chmod +x .git/hooks/pre-commit .git/hooks/pre-push
grep -q '^surfaces:' .ai/repo/policy.yaml || { echo "    init seeds no surfaces block"; exit 1; }
grep -q '^  public: auto$' .ai/repo/policy.yaml || { echo "    the seeded surfaces block is not auto"; exit 1; }

expect_exit 0 "$MJ" doctor
expect_grep 'INFO surface +- — no public surface found'

# a Pages deploy and no CI model
mkdir -p .github/workflows
printf 'on: push\njobs:\n  deploy:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/deploy-pages@v4\n' > .github/workflows/pages.yml
expect_exit 10 "$MJ" doctor
expect_grep 'FAIL surface +\.ai/repo/ci/gates\.yaml — the repository publishes a GitHub Pages deploy \(\.github/workflows/pages\.yml\), and no readable CI model declares its site-audit and markdown gates'

# a model with the site audit only
mkdir -p .ai/repo/ci
printf -- '---\nschema: context/v1\nid: ai.repo.ci\nkind: context\ntitle: CI\ndescription: The gates.\nstatus: active\nscope: subtree\nproviders: ["*"]\ncomposition: extend\norder: 100\n---\n\n# CI\n' > .ai/repo/ci/README.md
cat > .ai/repo/ci/gates.yaml <<'Y'
version: 1
gates:
  - id: site-audit
    job: site
    runs: "true"
classes:
  - id: all
    paths: ["**"]
    gates: full
Y
expect_exit 10 "$MJ" doctor
expect_grep 'FAIL surface +\.ai/repo/ci/gates\.yaml — the repository publishes a GitHub Pages deploy .* declares no gate for: markdown \(a gate with that id, or public_surface: \[<check>\]\)'

# a Markdown gate named by what it checks, not by its id
cat > .ai/repo/ci/gates.yaml <<'Y'
version: 1
gates:
  - id: site-audit
    job: site
    runs: "true"
  - id: docs-links
    job: docs
    runs: "true"
    public_surface: [markdown]
classes:
  - id: all
    paths: ["**"]
    gates: full
Y
expect_exit 0 "$MJ" doctor
expect_grep 'OK +surface +\.ai/repo/ci/gates\.yaml — a GitHub Pages deploy \(\.github/workflows/pages\.yml\) is audited by gates: site-audit=site-audit markdown=docs-links'

# every other kind of surface is found and named, with the model gone
rm -rf .github .ai/repo/ci
sed -i.bak 's/^  publish: \[\]$/  publish: [public]/' .ai/repo/policy.yaml && rm -f .ai/repo/policy.yaml.bak
expect_exit 10 "$MJ" doctor
expect_grep 'publishes a published directory \(ui\.publish: public\)'
sed -i.bak 's/^  publish: \[public\]$/  publish: []/' .ai/repo/policy.yaml && rm -f .ai/repo/policy.yaml.bak
mkdir -p .ai/repo/deployments
printf 'schema: deployment/v1\nkind: deployment\nid: web\n' > .ai/repo/deployments/web.yaml
expect_exit 10 "$MJ" doctor
expect_grep 'publishes a deployment \(\.ai/repo/deployments/web\.yaml\)'
rm -rf .ai/repo/deployments
git init -q --bare "$T/remote.git" && git remote add origin "$T/remote.git"
git push -q origin HEAD:refs/heads/gh-pages && git fetch -q origin
expect_exit 10 "$MJ" doctor
expect_grep 'publishes a GitHub Pages branch \(origin/gh-pages\)'

# none without a reason is refused; with one it stops the judgement, and says what it overrides
sed -i.bak 's/^  public: auto$/  public: none/' .ai/repo/policy.yaml && rm -f .ai/repo/policy.yaml.bak
expect_exit 10 "$MJ" doctor
expect_grep 'FAIL surface +\.ai/repo/policy\.yaml — surfaces\.public is none and surfaces\.because gives no reason'
sed -i.bak 's/^  because: ""$/  because: "a library; its documentation is published elsewhere"/' .ai/repo/policy.yaml && rm -f .ai/repo/policy.yaml.bak
expect_exit 0 "$MJ" doctor
expect_grep 'WARN surface +\.ai/repo/policy\.yaml — surfaces\.public is none \(a library; its documentation is published elsewhere\), and the tree carries a GitHub Pages branch'
git update-ref -d refs/remotes/origin/gh-pages
expect_exit 0 "$MJ" doctor
expect_grep 'INFO surface +\.ai/repo/policy\.yaml — no public surface \(a library; its documentation is published elsewhere\)'
sed -i.bak 's/^  public: none$/  public: maybe/' .ai/repo/policy.yaml && rm -f .ai/repo/policy.yaml.bak
expect_exit 10 "$MJ" doctor
expect_grep "surfaces\\.public is auto or none, not 'maybe'"
echo "ok: a public surface is audited by a site-audit and a markdown gate, or the policy says why there is none"
