//! http_calls, http_routes, http_links_in and has_files_under match a root at a path-component boundary.
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::{Agent, HttpLinks};
use links::*;

type Row = (String, String, String);

fn project(tag: &str) -> (Agent, Dir) {
    let x = express(&["function h(req, res) {}", "app.get(\"/users\", h);"]);
    let xy = express(&["function h(req, res) {}", "app.get(\"/orders\", h);"]);
    let files = [
        ("x/server.ts", x.as_str()),
        ("x/client.ts", "fetch(\"/users\");\n"),
        ("xy/server.ts", xy.as_str()),
        ("xy/client.ts", "fetch(\"/orders\");\n"),
    ];
    load(&files, tag)
}

fn row(dir: &Dir, path: &str, method: &str, tmpl: &str) -> Row {
    let rel = path.strip_prefix(dir.root.as_str()).unwrap_or(path);
    (rel.to_string(), method.to_string(), tmpl.to_string())
}

fn row_of(file: &str, method: &str, tmpl: &str) -> Row {
    (format!("/{file}"), method.to_string(), tmpl.to_string())
}

fn calls_under(agent: &Agent, dir: &Dir, root: &str) -> Vec<Row> {
    let calls = agent.http_calls(root);
    let rows = calls.iter();
    rows.map(|c| row(dir, &c.path, &c.method, &c.path_template))
        .collect()
}

fn routes_under(agent: &Agent, dir: &Dir, root: &str) -> Vec<Row> {
    let routes = agent.http_routes(root);
    let rows = routes.iter();
    rows.map(|r| row(dir, &r.path, &r.method, &r.path_template))
        .collect()
}

#[test]
fn has_files_under_is_false_for_a_sibling_that_only_shares_a_name_prefix() {
    let files = [("xy/client.ts", "fetch(\"/orders\");\n")];
    let (agent, dir) = load(&files, "has_sibling");
    assert!(!agent.has_files_under(&format!("{}/x", dir.root)));
}

#[test]
fn has_files_under_is_true_for_the_real_folder_and_with_a_trailing_slash() {
    let (agent, dir) = project("has_real");
    assert!(agent.has_files_under(&format!("{}/x", dir.root)));
    assert!(agent.has_files_under(&format!("{}/x/", dir.root)));
}

#[test]
fn http_calls_under_a_root_leave_out_a_sibling_sharing_its_name_prefix() {
    let (agent, dir) = project("calls");
    let want = vec![row_of("x/client.ts", "GET", "/users")];
    for root in [format!("{}/x", dir.root), format!("{}/x/", dir.root)] {
        assert_eq!(calls_under(&agent, &dir, &root), want, "root {root}");
    }
}

#[test]
fn http_routes_under_a_root_leave_out_a_sibling_sharing_its_name_prefix() {
    let (agent, dir) = project("routes");
    let want = vec![row_of("x/server.ts", "GET", "/users")];
    for root in [format!("{}/x", dir.root), format!("{}/x/", dir.root)] {
        assert_eq!(routes_under(&agent, &dir, &root), want, "root {root}");
    }
}

#[test]
fn an_empty_root_still_matches_every_call_and_route() {
    let (agent, dir) = project("empty");
    let calls = vec![
        row_of("x/client.ts", "GET", "/users"),
        row_of("xy/client.ts", "GET", "/orders"),
    ];
    let routes = vec![
        row_of("x/server.ts", "GET", "/users"),
        row_of("xy/server.ts", "GET", "/orders"),
    ];
    assert_eq!(calls_under(&agent, &dir, ""), calls);
    assert_eq!(routes_under(&agent, &dir, ""), routes);
}

#[test]
fn http_links_in_does_not_pull_in_a_sibling_sharing_the_root_name_prefix() {
    let (agent, dir) = project("links");
    let x = format!("{}/x", dir.root);
    let c = call(&agent, &dir, "/x/client.ts", "GET", "/users");
    let r = route(&agent, &dir, "/x/server.ts", "GET", "/users");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "exact")],
        ..none()
    };
    assert_eq!(agent.http_links_in(&x, &x), want);
}
