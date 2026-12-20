//! `majordomus serve` as a client sees it: a child process on a loopback port, real
//! requests, the OpenAPI document, the Swagger shell, capability operations, errors, and
//! the same answer from HTTP and MCP for the same capability.

// claims: mcp-uri-resolution

mod common;

use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::process::Stdio;

use common::{rule, without_observation_times, Fixture, Served};
use serde_json::{json, Value};

#[test]
fn openapi_docs_and_one_operation_over_a_real_socket() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);
    assert!(
        s.address.starts_with("127.0.0.1:"),
        "loopback by default: {}",
        s.address
    );

    let (status, index) = s.get("/");
    assert_eq!(status, 200);
    let mount = |id: &str| {
        index["surfaces"]
            .as_array()
            .expect("the index lists the surfaces")
            .iter()
            .find(|s| s["id"] == id)
            .map(|s| s["path"].as_str().unwrap_or_default().to_string())
    };
    assert_eq!(mount("openapi").as_deref(), Some("/openapi.json"));
    assert_eq!(mount("swagger").as_deref(), Some("/swagger"));

    let (status, doc) = s.get("/openapi.json");
    assert_eq!(status, 200);
    assert_eq!(doc["openapi"], "3.1.0");
    let ops: Vec<&Value> = doc["paths"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|m| m.as_object().unwrap().values())
        .collect();
    let ids: BTreeSet<&str> = ops
        .iter()
        .map(|o| o["operationId"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), ops.len());
    assert!(ids.contains("objects.get") && ids.contains("capabilities.list"));
    assert!(ops
        .iter()
        .all(|o| o["responses"]["200"].is_object() && o["x-majordomus-id"].is_string()));
    assert!(common::openapi_refs_resolve(&doc).is_empty());
    assert!(
        !doc.to_string().contains(f.root().to_str().unwrap()),
        "the document carries the checkout path"
    );

    let (status, headers, html) = s.request("GET", "/swagger", None);
    assert_eq!(status, 200);
    assert!(headers
        .iter()
        .any(|(k, v)| k == "content-type" && v.starts_with("text/html")));
    assert!(html.contains("url: \"/openapi.json\""), "{html}");
    assert!(html.contains("swagger-ui-dist@"));
    assert!(
        !html.contains("\"paths\""),
        "the shell embeds no specification"
    );

    let (status, list) = s.get("/api/v1/objects?kind=rule");
    assert_eq!(status, 200);
    assert_eq!(list["count"], 1);
    assert_eq!(list["objects"][0]["id"], "rule.project.alpha@1");

    let (status, got) = s.get("/api/v1/object?uri=majordomus://rule/project.alpha@1");
    assert_eq!(status, 200);
    assert_eq!(got["content"], rule("project.alpha", 1, "Alpha"));
    assert_eq!(
        got["provenance"]["path"],
        ".ai/repo/rules/project/alpha.v1.md"
    );

    let (status, caps) = s.get("/api/v1/capabilities?kind=query");
    assert_eq!(status, 200);
    assert!(caps["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == "objects.get"));
    let (status, one) = s.get("/api/v1/capability?id=rule.project.alpha@1");
    assert_eq!(status, 200);
    assert_eq!(one["kind"], "resource");
    assert_eq!(
        one["exposure"]["mcp"]["resource"]["uri"],
        "majordomus://rule/project.alpha@1"
    );
    assert!(one["exposure"].get("http").is_none());

    let (status, repo) = s.get("/api/v1/repository");
    assert_eq!(status, 200);
    assert_eq!(repo["state"], "ok");
    // the route count is the registry's, never a number written here
    let (_, caps) = s.get("/api/v1/capabilities?exposure=http");
    assert_eq!(
        repo["capabilities"]["http_routes"],
        caps["capabilities"].as_array().unwrap().len()
    );

    // the object route resolves the repository URI to repository.info, as MCP does
    let (status, doc) = s.get("/api/v1/object?uri=majordomus://repository");
    assert_eq!(status, 200, "{doc}");
    assert_eq!(doc["source"], "builtin");
    assert_eq!(doc["id"], "repository.info");
    assert_eq!(doc["identity"], "repository");
    assert_eq!(doc["media_type"], "application/json");
    assert_eq!(
        doc["answer"], repo,
        "the same report the repository route answers"
    );
    let parsed: Value = serde_json::from_str(doc["content"].as_str().unwrap()).unwrap();
    assert_eq!(parsed, repo, "and its text parses back to it");
    assert_eq!(got["source"], "declarative");
}

#[test]
fn errors_are_typed_and_the_server_survives_them() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);
    let (status, v) = s.get("/api/v1/object");
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (400, Some("invalid_input"))
    );
    let (status, v) = s.get("/api/v1/object?uri=majordomus://rule/none@1");
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (404, Some("not_found"))
    );
    let (status, v) = s.get("/api/v1/objects?bogus=1");
    assert_eq!(status, 400);
    assert!(v["error"]["message"].as_str().unwrap().contains("bogus"));
    let (status, v) = s.get("/api/v1/search?query=x&limit=abc");
    assert_eq!(status, 400);
    assert!(v["error"]["message"].as_str().unwrap().contains("limit"));
    let (status, v) = s.get("/api/v1/search?query=%20");
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (422, Some("refused"))
    );
    let (status, v) = s.get("/api/v1/capability?id=nope.x");
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (404, Some("not_found"))
    );
    let (status, _) = s.get("/nope");
    assert_eq!(status, 404);
    let (status, _, _) = s.request("POST", "/api/v1/objects", Some("{}"));
    assert_eq!(status, 405);
    let (status, _, _) = s.request("DELETE", "/api/v1/objects", None);
    assert_eq!(status, 405);
    // still alive
    let (status, _) = s.get("/api/v1/repository");
    assert_eq!(status, 200);
}

