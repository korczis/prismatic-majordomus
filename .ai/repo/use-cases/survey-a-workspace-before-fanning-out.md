---
id: survey-a-workspace-before-fanning-out
kind: use-case
title: 'Survey a directory of repositories before sending workers into it'
summary: 'Read every repository under a directory, its layer, its checkouts, the tasks active in them and whether origin answers, before the first branch is made anywhere.'
category: adoption
status: active
target: guaranteed
weight: 61
actors: [operator, agent]
difficulty: basic
commands: [workspace]
doctrines: []
claims: []
responsibilities: [state]
applications: []
---

# Situation

A coordinator has been asked to adopt, or to work across, a whole directory of repositories at once. Before a single worker is sent anywhere it has to know which repositories are already supervised and how, which primary checkouts hold somebody's uncommitted work, which are busy with another session's task, and which cannot be pushed from this session. Assembled by a loop written for the occasion, that picture misses exactly the fact that matters most: on 2026-11-25 such a loop over 22 repositories did not see another session's active task in one of them, and an agent made a branch and a worktree there anyway.

# What you run

- `workspace survey <dir> --no-probe`: one row per repository, read from git and from each checkout's own task record, with the step that moves it on
- `workspace survey <dir>`: the same, with every origin probed once, non-interactively and within a bound

# Scenario

```yaml
setup: workspace
given:
  - 'a directory with one supervised repository and one with no layer and an uncommitted file'
steps:
  - id: survey
    run: ['workspace', 'survey', 'ws', '--no-probe']
    note: 'nothing is written: git is asked with optional locks off, so not even an index is refreshed'
    expect:
      exit: 0
      stdout_contains: ['layer: tracked on the trunk', 'layer: absent', 'next: majordomus init on a branch in a worktree of its own', '2 repositories']
  - id: no-directory
    run: ['workspace', 'survey']
    note: 'the directory is the whole question, so there is no default'
    expect:
      exit: 2
      stdout_contains: ['name the directory to survey']
then:
  - 'every repository directly under the directory has one row, and a plain folder or a linked worktree has none of its own'
  - 'the repository with uncommitted work is told to be adopted on a branch of its own, never in its primary checkout'
  - 'a repository whose checkout holds an active task names the task and the session that opened it'
```

# Outcome

The fan-out starts from a reading rather than a guess. A repository busy with another session's task is left to it, a dirty primary checkout is adopted on a branch beside it, and a repository whose origin does not answer is planned as local commits that the owner pushes.
