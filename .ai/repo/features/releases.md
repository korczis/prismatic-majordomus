---
schema: feature/v1
id: releases
kind: feature
title: Landed work becomes a release whose version the contract decides and every surface offers
short_title: Releases
headline: The version a release takes is measured from the public contract, how long landed work has waited past the last release is a measurement every surface reads, and the site offers exactly the release that was published.
summary: The release module compares the capability registry of the last release with the tree, as contracts in both directions, and decides the minimum version; a workflow raises the declared version when the contract requires it and never tags; release.currency measures the landed work past the last release and how long it has waited; the changelog is one typed value nobody writes; and the site build derives the release it offers from the newest record and the published metadata, checked before the push and against the live site after it.
status: draft
weight: 125
domain: surfaces
featured: false
areas: [verification]
modules: [release]
kinds: [release-record]
rules: [project.the-version-is-measured, project.release-is-a-projection, project.the-site-offers-the-release-it-published]
docs: [docs/RELEASE.md, docs/DISTRIBUTION.md]
adrs: [adr-0051, adr-0131]
claims: [release-is-complete-or-absent, release-prerelease-channel]
related: [install, landing]
tags: [release, version, changelog, publication]
---

## What it does

`majordomus release analyze` measures the version the contract requires, `release bump` writes
it into the one place it is authored, `release changelog` renders the changelog from the
history, and `release.currency` answers whether the trunk's landed work is released: current,
owed, overdue past six hours, or unknown with why, read by the brief, doctor and the delivery
screen. The release a page of the site names is derived once by the site build and held to
`/releases/latest.json` and GitHub's newest release before the push and after the deploy.

## What it does not do

It does not tag: a tag is the release seat's decision, taken on the tagged commit's own green
`ci`. `release.currency` reports and refuses nothing. A release record still lands after its tag,
through a pull request of its own. ADR 0051 and 0131 are proposed; the feature stays a draft
until they are decided.
