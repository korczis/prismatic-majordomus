// The intents that are being worked on come first, then the rest, each in the order the
// plan lists them.
fn ordered(all) {
    let live = all.filter(|i| i.stage == "executing" || i.stage == "verifying");
    live + all.filter(|i| i.stage != "executing" && i.stage != "verifying")
}

// A count from a source, which is never shown as a zero when the source did not answer.
fn counted(source, n) { if source == () { "not read" } else { `${n}` } }

fn project(data, subject) {
    let checkout = "not read";
    let branch = "not read";
    if data.repository != () {
        let git = data.repository.repository.git;
        let parts = data.repository.repository.root.split("/");
        checkout = parts[parts.len() - 1];
        branch = if git != () && git.branch != () { git.branch } else { "none" };
    }
    if data.intents == () || data.intents.intents.is_empty() {
        return #{
            headline: if data.intents == () { "The intents could not be read." }
                      else { "This repository declares no intent yet." },
            state: if data.intents == () { "unknown" } else { "idle" },
            facts: [#{ label: "Checkout", value: checkout }, #{ label: "Branch", value: branch }],
        };
    }
    let all = ordered(data.intents.intents);
    let shown = all[0];
    if subject != "" {
        let named = all.filter(|i| i.id == subject);
        if named.is_empty() { throw `no intent '${subject}'`; }
        shown = named[0];
    }

    let met = shown.satisfaction.filter(|c| c.met);
    let observed = [];
    if data.records != () && data.records.records != () {
        let id = shown.id;
        observed = data.records.records.filter(|r| r.kind == "observation" && r.task == id);
    }
    let records_note = if data.records == () { "The mesh records could not be read." }
        else if data.records.active != true { "This process runs no mesh, so it holds no observations." }
        else { "Nobody has recorded an observation about this intent." };

    let workers = if data.board == () { 0 } else { data.board.peers.filter(|p| p.attached).len() };

    #{
        headline: shown.title,
        state: shown.verdict.state,
        subject: shown.id,
        choices: all.map(|i| #{ id: i.id, title: i.title }),
        progress: #{ label: "Criteria met", done: met.len(), total: shown.satisfaction.len() },
        facts: [
            #{ label: "Checkout", value: checkout },
            #{ label: "Branch", value: branch },
            #{ label: "Stage", value: shown.stage },
            #{ label: "Milestones", value: `${shown.milestones.len()}` },
            #{ label: "Workers here", value: counted(data.board, workers) },
            #{ label: "Runs in progress", value: if data.runs == () { "not read" } else { `${data.runs.active}` } },
        ],
        sections: [
            #{
                title: "Observations",
                empty: records_note,
                items: observed.map(|r| #{ title: r.title, state: r.status }),
            },
            #{
                title: "Milestones",
                empty: "No milestone serves this intent yet.",
                items: shown.milestones.map(|m| #{
                    title: m.id,
                    state: if m.status == () { "missing" } else { m.status },
                }),
            },
            #{
                title: "Criteria",
                empty: "This intent declares no criterion.",
                items: shown.satisfaction.map(|c| #{
                    title: c.criterion,
                    detail: `${c.evidence}: ${c.state}`,
                    state: if c.met { "ok" } else { c.state },
                }),
            },
        ],
    }
}
