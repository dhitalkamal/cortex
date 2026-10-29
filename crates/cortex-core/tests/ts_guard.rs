// guard for the ts/tsx false-positive cleanup: after every binding kind is
// handled, genuinely undefined names are still reported, exactly once each.
use cortex_core::Engine;

// every diagnostic message from single-file mode (open).
fn messages(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open(path, src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

// every diagnostic message from whole-program mode (load_files).
fn loaded(path: &str, src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(vec![(path.to_string(), src.to_string())]);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|m| m.to_string()).collect()
}

#[test]
fn tsx_file_using_every_binding_kind_reports_only_the_two_undefined_names() {
    let src = "\
import { useState } from 'react';
import Button from '@/components/button';
import { helper as aid } from '@/lib/helper';
import * as utils from '@/lib/utils';
import type { Item } from '@/types';
import { Panel } from './panel';
import * as Ui from './ui';

function first<T>(xs: T[]): T {
  return xs[0];
}

export function Card({ title, items }: { title: string; items: Item[] }) {
  const [count, setCount] = useState(0);
  const label = aid(title);
  let total = 0;
  for (const it of items) {
    total += it.id;
  }
  try {
    JSON.parse(label);
  } catch (e) {
    console.log(e);
  }
  const wait = async (): Promise<void> => {
    setTimeout(() => setCount(count + 1), 10);
  };
  utils.run(first(items), wait, total);
  ghost();
  return (
    <div>
      <Button />
      <Panel />
      <Ui.Inner />
      <Missing />
    </div>
  );
}
";
    let expected = s(&[
        "unresolved reference `ghost`",
        "unresolved reference `Missing`",
    ]);
    assert_eq!(messages("m.tsx", src), expected);
    // whole-program mode also adds unused-import checks, filtered separately
    let unresolved: Vec<String> = loaded("m.tsx", src)
        .into_iter()
        .filter(|m| !m.contains("unused"))
        .collect();
    assert_eq!(unresolved, expected);
}

#[test]
fn ts_file_reports_undefined_call_and_undefined_type() {
    let src = "\
function run() {
  phantom.go();
  let x: Nope;
  return x;
}
";
    assert_eq!(
        messages("m.ts", src),
        s(&["unresolved reference `phantom`", "unresolved type `Nope`"])
    );
}

#[test]
fn undefined_name_in_nested_arrow_callback_is_reported_once() {
    let src = "const f = (xs: number[]) => xs.map((x) => () => ghost(x));\n";
    assert_eq!(messages("m.ts", src), s(&["unresolved reference `ghost`"]));
}

#[test]
fn undefined_name_in_destructured_default_is_reported_once() {
    let src = "const f = ({ a = ghost() }: { a?: number }) => a;\n";
    assert_eq!(messages("m.ts", src), s(&["unresolved reference `ghost`"]));
}

#[test]
fn undefined_name_in_class_method_is_reported_once() {
    let src = "class K {\n  m() {\n    return ghost();\n  }\n}\n";
    assert_eq!(messages("m.ts", src), s(&["unresolved reference `ghost`"]));
}

#[test]
fn param_used_in_a_sibling_function_is_reported() {
    let src = "function a(p: number) { return p; }\nfunction b() { return p; }\n";
    assert_eq!(messages("m.ts", src), s(&["unresolved reference `p`"]));
}

#[test]
fn local_used_in_a_sibling_function_is_reported() {
    let src = "function a() { const inner = 1; return inner; }\nfunction b() { return inner; }\n";
    assert_eq!(messages("m.ts", src), s(&["unresolved reference `inner`"]));
}

#[test]
fn type_param_used_outside_its_declaration_is_reported() {
    let src = "function id<T>(x: T): T { return x; }\nlet y: T;\n";
    assert_eq!(messages("m.ts", src), s(&["unresolved type `T`"]));
}

#[test]
fn uppercase_jsx_tag_beside_lowercase_tag_reports_one_diagnostic() {
    let src = "export function App() {\n  return <div><Missing /></div>;\n}\n";
    assert_eq!(
        messages("m.tsx", src),
        s(&["unresolved reference `Missing`"])
    );
}

#[test]
fn unused_import_is_reported_and_used_imports_are_not() {
    let src = "\
import { used } from './a';
import Dflt from './b';
import * as ns from './c';
import { dead } from './d';

used();
Dflt();
ns.go();
";
    let files = vec![
        ("a.ts", "export function used() {}\n"),
        ("b.ts", "export default function b() {}\n"),
        ("c.ts", "export function go() {}\n"),
        ("d.ts", "export function dead() {}\n"),
        ("m.ts", src),
    ];
    let mut engine = Engine::new();
    engine.load_files(
        files
            .into_iter()
            .map(|(p, c)| (p.to_string(), c.to_string()))
            .collect(),
    );
    let unused: Vec<String> = engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .filter(|m| m.contains("unused import"))
        .collect();
    assert_eq!(unused, s(&["unused import `dead`"]));
}
