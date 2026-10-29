// tests for graph_layout::layout: deterministic force layout in [0,1000]^2.
use std::collections::BTreeMap;

use cortex_agent::graph_layout::layout;

type Edges = BTreeMap<(usize, usize), u32>;

fn edges(list: &[((usize, usize), u32)]) -> Edges {
    list.iter().cloned().collect()
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

#[test]
fn same_input_same_output() {
    let e = edges(&[((0, 1), 5), ((1, 2), 1), ((2, 3), 2)]);
    assert_eq!(layout(5, &e, 42), layout(5, &e, 42));
}

#[test]
fn points_stay_in_the_box() {
    let e = edges(&[((0, 1), 9), ((1, 2), 3), ((3, 4), 1), ((0, 4), 2)]);
    let pts = layout(8, &e, 7);
    assert_eq!(pts.len(), 8);
    for (x, y) in pts {
        assert!(x.is_finite() && y.is_finite());
        assert!((0.0..=1000.0).contains(&x), "x out of box: {x}");
        assert!((0.0..=1000.0).contains(&y), "y out of box: {y}");
    }
}

#[test]
fn connected_nodes_end_closer_than_unconnected() {
    let e = edges(&[((0, 1), 20)]);
    let pts = layout(3, &e, 1);
    assert!(dist(pts[0], pts[1]) < dist(pts[0], pts[2]));
    assert!(dist(pts[0], pts[1]) < dist(pts[1], pts[2]));
}

#[test]
fn zero_nodes_is_empty() {
    assert!(layout(0, &Edges::new(), 1).is_empty());
}

#[test]
fn one_node_is_one_point_in_the_box() {
    let pts = layout(1, &Edges::new(), 1);
    assert_eq!(pts.len(), 1);
    assert!((0.0..=1000.0).contains(&pts[0].0));
    assert!((0.0..=1000.0).contains(&pts[0].1));
}

#[test]
fn different_seeds_can_differ() {
    let e = edges(&[((0, 1), 1), ((1, 2), 1), ((2, 3), 1)]);
    let any_diff = (1..8u64).any(|s| layout(4, &e, s) != layout(4, &e, 0));
    assert!(any_diff, "seed has no effect on the layout");
}
