---
name: mj-watchdog
description: "Majordomus watchdog: Recover what is safe to repeat, escalate the rest; Record the state a carrier is in; Which waiting work is stalled."
argument-hint: "[request]"
---
<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: module:watchdog; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->

# Majordomus `watchdog`

The capabilities the Majordomus registry declares in its module `watchdog`. Choose the one that answers the request below — or, without one, the person's last request about `watchdog` — call it through its MCP tool, and report what it answers, as it answered:

$ARGUMENTS

| Capability | What it is | MCP tool | Command line | Effect |
|---|---|---|---|---|
| `watchdog.act` | Recover what is safe to repeat, escalate the rest | `majordomus_watchdog_act` | `majordomus watchdog act` | changes |
| `watchdog.carrier` | Record the state a carrier is in | `majordomus_watchdog_carrier` | `majordomus watchdog carrier` | changes |
| `watchdog.status` | Which waiting work is stalled | `majordomus_watchdog_status` | `majordomus watchdog status` | reads |

A capability that *changes* something runs only when the person asked for that change: call it once, and if it is refused or its outcome is not known, report that as it is and do not try again by another way. One that *reads* may be called whenever the request needs it.

Without the Majordomus MCP server attached, run the command line form from the repository root; `--help` shows its arguments. What each capability accepts and answers is defined once, in its declaration: `majordomus capabilities describe <id>`, or the MCP tool's own description. This file is derived from the registry and says nothing the declarations do not.
