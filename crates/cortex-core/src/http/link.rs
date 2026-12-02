//! matches http calls to routes. Pure and deterministic: the same inputs give
//! the same links in the same order.
//!
//! Per call the best non-empty tier wins: tier 1 is a whole-template match,
//! tier 2 a match after dropping leading segments (a base path on either
//! side), tier 3 a call placeholder standing in for a literal route segment.

use std::collections::HashMap;

use super::{HttpCall, HttpRoute};

/// One call matched to one route. `confidence` is "exact" only for a
/// fully-known call that matched a single route by whole template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpLink {
    pub call: HttpCall,
    pub route: HttpRoute,
    pub confidence: &'static str,
}

/// The result of matching: the links plus every call and route left over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpLinks {
    /// sorted by call, then route, each by (path, line, column)
    pub links: Vec<HttpLink>,
    /// calls no route matched
    pub unmatched_calls: Vec<HttpCall>,
    /// routes no call matched
    pub unmatched_routes: Vec<HttpRoute>,
}

fn segments(template: &str) -> Vec<&str> {
    template.split('/').filter(|s| !s.is_empty()).collect()
}

/// A whole `{}` route segment takes a literal or `{}` call segment, never a
/// fused one (`{}.json`): fused text is a different shape, so only an
/// identical segment matches it.
fn seg_match(call: &str, route: &str) -> bool {
    call == route || (route == "{}" && !call.contains("{}"))
}

fn all_match(call: &[&str], route: &[&str]) -> bool {
    call.len() == route.len() && call.iter().zip(route).all(|(c, r)| seg_match(c, r))
}

fn stripped_match(call: &[&str], route: &[&str]) -> bool {
    let (c, r) = (call.len(), route.len());
    if c == r {
        return false;
    }
    let remaining = c.min(r);
    remaining >= 1 && all_match(&call[c - remaining..], &route[r - remaining..])
}

fn placeholder_match(call: &[&str], route: &[&str]) -> bool {
    call.len() == route.len()
        && call
            .iter()
            .zip(route)
            .all(|(c, r)| seg_match(c, r) || (*c == "{}" && !r.contains("{}")))
}

fn method_ok(call: &HttpCall, route: &HttpRoute) -> bool {
    route.method == "ANY" || route.method == call.method
}

fn call_key(c: &HttpCall) -> (&str, usize, usize) {
    (&c.path, c.line, c.column)
}

fn route_key(r: &HttpRoute) -> (&str, usize, usize) {
    (&r.path, r.line, r.column)
}

/// Match `calls` to `routes`.
pub fn link(calls: &[HttpCall], routes: &[HttpRoute]) -> HttpLinks {
    let segs: Vec<Vec<&str>> = routes.iter().map(|r| segments(&r.path_template)).collect();
    // same-length candidates serve tiers 1 and 3 without scanning every route
    let mut by_len: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        by_len.entry(s.len()).or_default().push(i);
    }
    let mut used = vec![false; routes.len()];
    let mut links = Vec::new();
    let mut unmatched_calls = Vec::new();

    for call in calls {
        let Some((cs, variable_base)) = call.linkable_segments() else {
            unmatched_calls.push(call.clone());
            continue;
        };
        let same: Vec<usize> = by_len
            .get(&cs.len())
            .map(|v| {
                v.iter()
                    .copied()
                    .filter(|&i| method_ok(call, &routes[i]))
                    .collect()
            })
            .unwrap_or_default();
        let mut hits: Vec<usize> = same
            .iter()
            .copied()
            .filter(|&i| all_match(&cs, &segs[i]))
            .collect();
        let tier1 = !hits.is_empty();
        if !tier1 {
            hits = (0..routes.len())
                .filter(|&i| method_ok(call, &routes[i]) && stripped_match(&cs, &segs[i]))
                .collect();
        }
        if hits.is_empty() {
            hits = same
                .iter()
                .copied()
                .filter(|&i| placeholder_match(&cs, &segs[i]))
                .collect();
        }
        if hits.is_empty() {
            unmatched_calls.push(call.clone());
            continue;
        }
        // a variable base hides which service the call reaches, so never exact
        let exact = call.confidence == "exact"
            && !variable_base
            && call.host.is_none()
            && tier1
            && hits.len() == 1;
        for i in hits {
            used[i] = true;
            links.push(HttpLink {
                call: call.clone(),
                route: routes[i].clone(),
                confidence: if exact { "exact" } else { "possible" },
            });
        }
    }

    links.sort_by(|a, b| {
        call_key(&a.call)
            .cmp(&call_key(&b.call))
            .then_with(|| route_key(&a.route).cmp(&route_key(&b.route)))
    });
    unmatched_calls.sort_by(|a, b| call_key(a).cmp(&call_key(b)));
    let mut unmatched_routes: Vec<HttpRoute> = routes
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(r, _)| r.clone())
        .collect();
    unmatched_routes.sort_by(|a, b| route_key(a).cmp(&route_key(b)));
    HttpLinks {
        links,
        unmatched_calls,
        unmatched_routes,
    }
}
