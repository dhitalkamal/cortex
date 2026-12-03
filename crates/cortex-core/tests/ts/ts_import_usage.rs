// an import counts as used when referenced in jsx, in a type position, via an
// alias, or in a normal expression. a truly unused import is still reported.
// whole-program mode (load_files) is required for unused diagnostics.
use cortex_core::Engine;

// all "unused import" messages for the loaded files, in graph order.
fn unused_imports(files: &[(&str, &str)]) -> Vec<String> {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
    );
    engine
        .graph()
        .diagnostics()
        .iter()
        .filter(|d| d.message.contains("unused import"))
        .map(|d| d.message.clone())
        .collect()
}

// single-file helper
fn check(path: &str, src: &str) -> Vec<String> {
    unused_imports(&[(path, src)])
}

fn none() -> Vec<String> {
    Vec::new()
}

fn one(name: &str) -> Vec<String> {
    vec![format!("unused import `{name}`")]
}

#[test]
fn import_used_only_as_self_closing_jsx_is_used() {
    let src = "import { Button } from '@/components/ui/button';\n\
export function App() { return <Button />; }\n";
    assert_eq!(check("m.tsx", src), none());
}

#[test]
fn import_used_only_as_paired_jsx_is_used() {
    let src = "import { Button } from '@/components/ui/button';\n\
export function App() { return <Button>x</Button>; }\n";
    assert_eq!(check("m.tsx", src), none());
}

#[test]
fn namespace_import_used_as_member_tag_is_used() {
    let src = "import * as UI from '@/ui';\n\
export function App() { return <UI.Button />; }\n";
    assert_eq!(check("m.tsx", src), none());
}

#[test]
fn default_import_used_as_tag_is_used() {
    let src = "import Button from '@/button';\n\
export function App() { return <Button />; }\n";
    assert_eq!(check("m.tsx", src), none());
}

#[test]
fn import_used_only_in_jsx_attribute_value_is_used() {
    let src = "import { A } from '@/a';\nimport { helper } from '@/h';\n\
export function App() { return <A render={helper} />; }\n";
    assert_eq!(check("m.tsx", src), none());
}

#[test]
fn import_used_only_in_variable_annotation_is_used() {
    let src = "import { Props } from '@/p';\nexport let x: Props;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_param_type_is_used() {
    let src = "import { Props } from '@/p';\nexport function f(p: Props) { return p; }\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_return_type_is_used() {
    let src = "import { Out } from '@/o';\n\
export function f(): Out { return null as never; }\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_as_generic_argument_is_used() {
    let src = "import { Item } from '@/i';\nexport let xs: Array<Item> = [];\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_as_call_type_argument_is_used() {
    let src = "import { Item } from '@/i';\n\
declare function useState<T>(): T;\nexport const s = useState<Item>();\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_extends_clause_is_used() {
    let src = "import { Base } from '@/b';\nexport class C extends Base {}\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_implements_clause_is_used() {
    let src = "import { Iface } from '@/i';\nexport class C implements Iface {}\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_type_alias_array_is_used() {
    let src = "import { Item } from '@/i';\nexport type A = Item[];\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_satisfies_is_used() {
    let src = "import { Item } from '@/i';\nexport const v = {} satisfies Item;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_as_assertion_is_used() {
    let src = "import { Item } from '@/i';\nexport const v = {} as Item;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_only_in_typeof_is_used() {
    let src = "import { cfg } from '@/c';\nexport type T = typeof cfg;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn aliased_import_used_under_alias_is_used() {
    let src = "import { a as b } from '@/a';\nexport const v = b();\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn type_only_import_statement_used_in_type_is_used() {
    let src = "import type { X } from '@/x';\nexport let v: X;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn inline_type_import_used_in_type_is_used() {
    let src = "import { type X } from '@/x';\nexport let v: X;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_as_call_is_used() {
    let src = "import { helper } from '@/h';\nexport const v = helper();\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_used_as_member_base_is_used() {
    let src = "import { cfg } from '@/c';\nexport const v = cfg.name;\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_passed_as_argument_is_used() {
    let src = "import { helper } from '@/h';\ndeclare function foo(f: unknown): void;\n\
foo(helper);\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_re_exported_is_used() {
    let src = "import { helper } from '@/h';\nexport { helper };\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn import_in_shorthand_object_property_is_used() {
    let src = "import { helper } from '@/h';\nexport const o = { helper };\n";
    assert_eq!(check("m.ts", src), none());
}

#[test]
fn never_referenced_import_is_reported_ts() {
    let src = "import { Unused } from '@/x';\nexport const v = 1;\n";
    assert_eq!(check("m.ts", src), one("Unused"));
}

#[test]
fn never_referenced_import_is_reported_tsx() {
    let src = "import { Unused } from '@/x';\n\
export function App() { return <div />; }\n";
    assert_eq!(check("m.tsx", src), one("Unused"));
}

#[test]
fn only_the_unused_name_in_a_mixed_import_is_reported() {
    let src = "import { Used, Unused } from '@/x';\nexport const v = Used();\n";
    assert_eq!(check("m.ts", src), one("Unused"));
}

#[test]
fn only_the_unused_name_in_a_mixed_import_is_reported_tsx() {
    let src = "import { Used, Unused } from '@/x';\n\
export function App() { return <Used />; }\n";
    assert_eq!(check("m.tsx", src), one("Unused"));
}

#[test]
fn multi_file_jsx_and_type_uses_of_existing_module_are_used() {
    let button = "export function Button() { return <b />; }\n\
export type Props = { n: number };\n";
    let app = "import { Button, Props } from './button';\n\
export function App(p: Props) { return <Button />; }\n";
    assert_eq!(
        unused_imports(&[("button.tsx", button), ("m.tsx", app)]),
        none()
    );
}

#[test]
fn multi_file_unused_import_of_existing_module_is_reported() {
    let lib = "export function used() { return 1; }\n\
export function dead() { return 2; }\n";
    let app = "import { used, dead } from './lib';\nexport const v = used();\n";
    assert_eq!(
        unused_imports(&[("lib.ts", lib), ("m.ts", app)]),
        one("dead")
    );
}