/// One MCP tools/call over stdio, returning structuredContent.
fn mcp_call(cwd: &std::path::Path, tool: &str, args: Value) -> Value {
    let mut child = common::majordomus()
        .arg("mcp")
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } } })).unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": tool, "arguments": args } })).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let frames: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    frames[1]["result"]["structuredContent"].clone()
}

/// The editor projection is one value on every machine surface, and it reads the repository
/// it is asked about: a hand-written Antigravity rule without a `trigger`, which the product
/// discards without a word, is a finding over MCP exactly as it is over HTTP.
#[test]
fn the_editor_projection_answers_over_mcp_as_over_http() {
    let f = Fixture::new();
    f.write(".agents/rules/plain.md", "# a rule with no front matter\n");
    let s = Served::start(&f.root(), &[]);

    let (status, via_http) = s.get("/api/v1/editors");
    assert_eq!(status, 200, "{via_http}");
    let via_mcp = mcp_call(&f.root(), "majordomus_editors", json!({}));
    assert_eq!(via_http, via_mcp, "HTTP and MCP must not be two opinions");

    assert_eq!(via_mcp["schema"], "majordomus/editor-projection/v1");
    let adapters: Vec<&str> = via_mcp["adapters"]
        .as_array()
        .expect("adapters")
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect();
    assert_eq!(adapters, ["antigravity", "claude-code", "zed"]);
    let discarded = via_mcp["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .find(|d| d["code"] == "antigravity-rule-discarded")
        .unwrap_or_else(|| panic!("the rule without a trigger is not reported: {via_mcp}"));
    assert_eq!(discarded["path"], ".agents/rules/plain.md");
    assert!(
        !via_mcp.to_string().contains(f.root().to_str().unwrap()),
        "the answer carries the checkout path"
    );
}

/// What was deployed is one value on every machine surface, and a repository nobody has
/// asked the forge about says so over MCP exactly as over HTTP, with the command that asks.
#[test]
fn what_was_deployed_answers_over_mcp_as_over_http() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);
    let (status, via_http) = s.get("/api/v1/deployments/observed");
    assert_eq!(status, 200, "{via_http}");
    let via_mcp = mcp_call(&f.root(), "majordomus_deployments_observed", json!({}));
    assert_eq!(via_http, via_mcp, "HTTP and MCP must not be two opinions");
    assert_eq!(via_mcp["observed"], false);
    assert!(
        via_mcp["reason"].as_str().unwrap().contains("served forge"),
        "{via_mcp}"
    );
    assert_eq!(via_mcp["deployments"], json!([]));
}

