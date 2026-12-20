+++
title = "The rule that admits a scripted capability's calls and the saver's limit of three flashes a second are modelled in Lean 4 and proved with no gap, and the code is tested against the tables the models print"
description = "Two decisions of the extension mechanism are small and matter. One is whether a script may make"
weight = 274
[extra]
claim_id = "extension-models-are-proved"
status = "guaranteed"
source = "docs/claims/extension-models-are-proved.md"
+++
{% raw %}

## What it means

Two decisions of the extension mechanism are small and matter. One is whether a script may make
a call: never when the call could change more than the script's ceiling allows. The other is
whether a tile of the saver may change between light and dark: at most three times in a second.
Each has a model in Lean 4 and a proof that the model has the property.

## How it works

`proofs/Admission.lean` and `proofs/Flash.lean` hold the models and the theorems, with no
library beyond Lean's own. Each prints a table of its decisions, kept in `proofs/tables/`. Unit
tests of the Rust code ask it for the same decisions and compare them with the table line by
line.

`test/cases/5378_the_models_are_proved.sh` checks both files with warnings as errors, so an
unfinished proof fails. It also checks that the kept tables are the ones the models print, and
that a false statement and an unfinished proof are both refused.

## How to see it

```bash
bash test/run.sh 5378_the_models_are_proved
```

## What it does not cover

The proofs are about the models. That the Rust code decides as the models do is tested on the
tables, not proved. The case is skipped on a machine without Lean. Nothing here is a proof about
the script interpreter.

## Why it exists

A flashing picture can harm a person, and a read that changes something breaks every other
promise of the API. For both, an argument that covers every input is worth more than examples.
{% endraw %}
