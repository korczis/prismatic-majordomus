+++
title = "Push a key, every machine opens"
description = "SSH access between the machines of a mesh lived in each machine's hand-edited ~/.ssh, and broke one machine at a time. How Majordomus now declares the keys and the nodes once in the repository, reads them from the trunk alone, and has every node put them in force by itself within the hour."
template = "page.html"
[extra]
lang = "en"
related = ["many-machines-one-journal/"]
[extra.translations]
cs = "pushni-klic-otevrou-se-vsechny-stroje/"
+++
{% raw %}

On the evening of 10 December 2026 the owner's mesh monitor listed six machines, every one of them linked and running the same release. Two rows carried a warning instead of their load: `host key unknown` for one MacBook, `key refused` for the iMac. Both machines were up, and both accepted the shared cluster key. The monitor had dialled them by their tailnet names, and the `~/.ssh` of the machine it ran on knew neither name.

Nothing was broken in the mesh itself. Its links are signed by node keys that the repository lists in `trust.allow`, and those were fine. What was broken was everything around it that reaches a machine with `ssh`: the monitor's probe, an offloaded build, a hub upgrade. That access lived in six hand-edited copies of `~/.ssh`, and each rename, new machine or rotated key broke one machine at a time, found by whoever happened to dial it. The owner's answer that evening was one line: keep the public keys in the repository, tightly integrated with the mesh command line, loaded automatically, so that pushing a public key is all it takes. Issue I5130 is what that line became.

## Two kinds of file

The repository now says it once, under `.ai/repo/mesh/ssh/`:

<div class="overflow-x-auto" tabindex="0">

| file | holds | effect |
|---|---|---|
| `keys/<label>.pub` | one OpenSSH public key, with no options | every node accepts it; deleting the file revokes it |
| `hosts/<name>.yaml` | a node's tailnet name, aliases, node id, address, other addresses, login and host public keys | every node knows its host keys under every name and address, and `ssh <name>` reaches it |

</div>


A file per key and a file per node is what makes "push a key" literal: granting is adding a file, revoking is deleting one, and a review sees exactly one change.

## Only the trunk grants

`majordomus mesh ssh` reads those files from the trunk, never from the working tree. A branch or an uncommitted key grants nothing; the command lists it as pending, so what a merge would grant or revoke is visible before it is merged. It is the rule the mesh already applies to its own declaration: a working tree may narrow trust and never widen it.

Each file is checked before it counts. A key must be one key of an accepted type whose body decodes to that type, with no options. A node's names and addresses may hold no wildcard, no space and nothing a configuration line could be broken out of with, and it must declare a host key. A file that fails is named with the reason and applies nothing.

## Four files, managed blocks

What the trunk implies for a machine is four files of its `~/.ssh`: a managed block in `authorized_keys`, a managed block in `known_hosts`, the generated `config.d/majordomus-mesh` with one `Host` per node, and one `Include` line at the top of `config`. `majordomus mesh ssh apply` writes them and touches nothing outside the blocks. A second apply writes nothing.

## Nobody logs in anywhere

Every node already runs the hub's hourly update. Its last step is now `majordomus mesh ssh apply --fetch`: it fetches the trunk and puts it in force. A key merged at noon is in every node's `authorized_keys` by one o'clock, and a node merged at noon is reachable by its name from every other node by then too. A new machine is declared by running `majordomus mesh ssh enrol` on it, which writes its host file and its public key, and by committing and merging those two files.

The Mesh screen of the UI draws the declaration as a graph of keys and nodes, with the keys-by-nodes matrix, the state of this machine's files and the next step under it. The manual is the section "SSH between the nodes" of the mesh documentation, and the rule that holds it is [project.mesh-ssh-access-is-declared-once](@/rules/project-mesh-ssh-access-is-declared-once-1.md).
{% endraw %}