/// The release analysis is one value, and every machine surface renders that one.
///
/// The whole subsystem rests on there being a single verdict: if HTTP and MCP could answer
/// differently, the gate's refusal and the Cockpit's badge would be two opinions again,
/// which is the defect ADR 0051 removed. The fixture has published nothing, so the honest
/// answer is a refusal with a reason — and the two surfaces must agree on *that* too, which
/// is the case a happy-path comparison would never reach.
#[test]
fn the_release_analysis_is_one_value_on_every_surface() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);

    let (status, via_http) = s.get("/api/v1/release/analysis");
    let via_mcp = mcp_call(&f.root(), "majordomus_release_analysis", json!({}));

    if status == 200 {
        assert_eq!(
            via_http, via_mcp,
            "HTTP and MCP must not be two opinions about one contract"
        );
        // A repository that has published something: the plan is the canonical shape, and
        // the fields the gate and the Cockpit read are the ones declared.
        for field in [
            "policy",
            "baseline",
            "declared_version",
            "implied",
            "required",
            "declared",
            "required_version",
            "status",
            "breaking",
            "changes",
            "commits",
        ] {
            assert!(
                via_http.get(field).is_some(),
                "the plan is missing `{field}`: {via_http}"
            );
        }
        assert_eq!(via_http["policy"]["schema"], "majordomus/version-policy/v1");
    } else {
        // A repository with no release cannot be measured, and says so rather than
        // answering with an empty diff that would read as "nothing changed" — the false
        // negative this subsystem exists to refuse. Both surfaces must refuse together:
        // `mcp_call` yields structured content only for a result, so a null here is the
        // MCP refusal, and an object would mean MCP answered where HTTP would not.
        let text = via_http["error"]["message"].as_str().unwrap_or_default();
        assert!(
            text.contains("published nothing"),
            "a refusal must name what was missing rather than blaming the clone: {via_http}"
        );
        assert!(
            via_mcp.is_null(),
            "HTTP refused and MCP answered; one contract, two verdicts: {via_mcp}"
        );
    }
}

#[test]
fn mcp_and_http_answer_the_same_capability_with_the_same_result() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);
    let via_http = s.get("/api/v1/object?uri=majordomus://prompt/continue").1;
    let via_mcp = mcp_call(
        &f.root(),
        "majordomus_get",
        json!({ "uri": "majordomus://prompt/continue" }),
    );
    assert_eq!(via_http, via_mcp);
    let via_http = s.get("/api/v1/object?uri=majordomus://repository").1;
    let via_mcp = mcp_call(
        &f.root(),
        "majordomus_get",
        json!({ "uri": "majordomus://repository" }),
    );
    assert_eq!(
        via_http, via_mcp,
        "the repository URI resolves alike on both"
    );
    let via_http = s.get("/api/v1/search?query=resume&limit=5").1;
    let via_mcp = mcp_call(
        &f.root(),
        "majordomus_search",
        json!({ "query": "resume", "limit": 5 }),
    );
    assert_eq!(via_http, via_mcp);
    let via_http = s.get("/api/v1/capability?id=objects.search").1;
    let via_mcp = mcp_call(
        &f.root(),
        "majordomus_capability",
        json!({ "id": "objects.search" }),
    );
    assert_eq!(via_http, via_mcp);
}

