//! http_links in one project: calls matched to routes, confidence, unmatched rows, order, root.
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::HttpLinks;
use links::*;

const LIST: [&str; 2] = ["function list(req, res) {}", "app.get(\"/users\", list);"];

type Key = (String, usize, usize, String, String, String);
type Rooted = (Vec<(Key, Key, String)>, Vec<Key>, Vec<Key>);

/// the links with every path cut down to its suffix under `root`.
fn rooted(found: &HttpLinks, root: &str) -> Rooted {
    let rel = |path: &str| path.strip_prefix(root).unwrap_or(path).to_string();
    let call = |c: &cortex_agent::HttpCall| {
        let (m, t) = (c.method.clone(), c.path_template.clone());
        (
            rel(&c.path),
            c.line,
            c.column,
            m,
            t,
            c.confidence.to_string(),
        )
    };
    let route = |r: &cortex_agent::HttpRoute| {
        let (m, t) = (r.method.clone(), r.path_template.clone());
        (rel(&r.path), r.line, r.column, m, t, String::new())
    };
    (
        found
            .links
            .iter()
            .map(|l| (call(&l.call), route(&l.route), l.confidence.to_string()))
            .collect(),
        found.unmatched_calls.iter().map(call).collect(),
        found.unmatched_routes.iter().map(route).collect(),
    )
}

#[test]
fn a_literal_call_and_route_make_one_exact_link_with_the_handler() {
    let server = express(&LIST);
    let files = [
        ("web/client.ts", "fetch(\"/users\");\n"),
        ("api/server.ts", &server),
    ];
    let (agent, dir) = load(&files, "exact");
    let c = call(&agent, &dir, "client.ts", "GET", "/users");
    let r = route(&agent, &dir, "server.ts", "GET", "/users");
    let handler = r.handler.clone().unwrap();
    assert_eq!(handler.name, "list");
    assert!(handler.path.ends_with("server.ts"));
    let want = HttpLinks {
        links: vec![lk(&c, &r, "exact")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_call_with_an_unknown_part_links_as_possible() {
    let server = express(&["function h(req, res) {}", "app.get(\"/users/:id\", h);"]);
    let client = "declare const id: string;\nfetch(`/users/${id}`);\n";
    let files = [("web/client.ts", client), ("api/server.ts", &server)];
    let (agent, dir) = load(&files, "unknown_part");
    let c = call(&agent, &dir, "client.ts", "GET", "/users/{}");
    let r = route(&agent, &dir, "server.ts", "GET", "/users/{}");
    assert_eq!(c.confidence, "possible");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_literal_segment_matches_a_route_parameter_exactly() {
    let server = express(&["function h(req, res) {}", "app.get(\"/users/:id\", h);"]);
    let files = [
        ("web/client.ts", "fetch(\"/users/42\");\n"),
        ("api/server.ts", &server),
    ];
    let (agent, dir) = load(&files, "literal_seg");
    let c = call(&agent, &dir, "client.ts", "GET", "/users/42");
    let r = route(&agent, &dir, "server.ts", "GET", "/users/{}");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "exact")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_method_mismatch_leaves_both_sides_unmatched() {
    let server = express(&LIST);
    let client = "fetch(\"/users\", { method: \"POST\" });\n";
    let files = [("web/client.ts", client), ("api/server.ts", &server)];
    let (agent, dir) = load(&files, "mismatch");
    let c = call(&agent, &dir, "client.ts", "POST", "/users");
    let r = route(&agent, &dir, "server.ts", "GET", "/users");
    let want = HttpLinks {
        links: vec![],
        unmatched_calls: vec![c],
        unmatched_routes: vec![r],
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn an_any_route_matches_every_call_method() {
    let server = express(&["function h(req, res) {}", "app.all(\"/users\", h);"]);
    let client = "fetch(\"/users\", { method: \"DELETE\" });\nfetch(\"/users\");\n";
    let files = [("web/client.ts", client), ("api/server.ts", &server)];
    let (agent, dir) = load(&files, "any");
    let del = call(&agent, &dir, "client.ts", "DELETE", "/users");
    let get = call(&agent, &dir, "client.ts", "GET", "/users");
    let r = route(&agent, &dir, "server.ts", "ANY", "/users");
    let want = HttpLinks {
        links: vec![lk(&del, &r, "exact"), lk(&get, &r, "exact")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn links_follow_call_then_route_order_and_loads_agree() {
    let server_a = express(&["function h(req, res) {}", "app.get(\"/a\", h);"]);
    let server_b = express(&["function h(req, res) {}", "app.get(\"/b\", h);"]);
    let files = [
        ("web/z.ts", "fetch(\"/b\");\nfetch(\"/a\");\n"),
        ("web/y.ts", "fetch(\"/a\");\n"),
        ("api/a.ts", &server_a),
        ("api/b.ts", &server_b),
    ];
    let (agent, dir) = load(&files, "order1");
    let (again, dir2) = load(&files, "order2");
    let ra = route(&agent, &dir, "a.ts", "GET", "/a");
    let rb = route(&agent, &dir, "b.ts", "GET", "/b");
    let y_a = call(&agent, &dir, "y.ts", "GET", "/a");
    let z_a = call(&agent, &dir, "z.ts", "GET", "/a");
    let z_b = call(&agent, &dir, "z.ts", "GET", "/b");
    // z.ts line 1 is /b, line 2 is /a, and y.ts sorts before z.ts
    let want = HttpLinks {
        links: vec![
            lk(&y_a, &ra, "exact"),
            lk(&z_b, &rb, "exact"),
            lk(&z_a, &ra, "exact"),
        ],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
    // the two loads live in different temp dirs, so compare paths relative to each root
    let first = agent.http_links(&dir.root);
    let second = again.http_links(&dir2.root);
    assert_eq!(rooted(&first, &dir.root), rooted(&second, &dir2.root));
}

#[test]
fn root_restricts_both_calls_and_routes_to_its_files() {
    let server = express(&LIST);
    let files = [
        ("web/client.ts", "fetch(\"/users\");\n"),
        ("api/server.ts", &server),
    ];
    let (agent, dir) = load(&files, "root");
    let c = call(&agent, &dir, "client.ts", "GET", "/users");
    let r = route(&agent, &dir, "server.ts", "GET", "/users");
    let web = HttpLinks {
        unmatched_calls: vec![c],
        ..none()
    };
    assert_eq!(agent.http_links(&format!("{}/web", dir.root)), web);
    let api = HttpLinks {
        unmatched_routes: vec![r],
        ..none()
    };
    assert_eq!(agent.http_links(&format!("{}/api", dir.root)), api);
}

#[test]
fn no_calls_and_no_routes_give_three_empty_lists() {
    let (agent, dir) = load(&[("a.ts", "export const x = 1;\n")], "empty");
    assert_eq!(agent.http_links(&dir.root), none());
}

#[test]
fn only_calls_are_all_unmatched() {
    let client = "fetch(\"/a\");\nfetch(\"/b\");\n";
    let (agent, dir) = load(&[("web/client.ts", client)], "only_calls");
    let a = call(&agent, &dir, "client.ts", "GET", "/a");
    let b = call(&agent, &dir, "client.ts", "GET", "/b");
    let want = HttpLinks {
        unmatched_calls: vec![a, b],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}
