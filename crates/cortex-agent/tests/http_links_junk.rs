//! http_links junk templates: unanchored calls never link, query and fused segments.
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::{HttpCall, HttpLinks, HttpRoute};
use cortex_core::http::link;
use links::*;

fn mk_call(tmpl: &str, confidence: &'static str) -> HttpCall {
    HttpCall {
        method: "GET".to_string(),
        path_template: tmpl.to_string(),
        host: None,
        raw: tmpl.to_string(),
        path: "web/client.ts".to_string(),
        line: 1,
        column: 1,
        confidence,
        client: "fetch".to_string(),
    }
}

fn mk_route(tmpl: &str) -> HttpRoute {
    HttpRoute {
        method: "GET".to_string(),
        path_template: tmpl.to_string(),
        handler: None,
        path: "api/server.ts".to_string(),
        line: 1,
        column: 1,
        framework: "express".to_string(),
    }
}

fn only_unmatched(call: &HttpCall, route: &HttpRoute) -> HttpLinks {
    HttpLinks {
        links: vec![],
        unmatched_calls: vec![call.clone()],
        unmatched_routes: vec![route.clone()],
    }
}

#[test]
fn a_template_literal_starting_with_a_hole_links_to_nothing() {
    let client = "const url = base();\nfetch(`${url}limit=10&offset=${offset}`);\n";
    let server = express(&[
        "function h(req, res) {}",
        "app.get(\"/api/articles/:slug\", h);",
        "app.get(\"/:id\", h);",
    ]);
    let files = [
        ("web/client.ts", client),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = load(&files, "junk_hole");
    let got = agent.http_links(&dir.root);
    assert_eq!(got.links, vec![]);
    assert_eq!(got.unmatched_calls, agent.http_calls(&dir.root));
    assert_eq!(got.unmatched_calls.len(), 1);
}

#[test]
fn a_call_that_is_only_placeholders_links_to_nothing() {
    let (c, r) = (mk_call("{}", "possible"), mk_route("/{}"));
    assert_eq!(
        link(std::slice::from_ref(&c), std::slice::from_ref(&r)),
        only_unmatched(&c, &r)
    );
}

#[test]
fn a_hole_then_a_literal_segment_links_as_possible_only() {
    let (c, r) = (mk_call("{}/x", "exact"), mk_route("/x"));
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(
        link(std::slice::from_ref(&c), std::slice::from_ref(&r)),
        want
    );
}

#[test]
fn a_hole_then_a_literal_segment_stays_unmatched_when_no_route_fits() {
    let (c, r) = (mk_call("{}/x", "possible"), mk_route("/y"));
    assert_eq!(
        link(std::slice::from_ref(&c), std::slice::from_ref(&r)),
        only_unmatched(&c, &r)
    );
}

#[test]
fn a_fused_first_segment_links_to_nothing() {
    let c = mk_call("{}limit=10&offset={}", "possible");
    let r = mk_route("/{}");
    assert_eq!(
        link(std::slice::from_ref(&c), std::slice::from_ref(&r)),
        only_unmatched(&c, &r)
    );
}

#[test]
fn a_query_is_stripped_before_matching() {
    let (c, r) = (mk_call("/users?x=1", "exact"), mk_route("/users"));
    let want = HttpLinks {
        links: vec![lk(&c, &r, "exact")],
        ..none()
    };
    assert_eq!(link(&[c], &[r]), want);
}

#[test]
fn a_fragment_is_stripped_before_matching() {
    let (c, r) = (mk_call("/users#top", "exact"), mk_route("/users"));
    let want = HttpLinks {
        links: vec![lk(&c, &r, "exact")],
        ..none()
    };
    assert_eq!(link(&[c], &[r]), want);
}

#[test]
fn a_call_whose_only_literal_is_a_query_links_to_nothing() {
    let client = "function httpbin(p) { return \"http://x/\" + p; }\nfetch(httpbin(\"get\") + \"?test=true\");\n";
    let server = express(&["function h(req, res) {}", "app.get(\"/:id\", h);"]);
    let files = [
        ("web/client.ts", client),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = load(&files, "junk_query_only");
    let got = agent.http_links(&dir.root);
    assert_eq!(got.links, vec![]);
    assert_eq!(got.unmatched_calls, agent.http_calls(&dir.root));
}

#[test]
fn a_fused_call_segment_does_not_match_a_whole_param_route_segment() {
    for tmpl in ["/files/{}.json", "/files/v{}"] {
        let (c, r) = (mk_call(tmpl, "possible"), mk_route("/files/{}"));
        assert_eq!(
            link(std::slice::from_ref(&c), std::slice::from_ref(&r)),
            only_unmatched(&c, &r),
            "{tmpl}"
        );
    }
}

#[test]
fn a_placeholder_call_segment_does_not_match_a_fused_route_segment() {
    let (c, r) = (mk_call("/files/{}", "possible"), mk_route("/files/{}.json"));
    assert_eq!(
        link(std::slice::from_ref(&c), std::slice::from_ref(&r)),
        only_unmatched(&c, &r)
    );
}

#[test]
fn identical_fused_segments_still_match_as_possible() {
    let c = mk_call("/files/{}.json", "possible");
    let r = mk_route("/files/{}.json");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(link(&[c], &[r]), want);
}

#[test]
fn an_anchored_placeholder_segment_still_matches_a_param_segment() {
    let (c, r) = (mk_call("/users/{}", "possible"), mk_route("/users/{}"));
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(link(&[c], &[r]), want);
}

#[test]
fn an_anchored_placeholder_still_stands_for_a_literal_route_segment() {
    let (c, r) = (mk_call("/api/{}/x", "possible"), mk_route("/api/users/x"));
    let want = HttpLinks {
        links: vec![lk(&c, &r, "possible")],
        ..none()
    };
    assert_eq!(link(&[c], &[r]), want);
}

#[test]
fn a_fully_literal_anchored_call_with_one_match_is_exact() {
    let server = express(&["function h(req, res) {}", "app.get(\"/api/articles\", h);"]);
    let files = [
        ("web/client.ts", "fetch(\"/api/articles\");\n"),
        ("api/server.ts", server.as_str()),
    ];
    let (agent, dir) = load(&files, "junk_guard");
    let c = call(&agent, &dir, "client.ts", "GET", "/api/articles");
    let r = route(&agent, &dir, "server.ts", "GET", "/api/articles");
    let want = HttpLinks {
        links: vec![lk(&c, &r, "exact")],
        ..none()
    };
    assert_eq!(agent.http_links(&dir.root), want);
}
