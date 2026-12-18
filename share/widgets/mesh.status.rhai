// A count from a source, which is never shown as a zero when the source did not answer.
fn counted(source, n) { if source == () { "unread" } else { `${n}` } }

fn project(data, subject) {
    if data.mesh == () {
        return #{ headline: "The mesh could not be read.", state: "unknown" };
    }
    let machines = if data.peers == () || data.peers.machines == () { [] } else { data.peers.machines };
    let workers = if data.board == () { [] } else { data.board.peers.filter(|p| p.attached) };
    let tallies = data.mesh.tallies;
    #{
        headline: if data.mesh.active { `${counted(data.peers, machines.len())} machines, ${counted(data.board, workers.len())} workers here` }
                  else { "This process runs no mesh." },
        state: if data.mesh.active { "active" } else { "inactive" },
        facts: [
            #{ label: "Nodes present", value: if tallies == () { "not read" } else { `${tallies.present} of ${tallies.nodes}` } },
            #{ label: "Trust", value: if data.mesh.trust_policy == () { "not declared" } else { data.mesh.trust_policy } },
        ],
        sections: [
            #{
                title: "Machines",
                empty: if data.peers == () { "The machines could not be read." } else { "No machine is known." },
                items: machines.map(|m| {
                    let live = m.runtimes.filter(|r| r.liveness == "live" || r.liveness == "own");
                    #{
                        title: if m.local { `${m.name} (this machine)` } else { m.name },
                        detail: `${live.len()} of ${m.runtimes.len()} runtimes live`,
                        state: if live.is_empty() { "offline" } else { "live" },
                    }
                }),
            },
            #{
                title: "Workers on this checkout",
                empty: if data.board == () { "The board could not be read." } else { "Nobody is attached." },
                items: workers.map(|p| #{
                    title: if p.client == () { p.id } else { `${p.id} ${p.client.name}` },
                    detail: if p.announcement == () { "announced nothing" } else { p.announcement.intent },
                    state: "active",
                }),
            },
        ],
    }
}
