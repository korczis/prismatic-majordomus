+++
title = "monitor.github"
description = "The monitor's GitHub source in this process: the `monitor.github` policy in force (each value with whether policy, the default or the clone set it), every repository's cached answer (age, TTL, stale or not, pull requests and runs), what it did since the process started (cache hits and misses, single-flight waits, gh calls by kind, rate-limited calls, fetches skipped under the budget floor or during a rate-limit backoff, finished runs' jobs kept), and the shared token's core and GraphQL budget as last read, with the last 120 readings. The floor is a local circuit breaker: the numbers are this process's, never the fleet's. Reads only; makes no GitHub call."
weight = 155
slug = "monitor-github"
[extra]
id = "monitor.github"
source = "apps/majordomus-cli/src/capability/builtin/monitor.rs"
+++
