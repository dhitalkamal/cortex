//! http_links tiers: base-path stripping, tier preference, ambiguity, call placeholders.
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::HttpLinks;
use links::*;

const AXIOS: &str = "import axios from \"axios\";\n";

fn handler_app(path: &str) -> String {
    let route = format!("app.get(\"{path}\", h);");
    express(&["function h(req, res) {}", &route])
}

#[test]
fn a_call_base_path_is_stripped_and_the_unrelated_call_stays_unmatched() {
    let client = format!("{AXIOS}axios.get(\"/api/users\");\naxios.get(\"/other\");\n");
    let server = handler_app("/users");
    let files = [
        ("web/client.ts", client.as_str()),
        ("api/server.ts", &server),
    ];
    let (agent, dir) = load(&files, "strip_call");
    let c = call(&agent, &dir, "client.ts", "GET", "/api/users");
    let other = call(&agent, &dir, "client.ts", "GET", "/other");
    let r = route(&agent, &dir, "server.ts", "GET", "/users");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        unmatched_calls: vec![other],
        unmatched_routes: vec![],
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_route_base_path_is_stripped_too() {
    let server = handler_app("/api/users");
    let files = [
        ("web/client.ts", "fetch(\"/users\");\n"),
        ("api/server.ts", &server),
    ];
    let (agent, dir) = load(&files, "strip_route");
    let c = call(&agent, &dir, "client.ts", "GET", "/users");
    let r = route(&agent, &dir, "server.ts", "GET", "/api/users");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn several_leading_segments_can_be_stripped() {
    let server = handler_app("/users");
    let files = [
        ("web/client.ts", "fetch(\"/api/v1/users\");\n"),
        ("api/server.ts", &server),
    ];
    let (agent, dir) = load(&files, "strip_two");
    let c = call(&agent, &dir, "client.ts", "GET", "/api/v1/users");
    let r = route(&agent, &dir, "server.ts", "GET", "/users");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn an_exact_route_wins_over_a_stripped_one() {
    let near = handler_app("/api/users");
    let far = handler_app("/users");
    let files = [
        ("web/client.ts", "fetch(\"/api/users\");\n"),
        ("api/near.ts", &near),
        ("api/far.ts", &far),
    ];
    let (agent, dir) = load(&files, "prefer_exact");
    let c = call(&agent, &dir, "client.ts", "GET", "/api/users");
    let hit = route(&agent, &dir, "near.ts", "GET", "/api/users");
    let miss = route(&agent, &dir, "far.ts", "GET", "/users");
    let want = HttpLinks {
        links: vec![lk(&c, &hit, "exact")],
        unmatched_calls: vec![],
        unmatched_routes: vec![miss],
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn two_routes_with_one_template_are_both_linked_as_possible() {
    let first = handler_app("/users");
    let second = handler_app("/users");
    let files = [
        ("web/client.ts", "fetch(\"/users\");\n"),
        ("api/a.ts", &first),
        ("api/b.ts", &second),
    ];
    let (agent, dir) = load(&files, "ambiguous");
    let c = call(&agent, &dir, "client.ts", "GET", "/users");
    let ra = route(&agent, &dir, "a.ts", "GET", "/users");
    let rb = route(&agent, &dir, "b.ts", "GET", "/users");
    let want = HttpLinks {
        links: vec![lk(&c, &ra, "possible"), lk(&c, &rb, "possible")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_call_placeholder_matches_a_literal_route_segment_as_possible() {
    let server = handler_app("/users/me");
    let client = "declare const id: string;\nfetch(`/users/${id}`);\n";
    let files = [("web/client.ts", client), ("api/server.ts", &server)];
    let (agent, dir) = load(&files, "placeholder");
    let c = call(&agent, &dir, "client.ts", "GET", "/users/{}");
    let r = route(&agent, &dir, "server.ts", "GET", "/users/me");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}

#[test]
fn a_parameter_route_beats_a_literal_one_for_a_placeholder_call() {
    let literal = handler_app("/users/me");
    let param = handler_app("/users/:id");
    let client = "declare const id: string;\nfetch(`/users/${id}`);\n";
    let files = [
        ("web/client.ts", client),
        ("api/literal.ts", &literal),
        ("api/param.ts", &param),
    ];
    let (agent, dir) = load(&files, "placeholder_tier1");
    let c = call(&agent, &dir, "client.ts", "GET", "/users/{}");
    let hit = route(&agent, &dir, "param.ts", "GET", "/users/{}");
    let miss = route(&agent, &dir, "literal.ts", "GET", "/users/me");
    let want = HttpLinks {
        links: vec![lk(&c, &hit, "possible")],
        unmatched_calls: vec![],
        unmatched_routes: vec![miss],
    };
    assert_eq!(agent.http_links(&dir.root), want);
}