/// One MCP session over stdio: every request in order, then end of input. The responses
/// are returned keyed by their id.
fn mcp_session(
    cwd: &std::path::Path,
    requests: &[Value],
) -> std::collections::BTreeMap<u64, Value> {
    let mut child = common::majordomus()
        .args(["mcp", "--standalone"])
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, "{}", json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "0" } } })).unwrap();
        for r in requests {
            writeln!(stdin, "{r}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).expect("a JSON frame"))
        .map(|v| (v["id"].as_u64().expect("a numbered response"), v))
        .collect()
}

/// The claim `mcp-uri-resolution`, over the real executables: for a file of the layer, for
/// `majordomus://repository` and for a URI nothing projects, the MCP resource read, the
/// `majordomus_get` tool and `GET /api/v1/object` give the same answer — the same document
/// from the tool and the route, the same text and media type from the read, and "not found"
/// from all three for the unknown URI.
#[test]
fn a_uri_resolves_alike_through_the_resource_read_the_get_tool_and_the_object_route() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);
    let (_, report) = s.get("/api/v1/repository");
    let uris = [
        "majordomus://rule/project.alpha@1",
        "majordomus://repository",
        "majordomus://rule/none@1",
    ];
    let mut requests = Vec::new();
    for (i, uri) in uris.iter().enumerate() {
        let base = 10 * (i as u64 + 1);
        requests.push(json!({ "jsonrpc": "2.0", "id": base + 1, "method": "resources/read", "params": { "uri": uri } }));
        requests.push(json!({ "jsonrpc": "2.0", "id": base + 2, "method": "tools/call", "params": { "name": "majordomus_get", "arguments": { "uri": uri } } }));
    }
    let frames = mcp_session(&f.root(), &requests);

    for (i, uri) in uris.iter().enumerate() {
        let base = 10 * (i as u64 + 1);
        let read = &frames[&(base + 1)];
        let got = &frames[&(base + 2)]["result"];
        let (status, routed) = s.get(&format!("/api/v1/object?uri={uri}"));
        if *uri == "majordomus://rule/none@1" {
            assert_eq!(
                (status, routed["error"]["code"].as_str()),
                (404, Some("not_found")),
                "the object route: {routed}"
            );
            assert_eq!(read["error"]["code"], -32002, "resources/read: {read}");
            assert_eq!(got["isError"], true, "majordomus_get: {got}");
            assert!(
                got["content"][0]["text"]
                    .as_str()
                    .unwrap_or_default()
                    .contains(uri),
                "majordomus_get names the URI it could not find: {got}"
            );
            continue;
        }
        assert_eq!(status, 200, "{uri}: {routed}");
        assert_eq!(got["isError"], false, "{uri}: {got}");
        // the MCP session is another process, which read the repository at its own time
        let unobserved = |v: &Value| without_observation_times(&v.to_string());
        assert_eq!(
            unobserved(&got["structuredContent"]),
            unobserved(&routed),
            "{uri}: majordomus_get and the object route give different documents"
        );
        let contents = &read["result"]["contents"][0];
        assert_eq!(contents["uri"], *uri);
        assert_eq!(
            unobserved(&contents["text"]),
            unobserved(&routed["content"]),
            "{uri}: resources/read returns other text than the object route"
        );
        assert_eq!(
            contents["mimeType"], routed["media_type"],
            "{uri}: resources/read and the object route disagree on the media type"
        );
        if *uri == "majordomus://repository" {
            assert_eq!(routed["source"], "builtin");
            assert_eq!(routed["id"], "repository.info");
            assert_eq!(routed["media_type"], "application/json");
            assert_eq!(routed["answer"], report, "the answer is repository.info's");
            let text: Value = serde_json::from_str(contents["text"].as_str().unwrap())
                .expect("resources/read returns the report as a JSON document");
            assert_eq!(unobserved(&text), unobserved(&report));
        } else {
            assert_eq!(routed["source"], "declarative");
            assert_eq!(contents["text"], rule("project.alpha", 1, "Alpha"));
        }
    }
}

#[test]
fn a_declarative_object_added_to_the_repository_reaches_http_and_introspection_untouched() {
    let f = Fixture::new();
    f.write(
        ".ai/repo/rules/project/beta.v1.md",
        &rule("project.beta", 1, "Beta"),
    );
    f.commit("beta");
    let s = Served::start(&f.root(), &[]);
    let (_, list) = s.get("/api/v1/objects?kind=rule");
    assert_eq!(list["count"], 2);
    let (_, cap) = s.get("/api/v1/capability?id=rule.project.beta@1");
    assert_eq!(
        cap["provenance"]["path"],
        ".ai/repo/rules/project/beta.v1.md"
    );
    assert_eq!(
        cap["exposure"]["mcp"]["resource"]["uri"],
        "majordomus://rule/project.beta@1"
    );
    let (_, doc) = s.get("/openapi.json");
    assert!(
        !doc.to_string().contains("project.beta"),
        "a resource declares no HTTP route and gets none"
    );
    let (code, out, _) = common::run_in(
        &f.root(),
        &[
            "capabilities",
            "list",
            "--kind",
            "resource",
            "--format",
            "json",
        ],
        "",
    );
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert!(v["capabilities"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == "rule.project.beta@1"));
}

