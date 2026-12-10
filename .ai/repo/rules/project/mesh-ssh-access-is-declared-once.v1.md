---
id: project.mesh-ssh-access-is-declared-once
version: 1
kind: rule
title: SSH between the mesh's machines is declared once in the repository and applied from the trunk alone
description: The public keys that may log in to every node and each node's names, addresses and host keys live under .ai/repo/mesh/ssh; every declared file parses and every node declares host keys; `majordomus mesh ssh apply` puts the trunk's copy in force inside managed blocks of ~/.ssh, and the hub's hourly update runs it.
statement: A key that may log in to a node of this mesh is a file `.ai/repo/mesh/ssh/keys/<label>.pub` holding one OpenSSH public key with no options, and a node is a file `.ai/repo/mesh/ssh/hosts/<name>.yaml` (mesh-ssh-host/v1) with plain names and addresses and at least one host key; every such file on the trunk is admitted by `mesh::ssh`, and one that is not fails this rule's test; only the trunk's copy is applied, never a branch or the working tree; `mesh ssh apply` writes nothing outside its managed blocks; the hub's update runs `mesh ssh apply --fetch` on every run; and no private key is read into, written to or named in the repository.
status: active
class: blocking
depends_on: [project.mesh-is-observation-not-authority@1]
tags: [mesh, ssh, security, operations]

x-majordomus:
  tests: [apps/majordomus-cli/src/mesh/ssh.rs]
---

# Rationale

On 2026-12-10 the owner's mesh monitor showed `host key unknown` and `key refused` for two
machines that were up, linked and accepted the shared key. SSH access lived in each machine's
hand-edited `~/.ssh`, so a renamed tailnet host, a new machine or a rotated key broke one
machine at a time and was found by whoever happened to dial it. The owner's order that day
was to keep the public keys in the repository, tightly integrated with the mesh command line,
loaded automatically, so that pushing a public key is all it takes (I5130).

# Required behaviour

1. The declaration is `.ai/repo/mesh/ssh/keys/*.pub` and `.ai/repo/mesh/ssh/hosts/*.yaml`;
   nothing else in a node's `~/.ssh` is written by Majordomus.
2. Every declared file of this repository is admitted: the test
   `the_repositorys_own_declaration_is_admitted` in `apps/majordomus-cli/src/mesh/ssh.rs`
   reads the tree and fails on a file `mesh::ssh` would refuse or a node without host keys.
3. What is applied is read from the trunk (its remote-tracking branch when there is one);
   a branch or the working tree is reported as pending and grants nothing.
4. `mesh ssh apply` replaces only its managed blocks and its own generated file, keeps a
   file's mode, refuses a block opened and never closed, and writes nothing on a second run.
5. The hub's update step runs `mesh ssh apply --fetch` on every run, so a merged change
   reaches every node within the hour.

# Verification

`cargo test --lib mesh::ssh`; on a node, `majordomus mesh ssh` exits 0.
