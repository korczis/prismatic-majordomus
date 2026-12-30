+++
title = "One stack, no Python"
description = "The owner's order of 25 December 2026: Rust, Rhai and WASM wherever possible, with coverage and a bench enforced, always. Why a Python heredoc inside a shell script is measured by no coverage and no bench while a capability is measured by both, how stack.check refuses new Python against a baseline that only shrinks, and what is not done."
template = "page.html"
[extra]
lang = "en"
related = ["automation-is-a-capability/", "written-once-derived-everywhere/", "proof-carrying-documentation/", "a-saving-is-measured-not-claimed/"]
[extra.translations]
cs = "jeden-stack-zadny-python/"
+++
{% raw %}

On 25 December 2026 the repository owner gave an order, recorded verbatim as the rule on owners' orders requires: "nenavidim python, chci vsude kde to je mozne rhai/rust/wasm + full test bench lean coverage, enforced, always". I hate Python; wherever it is possible I want Rhai, Rust or WASM, with a full test bench and lean coverage, enforced, always.

The tree that day was Rust, with Rhai for scripted capabilities and WASM where a sandbox must run somebody else's code, and it still carried Python in every place nothing had refused it: a handbook builder written in Python, CI checks under `scripts/ci` written as Python heredocs inside shell scripts, `lib/doctor.sh` parsing JSON through `python3`, the coverage script itself, the probes that read the live site and the Cockpit in a browser, and behavioural test cases with a Python heredoc where a fixture or an assertion wanted a JSON document. None of it was a decision anyone had taken. Each was the shortest line somebody could type on the day, and nothing noticed it accumulate. `majordomus stack check` measures what remains, and the baseline described below records it.

## What a heredoc is measured by

The repository holds a line of code to what measures it. The crate is measured by `scripts/rust-coverage`, one `cargo llvm-cov` export with test code out of the denominator, and by [project.new-code-is-covered](@/rules/project-new-code-is-covered-1.md), which refuses a changed executable line no test exercises. The shell is measured by `scripts/shell-coverage`, which traces the lines a run of the suite executes. A Python heredoc inside a shell script falls between the two. To the crate's coverage it is not Rust. To the shell's coverage it is a string: `bash -x` reports the line that hands the string to `python3 -c`, and nothing reports which of the string's lines ran, which branch an assertion took, or whether the parse that the check's verdict depends on happened at all. No bench measures it either, because the bench projection derives its targets from the capability registry, and a heredoc is in no registry.

A capability is the opposite case. It is declared once, in a `capability!` block, and from that declaration the command line, the HTTP route, the MCP tool, the OpenAPI operation, the Cockpit's runner form and the generated reference are derived ([`docs/CAPABILITIES.md`](@/docs/capabilities.md)). It owes what the declaration makes it owe: unit tests beside the module, an example on the command line in the generated reference, a behavioural case that drives the executable, and a criterion bench whose coverage `majordomus bench coverage --check` holds against the registry. The differential gate then holds every line the change touched. The same work, moved from a heredoc into a capability, goes from measured by nothing to measured by all of it.

This is the argument of [ADR 0069](@/adrs/adr-0069.md), carried one language further. The ADR made new repository automation a typed or scripted capability rather than shell, and it rejected Perl, Python and Node by name, as runtimes a user would have to install beside the one the tool already is. [Automation is a capability](@/automation-is-a-capability.md) tells how `majordomus shell check` refuses a shell unit the inventory does not exempt, and how the inventory only shrinks. The order of 25 December asks for the same ratchet over the interpreter that had reached the tree through the shell.

## The check

`stack.check` is a capability of the one registry, so `majordomus stack check`, the MCP tool `majordomus_stack_check` and `GET /api/v1/stack/check` are projections of one judgement, and the manual is [`docs/STACK.md`](@/docs/stack.md). It reads the tree as git would commit it, tracked files and untracked files no ignore rule excludes, so a unit is refused before it is added rather than after.

A unit is either a `.py` file anywhere outside the fixture, or a file under one of the governed paths whose text invokes Python outside a comment line, as a shell, a workflow step or a recipe would run it. The governed paths are the ones [`docs/SHELL.md`](@/docs/shell.md) already governs for shell, with the workflows, the test suite, the `justfile` and the handbook added. A mention in a comment, a longer word such as `pythonic`, and a mention under `docs/` are not units; this article is not one.

