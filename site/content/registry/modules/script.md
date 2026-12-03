+++
title = "Scripts"
description = "The tracked Rhai scripts of the layer run as capabilities (ADR 0069): a script under .ai/repo/scripts/ reaches the repository only through capabilities, called by the same executor every transport uses, and only those whose effect its grant admits."
weight = 54
slug = "script"
[extra]
id = "script"
source = "apps/majordomus-cli/src/capability/builtin/script.rs"
+++
