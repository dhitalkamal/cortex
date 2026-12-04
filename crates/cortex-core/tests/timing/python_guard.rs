use cortex_core::Engine;

// open a python file and return every diagnostic message
fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("m.py", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn file_using_every_binding_kind_reports_only_the_two_undefined_names() {
    let src = "\
import os
from pathlib import Path

class Err(Exception):
    pass

def open_it():
    return None

def risky():
    return None

def add(a, b=1):
    return a + b

def main(items):
    with open_it() as f:
        f.read()
    for item in items:
        print(item)
    doubled = [x * 2 for x in items]
    try:
        risky()
    except Err as e:
        print(e)
    ghost()
    phantom.attr()
    return os.getpid(), Path.home(), add(1), (lambda n: n * n)(2), doubled
";
    assert_eq!(
        messages(src),
        vec![
            "unresolved reference `ghost`".to_string(),
            "unresolved reference `phantom`".to_string(),
        ]
    );
}

#[test]
fn undefined_call_inside_a_lambda_body_is_still_reported() {
    let msgs = messages("f = lambda n: ghost(n)\n");
    assert_eq!(msgs, vec!["unresolved reference `ghost`".to_string()]);
}

#[test]
fn undefined_call_inside_a_with_body_is_still_reported() {
    let src = "def open_it():\n    return None\n\nwith open_it() as f:\n    ghost(f)\n";
    let msgs = messages(src);
    assert_eq!(msgs, vec!["unresolved reference `ghost`".to_string()]);
}

#[test]
fn name_bound_only_in_one_function_is_reported_in_another_function() {
    let src = "def a(p):\n    local = 1\n    return local\n\ndef b():\n    return local()\n";
    let msgs = messages(src);
    assert_eq!(msgs, vec!["unresolved reference `local`".to_string()]);
}

#[test]
fn name_bound_only_in_a_function_is_reported_at_module_level() {
    let src = "def a(p):\n    local = 1\n    return local\n\nlocal()\np()\n";
    let msgs = messages(src);
    assert_eq!(
        msgs,
        vec![
            "unresolved reference `local`".to_string(),
            "unresolved reference `p`".to_string(),
        ]
    );
}

#[test]
fn misspelled_builtins_are_still_reported() {
    for (src, name) in [
        ("lenn(x)\n", "lenn"),
        ("pritn(\"a\")\n", "pritn"),
        ("sorteed(items)\n", "sorteed"),
    ] {
        let msgs = messages(src);
        let want = format!("unresolved reference `{name}`");
        assert_eq!(
            msgs.iter().filter(|m| **m == want).count(),
            1,
            "src {src:?} gave {msgs:?}"
        );
    }
}

#[test]
fn plain_name_assigned_in_another_function_is_reported() {
    let src = "def a():\n    ctx = 1\n    ctx.real\n\ndef b():\n    ctx.real\n";
    assert_eq!(
        messages(src),
        vec!["unresolved reference `ctx`".to_string()]
    );
}

#[test]
fn walrus_name_bound_in_another_function_is_reported() {
    let src = "def a(d):\n    if (w := d):\n        w.real\n\ndef b():\n    w.real\n";
    assert_eq!(messages(src), vec!["unresolved reference `w`".to_string()]);
}

#[test]
fn unpacked_name_bound_in_another_function_is_reported() {
    let src = "def a(d):\n    u, k = d\n    u.real\n\ndef b():\n    u.real\n";
    assert_eq!(messages(src), vec!["unresolved reference `u`".to_string()]);
}

#[test]
fn function_local_assignment_does_not_leak_to_module_level() {
    let src = "def a():\n    v = 1\n\nv.real\n";
    assert_eq!(messages(src), vec!["unresolved reference `v`".to_string()]);
}