The fixture, `test/fixtures/economics/`, is the one declared exception. It is a foreign Python project, the subject the economics acceptance tests exercise, and [A saving is measured, not claimed](@/a-saving-is-measured-not-claimed.md) explains why the measurement needs a repository that is not this one. Its files are counted in the report and never refused, and a baseline line that names one is itself a finding.

Every unit must have its line in `.ai/repo/python-baseline.txt`, and every line there must still name a unit. The check's findings are its whole vocabulary:

<div class="overflow-x-auto" tabindex="0">

| code | about |
|---|---|
| `python.new` | a unit the baseline does not record: the refusal that keeps Python from growing |
| `python.stale` | a line whose file no longer carries Python, refused until the line is deleted, so that the diff shows the shrink |
| `python.fixture` | a line under the fixture, which needs none |
| `python.malformed` | a line that is not a repository-relative path, or a path recorded twice |

</div>


Exit `0` is clean and exit `10` is a finding. Exit `12` is a tree the check could not measure, with no git or no work tree, and it is not a pass: silence is not a verdict here either. In CI the check is the gate `python-check`, in the structure job, selected on every plan, in the feedback lane every pull request runs.

## A baseline that only shrinks

The baseline was written by `majordomus stack check --write-baseline`, once, from what the tree carried the day the gate was declared, and never by hand after that. The file says so in its own header. It is a derived file in the sense of [project.derived-once](@/rules/project-derived-once-1.md): computed from the tree at one moment and read by every check since, never recomputed, because a recomputation is exactly what would hide the change.

From that moment the set moves in one direction. A file that gains Python is `python.new` whether or not it ever carried Python before, so an old unit cannot grow a second heredoc under cover of its line. A file that lost its Python is `python.stale` until its line is deleted, so a removal is never silent: the line leaves in the same change as the heredoc, and a reviewer sees both in one diff. Writing the baseline again would record the new set without showing which files moved, so a second `--write-baseline` is for a repository that has none.

## The removal is the milestone

The gate enforces the first half of the order, that nothing new arrives. The second half, that what is there goes, is work, and the intent `one-stack-no-python-full-coverage` carries the order with its criteria while the milestone `one-stack-no-python` is where its issues belong, one per unit or per family of units: the handbook builder, the `scripts/ci` heredocs, the doctor's JSON parsing, the coverage script, the probes, the test cases' heredocs. Each issue is to name the baseline lines it deletes, and its pull request is judged by `python.stale` on the lines it forgot.

The manual gives the rewrite for each shape. A `scripts/ci` check that was a Python heredoc becomes a typed capability with its tests and its bench. A `python3 -c` over a JSON document becomes `jq`, or a question to the executable, which already holds the document typed. A builder becomes a Rust binary or a `majordomus generate` stage, so that what it writes is derived the way [Written once, derived everywhere](@/written-once-derived-everywhere.md) describes. Then the file's line is deleted from the baseline.

## What is not done

The removal itself. The gate reached the tree with its module, its unit tests, the case that drives the executable against a repository it builds, and the bench; the baseline records every unit that was there, and `majordomus stack check` prints how many remain. The handbook still builds in Python until its issue lands, and so does every other family named above.

The second half of the order, "enforced, always", holds today, and nothing yet keeps it that way. [`docs/COVERAGE.md`](@/docs/coverage.md) describes the gates `rust-coverage` and `coverage-differential`. Both are declared in the `proof` lane, which the CI model's tiers keep for the integration and release runs, but no plan selects by tier yet, so a pull request that changes the crate runs them and is refused for a line no test ran. The day the tiers select, a pull request would run the feedback lane alone, and the same change would be refused only when it is integrated, after it was judged. Keeping the two gates on the pull request when that day comes is work of the same milestone.

The bench reports and does not yet assert: `benches/stack.rs` measures the enumeration and the check at three tree sizes, and the numbers are recorded until CI has measured a baseline to hold them to. And ADR 0069 is still `proposed`, as it was in September, while the checks that carry it are active and blocking.

The manual is [`docs/STACK.md`](@/docs/stack.md) for the check and the baseline, [`docs/SHELL.md`](@/docs/shell.md) for the ratchet it is modelled on, [`docs/COVERAGE.md`](@/docs/coverage.md) for the measurement the order wants enforced, and [`docs/CAPABILITIES.md`](@/docs/capabilities.md) for what a capability owes. How a page like this one is held to the repository it describes is [Proof-carrying documentation](@/proof-carrying-documentation.md).
{% endraw %}
