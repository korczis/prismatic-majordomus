+++
title = "majordomus prs janitor"
description = "The CI queue janitor's decision over one snapshot of the forge's unfinished runs and open pull requests (`scripts/ci/release-path janitor` writes it): which superseded or duplicate pull-request runs are cancelled, which pull-request validates yield to a starved trunk, and which runs are kept, each with why. A pure read of the one file; nothing is cancelled here. Exit 12 when the snapshot cannot be read or is not one"
weight = 100
[extra]
route = "/docs/cli/prs/janitor/"
command = "majordomus prs janitor"
source = "apps/majordomus-cli/src/cli.rs"
+++