#[test]
fn serving_from_a_nested_directory_finds_the_same_root_and_writes_nothing() {
    let f = Fixture::new();
    let nested = f.path("docs");
    let before = f.snapshot();
    let s = Served::start(&nested, &[]);
    let (_, repo) = s.get("/api/v1/repository");
    assert_eq!(repo["repository"]["root"], f.root().to_str().unwrap());
    let _ = s.get("/openapi.json");
    let (status, _, _) = s.request("GET", "/swagger", None);
    assert_eq!(status, 200);
    let mut s = s;
    assert_eq!(s.stop(), 0, "closing stdin ends the server with 0");
    assert_eq!(f.snapshot(), before);
}

#[test]
fn outside_a_repository_serve_refuses_with_exit_12() {
    let f = Fixture::plain_dir();
    let (code, out, err) = common::run_in(&f.root(), &["serve", "--port", "0"], "");
    assert_eq!(code, 12, "{err}");
    assert!(out.is_empty());
}

#[test]
fn a_surface_answers_its_own_mount_and_nothing_invents_a_route_under_it() {
    let f = Fixture::new();
    // the documentation surface is discovered from the site's own configuration; without
    // one this repository has no site and no /docs to serve
    f.write("site/config.toml", "base_url = \"/\"\n");
    let s = Served::start(&f.root(), &[]);

    // one path is one path: a single-route surface owns its mount and nothing below it
    for (path, status) in [
        ("/swagger", 200),
        ("/swagger/", 200),
        ("/swagger/anything", 404),
        ("/openapi.json", 200),
        ("/openapi.json/more", 404),
        ("/", 200),
        ("/nothing-declares-this", 404),
    ] {
        let (got, _, body) = s.request("GET", path, None);
        assert_eq!(got, status, "GET {path}: {body}");
    }

    // a prefix surface owns its subtree, and the documentation mount does not swallow the
    // routes beside it
    let (status, _, _) = s.request("GET", "/api/v1/health", None);
    assert_eq!(status, 200);
    let (status, _, body) = s.request("GET", "/docs/", None);
    assert_eq!(
        status, 503,
        "the documentation is not built in a fresh fixture: {body}"
    );
    assert!(body.contains("scripts/site-build --serve"), "{body}");
    assert!(
        !body.contains("swagger"),
        "/docs is documentation, never the viewer: {body}"
    );
}

