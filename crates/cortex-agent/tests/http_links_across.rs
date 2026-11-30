//! http_links_across: a frontend agent's calls matched to another agent's routes.
#[path = "common/http_links.rs"]
mod links;

use cortex_agent::HttpLinks;
use links::*;

const FRONT: &str = "fetch(\"/users\");\n\
fetch(\"/users\", { method: \"POST\" });\n\
fetch(\"/missing\");\n";

fn flask() -> String {
    src(&[
        "from flask import Flask",
        "import requests",
        "app = Flask(__name__)",
        "@app.route(\"/users\")",
        "def list_users():",
        "    return requests.get(\"/backend-only\")",
        "@app.route(\"/orders\")",
        "def orders():",
        "    return []",
    ])
}

#[test]
fn a_frontend_agent_links_to_routes_of_another_agent_and_ignores_its_own_routes() {
    let own_route = express(&["function h(req, res) {}", "app.get(\"/local\", h);"]);
    let front_files = [("client.ts", FRONT), ("local.ts", &own_route)];
    let back = flask();
    let (front, fdir) = load(&front_files, "across_front");
    let (backend, bdir) = load(&[("app.py", &back)], "across_back");
    // the ignored sides really exist
    assert_eq!(front.http_routes(&fdir.root).len(), 1);
    assert!(!backend.http_calls(&bdir.root).is_empty());

    let get = call(&front, &fdir, "client.ts", "GET", "/users");
    let post = call(&front, &fdir, "client.ts", "POST", "/users");
    let missing = call(&front, &fdir, "client.ts", "GET", "/missing");
    let users = route(&backend, &bdir, "app.py", "GET", "/users");
    let orders = route(&backend, &bdir, "app.py", "GET", "/orders");
    let want = HttpLinks {
        links: vec![lk(&get, &users, "exact")],
        unmatched_calls: vec![post, missing],
        unmatched_routes: vec![orders],
    };
    assert_eq!(
        front.http_links_across(&fdir.root, &backend, &bdir.root),
        want
    );
}

#[test]
fn across_roots_restrict_each_side_and_loads_agree() {
    let back = flask();
    let front_files = [
        ("web/client.ts", FRONT),
        ("other/x.ts", "fetch(\"/orders\");\n"),
    ];
    let (front, fdir) = load(&front_files, "across_root_f");
    let (backend, bdir) = load(&[("app.py", &back)], "across_root_b");
    let web = format!("{}/web", fdir.root);
    let get = call(&front, &fdir, "client.ts", "GET", "/users");
    let post = call(&front, &fdir, "client.ts", "POST", "/users");
    let missing = call(&front, &fdir, "client.ts", "GET", "/missing");
    let users = route(&backend, &bdir, "app.py", "GET", "/users");
    let orders = route(&backend, &bdir, "app.py", "GET", "/orders");
    let got = front.http_links_across(&web, &backend, &bdir.root);
    let want = HttpLinks {
        links: vec![lk(&get, &users, "exact")],
        unmatched_calls: vec![post, missing],
        unmatched_routes: vec![orders],
    };
    assert_eq!(got, want);
    assert_eq!(front.http_links_across(&web, &backend, &bdir.root), got);
}
