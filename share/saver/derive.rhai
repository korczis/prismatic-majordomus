// The saver's derivation (docs/SAVER.md): every source answer the saver read, in; the model
// its scenes draw, out.
//
// `sources` maps a source's name to what reading it came to:
//   #{ state: "ok", answer: <the capability's answer>, read_at: <unix>, took_ms: <ms> }
//   #{ state: "ok", signals: [<monitor signals>], ... }      for monitor.stream
//   `via` beside either: the checkout whose running server was asked, when it is another one
//   #{ state: "pending" | "unavailable" | "error", error: "<why>" }
// `now` is the Unix time of the reading: this script has no clock of its own.
//
// What it infers, and nothing else:
//   strands   every object of an answer that carries a verdict word (status, state, verdict,
//             and the mesh's presence and liveness),
//             worded by its own title, value and detail, with that verdict
//   bands     every such object whose value is a number; every map whose values are all
//             numbers (a tally: `{ ok: 6, warn: 2 }`), one band per key, coloured by the key
//             when the key is a verdict word; and the bus's signals counted by kind
//   wave      the bus's signals per minute over the last hour, newest last
//   ticker    the bus's newest signals, an action red, attention amber, the rest an event
//   mood      the worst verdict word among the strands, in the overview's order:
//             fail, then unknown, then warn, then ok
//   tempo     1 + the signals of the last ten minutes / 10: a busy bus is a faster screen
// One source yields at most 160 strands and 24 bands, so a large answer cannot crowd out
// the others.
// A word this script does not recognise is "unknown". Nothing is invented: a source that
// could not be read is a grey strand that says why.

fn verdict(word) {
    if type_of(word) != "string" { return "unknown"; }
    if word in ["ok", "pass", "passed", "success", "succeeded", "healthy",
                "present", "own", "live", "active"] { return "ok"; }
    if word in ["warn", "warning", "attention", "degraded", "absent", "expired"] { return "warn"; }
    if word in ["fail", "failed", "failure", "error", "action", "refused"] { return "fail"; }
    "unknown"
}

fn weight(v) {
    if v == "fail" { 3.0 } else if v == "warn" { 2.0 } else { 1.0 }
}

fn pad(n) {
    if n < 10 { "0" + n } else { "" + n }
}

fn clock(t) {
    let day = t % 86400;
    pad(day / 3600) + ":" + pad(day % 3600 / 60) + ":" + pad(day % 60)
}

fn clip(text, most) {
    if text.len() > most { text.sub_string(0, most) } else { text }
}

fn number(v) {
    let t = type_of(v);
    if t == "i64" { v.to_float() } else if t == "f64" { v } else { () }
}

fn word_of(node) {
    if "status" in node { return node["status"]; }
    if "state" in node { return node["state"]; }
    if "verdict" in node { return node["verdict"]; }
    // the mesh's words for a machine and for a runtime
    if "presence" in node { return node["presence"]; }
    if "liveness" in node { return node["liveness"]; }
    ()
}

fn label_of(node) {
    for key in ["title", "display_name", "name", "label", "summary", "id", "runtime", "kind"] {
        if key in node && type_of(node[key]) == "string" { return node[key]; }
    }
    ()
}

// Whether every value of a map is a number, and there is at least one.
fn tally(node) {
    if node.len() == 0 || node.len() > 24 { return false; }
    for key in node.keys() {
        if number(node[key]) == () { return false; }
    }
    true
}

