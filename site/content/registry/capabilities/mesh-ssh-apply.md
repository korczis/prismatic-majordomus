+++
title = "mesh.ssh.apply"
description = "Write what mesh.ssh plans into this machine's ~/.ssh: the managed blocks of authorized_keys and known_hosts replaced (or added), config.d/majordomus-mesh rewritten, and one Include line at the top of config; every line outside the managed blocks stays as it was, a file keeps its mode (a new one is 0600), and a block opened and never closed is refused rather than guessed at. The hub's hourly update runs it with `fetch` after its own step, so a key merged to the trunk reaches every node within the hour. Offered on the command line alone: it writes the files that decide who logs in here."
weight = 150
slug = "mesh-ssh-apply"
[extra]
id = "mesh.ssh.apply"
source = "apps/majordomus-cli/src/capability/builtin/mesh.rs"
+++