/// The crate's rustdoc through the whole server: discovered because the crate exists,
/// answered with what to run while it is not built, and once built served whole — the
/// landing page, the crate's page, the hashed stylesheet, script and font under
/// `static.files/`, and the redirect stub rustdoc names after a macro with its `!` —
/// each with the content type a browser needs to use it.
#[test]
fn the_crates_rustdoc_is_served_whole_under_its_own_mount() {
    let f = Fixture::new();
    f.write(
        "apps/majordomus-cli/Cargo.toml",
        "[package]\nname = \"fixture\"\n",
    );
    f.write(
        "apps/majordomus-cli/src/lib.rs",
        "//! the fixture's crate\n",
    );

    {
        let s = Served::start(&f.root(), &[]);
        let (status, _, body) = s.request("GET", "/rustdoc/", None);
        assert_eq!(status, 503, "an unbuilt reference says so: {body}");
        assert!(body.contains("scripts/rust-check --doc"), "{body}");
    }

    let tree = [
        ("index.html", "<!DOCTYPE html><title>landing</title>"),
        ("static.files/a.css", "body{}"),
        ("static.files/b.js", "var b;"),
        ("static.files/c.woff2", "wOF2"),
        (
            "majordomus_cli/index.html",
            "<!DOCTYPE html><title>majordomus_cli - Rust</title>",
        ),
        (
            "majordomus_cli/macro.m!.html",
            "<meta http-equiv=\"refresh\" content=\"0;URL=macro.m.html\">",
        ),
        (
            "surface.json",
            r#"{"schema":"web-surface/v1","id":"rustdoc","mount":"/rustdoc","built_from":"abc"}"#,
        ),
    ];
    for (file, body) in tree {
        f.write(&format!("target/web/rustdoc/{file}"), body);
    }
    let s = Served::start(&f.root(), &[]);
    for (path, media, says) in [
        ("/rustdoc/", "text/html; charset=utf-8", "landing"),
        (
            "/rustdoc/static.files/a.css",
            "text/css; charset=utf-8",
            "body{}",
        ),
        (
            "/rustdoc/static.files/b.js",
            "text/javascript; charset=utf-8",
            "var b;",
        ),
        ("/rustdoc/static.files/c.woff2", "font/woff2", "wOF2"),
        (
            "/rustdoc/majordomus_cli/index.html",
            "text/html; charset=utf-8",
            "majordomus_cli - Rust",
        ),
        (
            "/rustdoc/majordomus_cli/macro.m!.html",
            "text/html; charset=utf-8",
            "URL=macro.m.html",
        ),
    ] {
        let (status, headers, body) = s.request("GET", path, None);
        assert_eq!(status, 200, "GET {path}: {body}");
        assert!(
            headers
                .iter()
                .any(|(k, v)| k == "content-type" && v == media),
            "GET {path} is not {media}: {headers:?}"
        );
        assert!(body.contains(says), "GET {path}: {body}");
    }
    // the mount without its slash would resolve every relative link one level too high
    let (status, headers, _) = s.request("GET", "/rustdoc", None);
    assert_eq!(status, 308);
    assert!(
        headers
            .iter()
            .any(|(k, v)| k == "location" && v == "/rustdoc/"),
        "{headers:?}"
    );
    // and allowing `!` let nothing out of the directory
    f.write("target/web/secret!.html", "<b>outside</b>");
    for hostile in [
        "/rustdoc/../secret!.html",
        "/rustdoc/majordomus_cli/../../secret!.html",
        "/rustdoc/%2e%2e/secret!.html",
        "/rustdoc/!/../../secret!.html",
    ] {
        let (status, _, body) = s.request("GET", hostile, None);
        assert!(
            status == 400 || status == 404,
            "GET {hostile} answered {status}: {body}"
        );
        assert!(!body.contains("outside"), "GET {hostile}: {body}");
    }
}

#[test]
fn head_is_answered_and_a_bad_kind_filter_is_an_invalid_input() {
    let f = Fixture::new();
    let s = Served::start(&f.root(), &[]);
    let (status, headers, body) = s.request("HEAD", "/swagger", None);
    assert_eq!(status, 200);
    assert!(headers
        .iter()
        .any(|(k, v)| k == "content-type" && v.starts_with("text/html")));
    assert!(body.is_empty(), "a HEAD carries no body");
    let (status, v) = s.get("/api/v1/objects?kind=clam");
    assert_eq!(
        (status, v["error"]["code"].as_str()),
        (400, Some("invalid_input"))
    );
    assert!(
        v["error"]["message"].as_str().unwrap().contains("rule"),
        "names the kinds present: {v}"
    );
    // the document is rendered once per process and served identically afterwards
    let (_, a) = s.get("/openapi.json");
    let (_, b) = s.get("/openapi.json");
    assert_eq!(a, b);
    assert_eq!(
        a["jsonSchemaDialect"],
        "https://spec.openapis.org/oas/3.1/dialect/base"
    );
}

