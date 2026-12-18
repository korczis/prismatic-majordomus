fn project(data, subject) {
    let closure = data.closure;
    let owed = [];
    let total = 0;
    if closure != () && closure.obligations != () {
        owed = closure.obligations.filter(|o| o.state != "discharged");
        total = closure.obligations.len();
    }
    let coverage = if data.rules == () { () } else { data.rules.coverage };
    let facts = [];
    if closure != () && closure.task != () { facts.push(#{ label: "Task", value: closure.task.task }); }
    if coverage != () {
        facts.push(#{ label: "Rules", value: `${coverage.rules}` });
        facts.push(#{ label: "Blocking", value: `${coverage.blocking}` });
        facts.push(#{ label: "Passing with evidence", value: `${coverage.passing}` });
    }
    #{
        headline: if closure == () { "The obligations could not be read." }
                  else if closure.task == () { "No task is active in this checkout." }
                  else if owed.is_empty() { "Nothing is owed." }
                  else { `${owed.len()} of ${total} obligations are still owed` },
        state: if closure == () { "unknown" }
               else if closure.task == () { "idle" }
               else if owed.is_empty() { "ok" }
               else { "owed" },
        progress: if total == 0 { () } else { #{ label: "Obligations met", done: total - owed.len(), total: total } },
        facts: facts,
        sections: [#{
            title: "Still owed",
            empty: if closure == () { "The obligations could not be read." }
                   else if closure.task == () { "No task is active, so nothing is asked." }
                   else { "Nothing is owed." },
            items: owed.map(|o| #{ title: o.title, detail: `Discharged by: ${o.discharged_by}`, state: o.state }),
        }],
    }
}
