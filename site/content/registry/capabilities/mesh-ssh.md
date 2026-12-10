+++
title = "mesh.ssh"
description = "The keys that may log in to every node (`.ai/repo/mesh/ssh/keys/*.pub`) and the nodes with their names, addresses, logins and host keys (`.ai/repo/mesh/ssh/hosts/*.yaml`, mesh-ssh-host/v1), read from the trunk and never from the working tree (I5130); each declared file checked, a refused one named with why; what they imply for this machine's ~/.ssh — a managed block in authorized_keys and in known_hosts, a generated config.d/majordomus-mesh and the Include that reads it — and whether each file is current, drifted or missing; this machine's private keys whose public half is declared; the working tree's files that differ from the trunk, as pending; and the next step. Fails on a refused file or a file not current. With `fetch`, updates the trunk's remote-tracking branch first; otherwise changes nothing."
weight = 149
slug = "mesh-ssh"
[extra]
id = "mesh.ssh"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
