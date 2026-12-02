//! http_links variable base: leading pure-placeholder segments are stripped and the link is possible only.
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::HttpLinks;
use links::*;

const H: &str = "function h(req, res) {}";

/// one call, one route, expects exactly one possible link between them.
fn one_possible(client: &str, route_tmpl: &str, call_tmpl: &str, tag: &str) {
    let route_line = format!("app.get(\"{route_tmpl}\", h);");
    let server = express(&[H, route_line.as_str()]);
    let files = [
        ("web/client.ts", client),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = load(&files, tag);
    let c = call(&agent, &dir, "client.ts", "GET", call_tmpl);
    let r = route(
        &agent,
        &dir,
        "server.ts",
        "GET",
        &route_tmpl.replace(":id", "{}"),
    );
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_variable_base_then_a_literal_path_links_as_possible() {
    one_possible(
        "fetch(`${API}/users`);\n",
        "/users",
        "{}/users",
        "base_simple",
    );
}

#[test]
fn a_variable_base_matches_a_whole_route_template() {
    one_possible(
        "fetch(`${API}/api/users`);\n",
        "/api/users",
        "{}/api/users",
        "base_whole",
    );
}

#[test]
fn a_variable_base_matches_after_dropping_a_route_side_base() {
    one_possible(
        "fetch(`${API}/api/users`);\n",
        "/v1/api/users",
        "{}/api/users",
        "base_drop",
    );
}

#[test]
fn several_leading_holes_are_all_stripped() {
    one_possible(
        "fetch(`${a}/${b}/users/${id}`);\n",
        "/users/:id",
        "{}/{}/users/{}",
        "base_two",
    );
}

#[test]
fn a_lone_variable_stays_unmatched() {
    let server = express(&[H, "app.get(\"/:id\", h);"]);
    let files = [
        (
            "web/client.ts",
            "const url = base();\nfetch(`${url}?x=1`);\n",
        ),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = load(&files, "base_alone");
    let got = agent.http_links(&dir.root);
    assert_eq!(got.links, vec![]);
    assert_eq!(got.unmatched_calls, agent.http_calls(&dir.root));
    assert_eq!(got.unmatched_calls.len(), 1);
}

#[test]
fn a_call_that_would_be_exact_when_literal_is_possible_with_a_variable_base() {
    let server = express(&[H, "app.get(\"/users\", h);"]);
    let client = "fetch(\"/users\");\nfetch(`${API}/users`);\n";
    let files = [
        ("web/client.ts", client),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = load(&files, "base_exact");
    let got = agent.http_links(&dir.root);
    let seen: Vec<(usize, &str)> = got
        .links
        .iter()
        .map(|k| (k.call.line, k.confidence))
        .collect();
    assert_eq!(seen, vec![(1, "exact"), (2, "possible")]);
}
