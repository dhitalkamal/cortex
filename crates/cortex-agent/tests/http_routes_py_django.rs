//! http_routes on django urls.py: path, re_path, views, includes, nested prefixes, positions.
#[path = "common/http_routes.rs"]
mod routes;

use cortex_agent::{HttpRoute, RouteHandler};
use routes::*;

fn dj(t: &str, h: &str) -> Row {
    rr("ANY", t, Some(h), "django")
}

const VIEWS: [&str; 4] = [
    "def list_users(request):",
    "    pass",
    "def detail(request, pk):",
    "    pass",
];

#[test]
fn path_with_a_module_attribute_view_resolves_the_def() {
    let urls = src(&[
        "from django.urls import path",
        "from . import views",
        "urlpatterns = [",
        "    path(\"users/\", views.list_users),",
        "    path(\"users/<int:pk>/\", views.detail),",
        "]",
    ]);
    let views = src(&VIEWS);
    let files = [("urls.py", urls.as_str()), ("views.py", views.as_str())];
    let want = vec![dj("/users", "list_users"), dj("/users/{}", "detail")];
    assert_eq!(rows(&files, "d_attr"), want);
}

#[test]
fn path_with_a_from_imported_view_resolves_the_def() {
    let urls = src(&[
        "from django.urls import path",
        "from .views import list_users",
        "urlpatterns = [path(\"users/\", list_users)]",
    ]);
    let views = src(&VIEWS);
    let files = [("urls.py", urls.as_str()), ("views.py", views.as_str())];
    assert_eq!(rows(&files, "d_from"), vec![dj("/users", "list_users")]);
}

#[test]
fn class_based_views_resolve_to_the_class() {
    let urls = src(&[
        "from django.urls import path",
        "from .views import ArticleView",
        "urlpatterns = [path(\"a/\", ArticleView.as_view())]",
    ]);
    let views = src(&["class ArticleView(View):", "    pass"]);
    let files = [("urls.py", urls.as_str()), ("views.py", views.as_str())];
    assert_eq!(rows(&files, "d_cbv"), vec![dj("/a", "ArticleView")]);
}

#[test]
fn re_path_strips_anchors_and_turns_groups_into_placeholders() {
    let urls = src(&[
        "from django.urls import re_path",
        "from .views import v",
        "urlpatterns = [",
        "    re_path(r\"^articles/(?P<year>[0-9]{4})/$\", v),",
        "    re_path(r\"^tags/([\\w-]+)/$\", v),",
        "]",
    ]);
    let views = src(&["def v(request, *a):", "    pass"]);
    let files = [("urls.py", urls.as_str()), ("views.py", views.as_str())];
    let want = vec![dj("/articles/{}", "v"), dj("/tags/{}", "v")];
    assert_eq!(rows(&files, "d_re"), want);
}

#[test]
fn include_prefixes_the_routes_of_the_named_urls_module() {
    let root = src(&[
        "from django.urls import path, include",
        "urlpatterns = [path(\"blog/\", include(\"blog.urls\"))]",
    ]);
    let blog = src(&[
        "from django.urls import path",
        "from . import views",
        "urlpatterns = [path(\"posts/<slug:s>/\", views.post)]",
    ]);
    let views = src(&["def post(request, s):", "    pass"]);
    let files = [
        ("urls.py", root.as_str()),
        ("blog/__init__.py", ""),
        ("blog/urls.py", blog.as_str()),
        ("blog/views.py", views.as_str()),
    ];
    assert_eq!(rows(&files, "d_inc"), vec![dj("/blog/posts/{}", "post")]);
}

#[test]
fn include_with_a_namespace_tuple_is_followed_too() {
    let root = src(&[
        "from django.urls import path, include",
        "urlpatterns = [path(\"a/\", include((\"blog.urls\", \"blog\")))]",
    ]);
    let blog = src(&[
        "from django.urls import path",
        "from . import views",
        "urlpatterns = [path(\"p/\", views.post)]",
    ]);
    let views = src(&["def post(request):", "    pass"]);
    let files = [
        ("urls.py", root.as_str()),
        ("blog/__init__.py", ""),
        ("blog/urls.py", blog.as_str()),
        ("blog/views.py", views.as_str()),
    ];
    assert_eq!(rows(&files, "d_inc_ns"), vec![dj("/a/p", "post")]);
}

#[test]
fn nested_includes_compose_their_prefixes() {
    let root = src(&[
        "from django.urls import path, include",
        "urlpatterns = [path(\"api/\", include(\"blog.urls\"))]",
    ]);
    let blog = src(&[
        "from django.urls import path, include",
        "urlpatterns = [path(\"blog/\", include(\"blog.comments.urls\"))]",
    ]);
    let comments = src(&[
        "from django.urls import path",
        "from . import views",
        "urlpatterns = [path(\"c/<int:pk>/\", views.c)]",
    ]);
    let views = src(&["def c(request, pk):", "    pass"]);
    let files = [
        ("urls.py", root.as_str()),
        ("blog/__init__.py", ""),
        ("blog/urls.py", blog.as_str()),
        ("blog/comments/__init__.py", ""),
        ("blog/comments/urls.py", comments.as_str()),
        ("blog/comments/views.py", views.as_str()),
    ];
    assert_eq!(rows(&files, "d_nest"), vec![dj("/api/blog/c/{}", "c")]);
}

#[test]
fn a_urls_module_included_nowhere_keeps_its_own_paths() {
    let shop = src(&[
        "from django.urls import path",
        "from . import views",
        "urlpatterns = [path(\"cart/\", views.cart)]",
    ]);
    let views = src(&["def cart(request):", "    pass"]);
    let files = [
        ("shop/__init__.py", ""),
        ("shop/urls.py", shop.as_str()),
        ("shop/views.py", views.as_str()),
    ];
    assert_eq!(rows(&files, "d_alone"), vec![dj("/cart", "cart")]);
}

#[test]
fn positions_point_at_path_and_the_view_def_name() {
    let urls = src(&[
        "from django.urls import path",
        "from . import views",
        "urlpatterns = [",
        "    path(\"a/\", views.a),",
        "]",
    ]);
    let views = src(&["def a(request):", "    pass"]);
    let files = [("urls.py", urls.as_str()), ("views.py", views.as_str())];
    let (got, root) = full(&files, "d_pos");
    let dir = root.to_str().unwrap().to_string();
    let _ = std::fs::remove_dir_all(&root);
    let want = vec![HttpRoute {
        method: "ANY".to_string(),
        path_template: "/a".to_string(),
        handler: Some(RouteHandler {
            name: "a".to_string(),
            path: format!("{dir}/views.py"),
            line: 1,
            column: 5,
        }),
        path: format!("{dir}/urls.py"),
        line: 4,
        column: 5,
        framework: "django".to_string(),
    }];
    assert_eq!(got, want);
}

#[test]
fn a_syntax_error_in_one_file_does_not_hide_other_urls() {
    let urls = src(&[
        "from django.urls import path",
        "urlpatterns = [path(\"ok/\", lambda r: 1)]",
    ]);
    let files = [
        ("a/urls.py", "urlpatterns = [path(\"x/\", (((\n"),
        ("b/urls.py", urls.as_str()),
    ];
    let got: Vec<String> = rows(&files, "d_syntax").into_iter().map(|r| r.1).collect();
    assert!(got.contains(&"/ok".to_string()), "got {got:?}");
}
