---
schema: context/v1
id: ai.repo.papers
kind: context
title: Papers
description: Long-form technical reports the owner maintains, each a source of record for a published artifact.
status: active
scope: subtree
providers: ["*"]
audience: [human, agent]
composition: extend
order: 100
---

# Papers

Long-form technical reports the owner maintains. Each paper is a Markdown source of record here;
its published, interactive view is a Claude artifact derived from this source (the source is
canonical, the artifact is the rendering). A paper is kept up to date as the work it describes
moves — the front-matter's `status` and the body track the real state, never an aspiration.

## Contract

- One file per paper, `<slug>.md`, with front-matter: `id`, `title`, `report_id` (e.g. MJ-TR-0257),
  `status`, `artifact` (the published URL), `related` (ADRs, intents, docs it derives from).
- The body is the paper. Figures that are interactive simulators (ECharts, p5) live in the
  artifact; the source describes each figure and what it lets the reader drive, so the artifact
  can be regenerated from the source.
- The published artifact is built on the owner's mandated stack — Flowbite Pro, Tailwind
  Typography, ECharts and p5.js (`~/.claude/skills/flowbite-pro`, `echarts-viz-layer`) — and the
  figures are simulators, not static pictures (owner order 2026-11-14).

## Current papers

- [`mj-tr-0257-fronting-a-home-origin.md`](mj-tr-0257-fronting-a-home-origin.md) — the
  Gigalixir-edge / proton-origin NAT-traversal fabric (ADR 0257).
