// What needs attention (docs/SCRIPTED_CAPABILITIES.md): the dashboard's items that are not
// fine. The verdicts are the sources' own words; this script orders them and judges nothing.

fn verdict(word) {
    switch word {
        "fail" | "failed" | "error" | "action" => "fail",
        "warn" | "warning" | "attention" | "degraded" => "warn",
        "ok" | "pass" | "passed" => "ok",
        _ => "unknown",
    }
}

// every object that carries a status word, with where it stands
fn collect(node, at, found) {
    if type_of(node) == "array" {
        let i = 0;
        for item in node {
            found = collect(item, at + "/" + i, found);
            i += 1;
        }
    } else if type_of(node) == "map" {
        if "status" in node && type_of(node.status) == "string" {
            let judged = verdict(node.status);
            if judged != "ok" {
                let detail = "";
                for key in ["value", "detail", "reason"] {
                    if detail == "" && key in node && node[key] != () { detail = "" + node[key]; }
                }
                let title = if "title" in node { "" + node.title } else { at };
                found[judged].push(#{ title: title, verdict: judged, detail: detail, at: at });
            }
        }
        for key in node.keys() {
            found = collect(node[key], at + "/" + key, found);
        }
    }
    found
}

fn run(input) {
    let most = if "most" in input { input.most } else { 50 };
    let read = cap("dashboard.overview", #{});
    if !read.ok {
        let item = #{ title: "dashboard.overview", verdict: "unknown", detail: read.error, at: "" };
        return #{ items: [item], left_out: 0 };
    }
    let found = collect(read.value, "", #{ fail: [], unknown: [], warn: [] });
    let items = found.fail + found.unknown + found.warn;
    let left_out = max(0, items.len() - most);
    items.truncate(most);
    #{ items: items, left_out: left_out }
}