#[test]
fn with_stdin_at_dev_null_the_server_keeps_running() {
    let f = Fixture::new();
    let mut child = common::majordomus()
        .args(["serve", "--port", "0"])
        .current_dir(f.root())
        .env("MAJORDOMUS_LOG", "info")
        .env("MAJORDOMUS_SHARE", common::dist_share())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut lines = std::io::BufReader::new(stderr).lines();
    let mut address = None;
    for line in lines.by_ref() {
        let line = line.unwrap();
        if let Some(rest) = line.split("listening on http://").nth(1) {
            address = Some(rest.split_whitespace().next().unwrap().to_string());
            break;
        }
    }
    let address = address.expect("bound");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        child.try_wait().unwrap().is_none(),
        "the server exited on /dev/null stdin"
    );
    let mut stream = std::net::TcpStream::connect(&address).unwrap();
    stream
        .write_all(
            format!("GET / HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .unwrap();
    let mut raw = String::new();
    std::io::Read::read_to_string(&mut stream, &mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 200"), "{raw}");
    child.kill().unwrap();
    let _ = child.wait();
}

/// Every route the registry puts on the wire, replayed over a real socket with the
/// capability's own benchmark cases, bound the way a client would send them; and the
/// document's examples are exactly those cases. Driven by the registry: a route added
/// tomorrow is replayed tomorrow, and a case the document does not show is a failure here.
#[test]
fn every_route_answers_its_benchmark_cases_and_the_document_shows_them() {
    use majordomus_cli::capability::{CapabilityKind, CaseContext, HttpMethod};
    use majordomus_cli::http::Request;

    let f = Fixture::new();
    // The shared fixture holds no skill, and `skills.explain` of a skill that does not exist
    // is a 404 like any other unknown id; its case provider then names an absent one. One
    // draft skill gives the route an object to explain, as the fixture's own deployment and
    // knowledge records do for theirs, without owing the evidence an active skill would.
    let sources = std::fs::read_to_string(f.path(".ai/repo/knowledge/sources.yaml")).unwrap();
    f.write(
        ".ai/repo/knowledge/sources.yaml",
        &format!(
            "{sources}\n  - id: skill\n    kind: skill\n    discovery: vcs\n    pathspec: ':(glob).ai/repo/skills/*/SKILL.md'\n    required: false\n"
        ),
    );
    f.write(
        ".ai/repo/skills/fixture-skill/SKILL.md",
        "---\nschema: skill/v1\nid: fixture-skill\nversion: 1\ntitle: The fixture's skill\ndescription: A skill the route replay can explain.\nstatus: draft\n---\n# Purpose\n\nGive the route an object.\n\n# Procedure\n\n1. Read it.\n\n# Output\n\nThe answer.\n",
    );
    f.commit("a skill for skills.explain to explain");
    let app = common::load_app(&f);
    let ctx = app.context.clone();
    let s = Served::start(&f.root(), &[]);
    let (_, doc) = s.get("/openapi.json");

    let cases = CaseContext { index: &ctx.index };
    let mut replayed = 0;
    for c in ctx.registry.iter() {
        let Some(http) = &c.exposure.http else {
            continue;
        };
        let op = &doc["paths"][&http.path][http.method.as_str().to_lowercase()];
        assert!(
            op.is_object(),
            "{}: {} {} is in the document",
            c.id,
            http.method.as_str(),
            http.path
        );
        // the document's parameters are exactly the input's properties, case by case and
        // capability by capability: a GET binds every top-level property and nothing else.
        // The document said `devcontext.compile` took no parameter at all while the route
        // bound nine, because the input is a `#[serde(transparent)]` newtype and the
        // projection read the `$ref` at the root instead of the type it refers to. A
        // capability with no case would have hidden that below, so it is checked here.
        if http.method == HttpMethod::Get {
            let documented: Vec<String> = op["parameters"]
                .as_array()
                .unwrap_or_else(|| panic!("{}: a GET operation lists its parameters", c.id))
                .iter()
                .map(|p| p["name"].as_str().unwrap_or_default().to_string())
                .collect();
            let declared: Vec<String> = c
                .input
                .properties()
                .0
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            assert_eq!(
                documented, declared,
                "{}: the documented parameters are the input's properties",
                c.id
            );
        }
        let provider = ctx
            .registry
            .cases(c.id.as_str())
            .unwrap_or_else(|| panic!("{}: an executable on the wire has a case provider", c.id));
        let inputs = provider(&cases);
        if matches!(
            c.benchmark,
            majordomus_cli::capability::BenchmarkPolicy::Waived { .. }
        ) {
            // a waiver is the declaration that this capability has no case to run in a
            // loop; the coverage projection reports it, and it is not a route defect
            continue;
        }
        assert!(
            !inputs.is_empty(),
            "{}: at least one case in this repository",
            c.id
        );
        for case in &inputs {
            let request = Request::bind(http.method, &http.path, &case.input);
            let body = (http.method == HttpMethod::Post)
                .then(|| String::from_utf8(request.body.clone()).unwrap());
            let (status, _, text) = s.request(&request.method, &request.target(), body.as_deref());
            let answer: Value = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{}/{}: not JSON ({e}): {text}", c.id, case.name));
            match status {
                200 => assert!(answer.is_object(), "{}/{}: {answer}", c.id, case.name),
                // a command may turn a caller down for a reason that is not the input: over
                // plain HTTP there is no MCP session to announce for
                422 if c.kind == CapabilityKind::Command => assert_eq!(
                    answer["error"]["code"], "refused",
                    "{}/{}: {answer}",
                    c.id, case.name
                ),
                other => panic!("{}/{} answered {other}: {answer}", c.id, case.name),
            }
            replayed += 1;

            // the document shows this case, under its name, where the binding puts it
            match http.method {
                HttpMethod::Get => {
                    for (name, value) in case.input.as_object().unwrap() {
                        if value.is_null() {
                            continue;
                        }
                        let param = op["parameters"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|p| p["name"] == *name)
                            .unwrap_or_else(|| {
                                panic!("{}: parameter {name} is in the document", c.id)
                            });
                        assert_eq!(
                            param["examples"][case.name.as_ref()]["value"],
                            *value,
                            "{}/{}: the example of {name}",
                            c.id,
                            case.name
                        );
                        assert!(
                            param["schema"]["type"] != json!(["string", "null"])
                                && param["schema"].get("default") != Some(&Value::Null),
                            "{}: a query parameter is never null: {}",
                            c.id,
                            param["schema"]
                        );
                    }
                }
                HttpMethod::Post => {
                    assert_eq!(
                        op["requestBody"]["content"]["application/json"]["examples"]
                            [case.name.as_ref()]["value"],
                        case.input,
                        "{}/{}: the request body example",
                        c.id,
                        case.name
                    );
                }
            }
        }
        // the responses are the statuses the router maps this kind's errors to
        let responses = op["responses"].as_object().unwrap();
        for status in ["200", "400", "404", "500", "default"] {
            assert!(
                responses.contains_key(status),
                "{}: response {status}",
                c.id
            );
        }
        assert_eq!(
            responses.contains_key("422"),
            c.kind == CapabilityKind::Command,
            "{}: 422 is a command's alone",
            c.id
        );
        for (status, r) in responses {
            assert!(
                r["description"].as_str().is_some_and(|d| !d.is_empty()),
                "{}: {status} is described",
                c.id
            );
            assert!(
                r["content"]["application/json"]["schema"].is_object(),
                "{}: {status} has a schema",
                c.id
            );
        }
        assert_eq!(op["x-majordomus-benchmark"], json!(c.benchmark), "{}", c.id);
        assert_eq!(op["x-majordomus-cache"], json!(c.cache), "{}", c.id);
    }
    assert!(
        replayed >= 9,
        "the builtin routes were replayed: {replayed}"
    );

    // the document's prose is the one source: tags are the modules, info is about.rs
    let tags: BTreeSet<&str> = doc["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let used: BTreeSet<&str> = doc["paths"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|m| m.as_object().unwrap().values())
        .flat_map(|o| {
            o["tags"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t.as_str().unwrap())
        })
        .collect();
    assert_eq!(
        tags, used,
        "every tag an operation uses is declared with a description, and no other"
    );
    for t in doc["tags"].as_array().unwrap() {
        let module = ctx
            .registry
            .modules()
            .find(|m| m.id.as_str() == t["name"].as_str().unwrap())
            .expect("a tag is a module");
        assert_eq!(t["description"], json!(module.description));
    }
    assert_eq!(
        doc["info"]["description"],
        json!(majordomus_cli::about::description())
    );
    assert_eq!(
        doc["info"]["summary"],
        json!(majordomus_cli::about::SUMMARY)
    );
    assert_eq!(
        doc["externalDocs"]["url"],
        json!(majordomus_cli::about::REFERENCE_URL)
    );
    assert_eq!(
        doc["info"]["license"]["identifier"],
        json!(majordomus_cli::about::LICENSE)
    );
    let (_, index) = s.get("/");
    assert_eq!(index["description"], json!(majordomus_cli::about::SUMMARY));
    assert_eq!(
        index["reference"],
        json!(majordomus_cli::about::REFERENCE_URL)
    );
}
