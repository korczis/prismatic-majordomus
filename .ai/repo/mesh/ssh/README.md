---
schema: context/v1
id: ai.repo.mesh.ssh
kind: context
title: Mesh SSH access
description: The public keys that may log in to every node of the mesh and the nodes with their names, addresses and host keys; the trunk's copy is put in force on every node by `majordomus mesh ssh apply`, which the hub's hourly update runs.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 110
tracks: [apps/majordomus-cli/src/mesh/ssh.rs, docs/MESH.md]
children:
  require_contract: false
---

# Mesh SSH access

Who may log in to the mesh's machines, and which machines are which, said once (I5130):

- `keys/<label>.pub`: one OpenSSH public key per file, no options. Every node accepts it.
  Adding a file grants, deleting it revokes.
- `hosts/<name>.yaml` (`mesh-ssh-host/v1`): one node per file — the name it is dialled by
  (its tailnet name), its aliases, its mesh node id, the address it is dialled at, its other
  addresses, its login and its host public keys. The file's name is the node's name.

Only the trunk's copy is applied. A branch or an uncommitted file grants nothing; `majordomus
mesh ssh` lists it as pending. On each node, `majordomus mesh ssh apply` writes a managed
block into `~/.ssh/authorized_keys` and `~/.ssh/known_hosts`, the generated
`~/.ssh/config.d/majordomus-mesh` and one `Include` line at the top of `~/.ssh/config`, and
touches nothing outside them. The hub's hourly update runs it with `--fetch`, so a merged
file reaches every node within the hour.

To add a machine, run `majordomus mesh ssh enrol` on it, commit the two files it writes and
merge them. Everything here is public: a private key never belongs in this directory. The
manual is `docs/MESH.md`, section "SSH between the nodes". `keys/` and `hosts/` hold instances
of the two formats above, not sections of the layer, so they owe no contract of their own
(`children.require_contract: false`).
