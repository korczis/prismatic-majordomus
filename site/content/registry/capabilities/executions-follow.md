+++
title = "executions.follow"
description = "Follow, through this node, an execution a linked trusted runtime of this repository runs, so that a person on this computer watches it live (I4884, ADR 0244): this node reads it from that runtime over the mesh's signed relay (`mesh.link.relay`), from the last sequence it holds, round after round, believes only what that runtime signed, and serves it read-only on its own `executions.get`, `executions.events`, `executions.list` (`relayed`) and loopback `/events`, with the same events in the same order, and to the Implement panel of its own `/ui`. The links it answers name the runtime that runs it, and carry no cancel: a cancel, a start or a delivery is asked on that runtime, and `executions.cancel` here refuses a relayed execution by name. A restart of that runtime is followed through: the follower retries, finds it where its new card says, and resumes from its cursor. One follower per execution, at most 32 at once; following one already followed answers it again. Changes this process's memory only."
weight = 77
slug = "executions-follow"
[extra]
id = "executions.follow"
source = "apps/majordomus-cli/src/capability/builtin/executions.rs"
+++