// Called method-style on the model under construction, so the lists grow in place; `quota`
// is the strand count at which this source stops.
fn harvest(node, source, path, depth, quota) {
    if depth > 8 || this.strands.len() >= quota { return; }
    let t = type_of(node);
    if t == "map" && tally(node) {
        let name = path.split("/");
        let last = if name.len() > 0 { name[name.len() - 1] } else { source };
        for key in node.keys() {
            if this.bands.len() < this.band_quota {
                this.bands.push(#{ label: last + " " + key, value: number(node[key]), verdict: verdict(key) });
            }
        }
    } else if t == "map" {
        let word = word_of(node);
        if type_of(word) == "string" {
            let v = verdict(word);
            let label = label_of(node);
            let text = if label == () { source } else { label };
            let value = node["value"];
            let tv = type_of(value);
            if tv == "string" || tv == "i64" || tv == "f64" || tv == "bool" {
                text += ": " + value;
            } else if label == () {
                text += ": " + word;
            }
            if "detail" in node && type_of(node["detail"]) == "string" {
                text += " - " + clip(node["detail"], 160);
            }
            this.strands.push(#{ text: text, verdict: v, weight: weight(v), origin: source + path });
            let n = number(value);
            if n != () && label != () && this.bands.len() < this.band_quota {
                this.bands.push(#{ label: label, value: n, verdict: v });
            }
        }
        for key in node.keys() {
            let child = node[key];
            let ct = type_of(child);
            if ct == "map" || ct == "array" {
                this.harvest(child, source, path + "/" + key, depth + 1, quota);
            }
        }
    } else if t == "array" {
        let i = 0;
        for item in node {
            let it = type_of(item);
            if it == "map" || it == "array" {
                this.harvest(item, source, path + "/" + i, depth + 1, quota);
            }
            i += 1;
        }
    }
}

fn severity(s) {
    let w = if "severity" in s { s["severity"] } else { "" };
    if w == "action" { "fail" } else if w == "attention" { "warn" } else { "signal" }
}

fn bus(m, signals, now) {
    let sorted = signals.filter(|s| type_of(s) == "map" && "at" in s);
    sorted.sort(|a, b| b["at"] - a["at"]);
    let wave = [];
    wave.pad(60, 0.0);
    let recent = 0;
    let kinds = #{};
    for s in sorted {
        let age = now - s["at"];
        if age >= 0 && age < 3600 {
            let i = 59 - age / 60;
            wave[i] += 1.0;
        }
        if age >= 0 && age < 600 { recent += 1; }
        let kind = if "kind" in s { s["kind"] } else { "signal" };
        kinds[kind] = if kind in kinds { kinds[kind] + 1.0 } else { 1.0 };
        let summary = if "summary" in s { s["summary"] } else { kind };
        let source = if "source" in s { s["source"] } else { "bus" };
        if m.ticker.len() < 40 {
            m.ticker.push(#{ text: clock(s["at"]) + " " + source + " " + summary, verdict: severity(s) });
        }
        if m.strands.len() < 400 {
            m.strands.push(#{ text: source + " " + summary, verdict: severity(s), weight: 0.5,
                              origin: "monitor.stream" });
        }
    }
    for kind in kinds.keys() {
        m.bands.push(#{ label: kind, value: kinds[kind], verdict: "signal" });
    }
    m.wave = wave;
    m.wave_label = "monitor.stream: signals per minute, the last hour";
    m.tempo = 1.0 + recent.to_float() / 10.0;
    m
}

fn derive(sources, now) {
    let m = #{ mood: "unknown", tempo: 1.0, strands: [], bands: [], wave: [], wave_label: "",
               ticker: [], provenance: [], band_quota: 0 };
    for name in sources.keys() {
        let s = sources[name];
        let state = if "state" in s { s["state"] } else { "unknown" };
        if state == "ok" {
            let took = if "took_ms" in s { " in " + s["took_ms"] + "ms" } else { "" };
            let at = if "read_at" in s { " read " + clock(s["read_at"]) } else { "" };
            let via = if "via" in s { " through " + s["via"] } else { "" };
            m.provenance.push(#{ text: name + at + took + via, verdict: "ok" });
            if "signals" in s {
                m = bus(m, s["signals"], now);
            } else if "answer" in s {
                m.band_quota = m.bands.len() + 24;
                m.harvest(s["answer"], name, "", 0, m.strands.len() + 160);
            }
        } else {
            let why = if "error" in s { s["error"] } else { state };
            let text = name + ": " + why;
            m.provenance.push(#{ text: text, verdict: "unknown" });
            m.strands.push(#{ text: text, verdict: "unknown", weight: 1.0, origin: name });
        }
    }
    if m.wave.is_empty() {
        // no bus: the wave is the verdicts themselves, fail high, ok low, unknown a gap of zero
        for s in m.strands {
            let v = s.verdict;
            m.wave.push(if v == "fail" { 1.0 } else if v == "warn" { 0.6 } else if v == "ok" { 0.2 } else { 0.0 });
        }
        m.wave_label = "the verdicts of " + m.strands.len() + " strands: fail high, ok low, unknown zero (no bus)";
    }
    let words = m.strands.filter(|s| s.verdict != "signal").map(|s| s.verdict);
    m.mood = if words.is_empty() { "unknown" }
        else if "fail" in words { "fail" }
        else if "unknown" in words { "unknown" }
        else if "warn" in words { "warn" }
        else { "ok" };
    m.remove("band_quota");
    m
}
