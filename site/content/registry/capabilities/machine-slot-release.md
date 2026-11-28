+++
title = "machine.slot.release"
description = "Give back the slot a process holds, and withdraw it from the queue if it waits; the next waiter is admitted on its next look. Compare-and-delete: only the slot whose owner record carries the given token, or names this host, the pid and its current start time, is removed, and only while its owner files are as read. A slot that names the pid for another holder is left and the answer says whose. Releasing a slot nobody holds answers `released: false` and changes nothing."
weight = 116
slug = "machine-slot-release"
[extra]
id = "machine.slot.release"
source = "apps/majordomus-cli/src/capability/builtin/machine_slot.rs"
+++
