//! http_routes on django rest framework: router.register viewsets, prefixes, @action routes.
#[path = "common/http_routes.rs"]
mod routes;

use routes::*;

fn dr(m: &str, t: &str, h: &str) -> Row {
    rr(m, t, Some(h), "drf")
}

/// row order inside one registration is not part of the contract, so compare sorted.
fn sorted(mut v: Vec<Row>) -> Vec<Row> {
    v.sort();
    v
}

fn crud(prefix: &str) -> Vec<Row> {
    let list = format!("/{prefix}");
    let detail = format!("/{prefix}/{{}}");
    let mut v = vec![
        dr("GET", &list, "UserViewSet"),
        dr("POST", &list, "UserViewSet"),
        dr("GET", &detail, "UserViewSet"),
        dr("PUT", &detail, "UserViewSet"),
        dr("PATCH", &detail, "UserViewSet"),
        dr("DELETE", &detail, "UserViewSet"),
    ];
    v.sort();
    v
}

const VIEWSET: [&str; 2] = ["class UserViewSet(ModelViewSet):", "    pass"];

fn urls_with(router_line: &str, tail: &[&str]) -> String {
    let mut lines = vec![
        "from rest_framework.routers import DefaultRouter, SimpleRouter",
        "from django.urls import path, include",
        "from .views import UserViewSet",
        router_line,
        "router.register(r\"users\", UserViewSet)",
    ];
    lines.extend_from_slice(tail);
    src(&lines)
}

fn run(urls: &str, views: &str, tag: &str) -> Vec<Row> {
    let files = [("urls.py", urls), ("views.py", views)];
    sorted(rows(&files, tag))
}

#[test]
fn a_default_router_registers_list_and_detail_routes() {
    let urls = urls_with("router = DefaultRouter()", &["urlpatterns = router.urls"]);
    assert_eq!(run(&urls, &src(&VIEWSET), "r_default"), crud("users"));
}

#[test]
fn a_simple_router_with_a_basename_works_the_same() {
    let urls = src(&[
        "from rest_framework.routers import SimpleRouter",
        "from .views import UserViewSet",
        "router = SimpleRouter()",
        "router.register(\"users\", UserViewSet, basename=\"u\")",
        "urlpatterns = router.urls",
    ]);
    assert_eq!(run(&urls, &src(&VIEWSET), "r_simple"), crud("users"));
}

#[test]
fn including_router_urls_under_a_path_composes_the_prefix() {
    let urls = urls_with(
        "router = DefaultRouter()",
        &["urlpatterns = [path(\"api/\", include(router.urls))]"],
    );
    assert_eq!(run(&urls, &src(&VIEWSET), "r_prefix"), crud("api/users"));
}

#[test]
fn appending_router_urls_keeps_the_bare_prefix() {
    let urls = urls_with(
        "router = DefaultRouter()",
        &["urlpatterns = []", "urlpatterns += router.urls"],
    );
    assert_eq!(run(&urls, &src(&VIEWSET), "r_append"), crud("users"));
}

#[test]
fn action_decorators_add_detail_and_list_routes() {
    let views = src(&[
        "class UserViewSet(ModelViewSet):",
        "    @action(detail=True, methods=[\"post\"])",
        "    def activate(self, request, pk=None):",
        "        pass",
        "    @action(detail=False, methods=[\"get\"], url_path=\"recent-items\")",
        "    def recent(self, request):",
        "        pass",
    ]);
    let urls = urls_with("router = DefaultRouter()", &["urlpatterns = router.urls"]);
    let mut want = crud("users");
    want.push(dr("POST", "/users/{}/activate", "activate"));
    want.push(dr("GET", "/users/recent-items", "recent"));
    want.sort();
    assert_eq!(run(&urls, &views, "r_action"), want);
}
