+++
title = "the-server-runs-on-an-async-stack — The server runs on tokio and axum: every route derived from the registry, every live stream on one WebSocket hub, reached in small delivered slices"
description = "The server runs on tokio and axum (ADR 0247). Its routes are a projection of the capability registry and the native-surface table, its OpenAPI and Swagger are derived from the same route table, its admission, deadline, origin and remote-caller rules are tower layers with the meaning they have today, and every live stream (executions, blackboard, monitor, dashboard and mesh overview) is a topic of one WebSocket hub that the UI, the Cockpit, the TUI and the CLI followers subscribe to. tiny_http and the hand-written WebSocket are gone."
weight = 124
template = "milestone.html"
[extra]
plan_id = "the-server-runs-on-an-async-stack"
source = ".ai/repo/project/milestones/the-server-runs-on-an-async-stack.yaml"
+++
