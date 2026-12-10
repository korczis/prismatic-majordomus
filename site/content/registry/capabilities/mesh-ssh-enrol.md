+++
title = "mesh.ssh.enrol"
description = "Write this machine's host file — the name it is dialled by (its tailnet name unless given), its tailnet address, its other private addresses, its login, its mesh node id and its host public keys from /etc/ssh — and its operator public key (given, or the first default key under ~/.ssh) under .ai/repo/mesh/ssh, each checked as the trunk would read it before it is written; a key already declared under another label is not declared twice. Nothing is granted until the files are committed and merged. Offered on the command line alone: it reads this machine's host keys and writes the working tree."
weight = 151
slug = "mesh-ssh-enrol"
[extra]
id = "mesh.ssh.enrol"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
