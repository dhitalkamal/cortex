// a named import whose target is a namespace makes `ns.member` a use of the
// member; qualified types inside a sibling namespace resolve the same way
use cortex_core::Engine;

fn load(files: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    engine.load_files(
        files
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect(),
    );
    engine
}

// uses of the def `name` found at the given 0-based occurrence in `file`
fn uses_nth(engine: &Engine, file: &str, name: &str, nth: usize) -> usize {
    let id = engine.id_of(file).unwrap();
    let g = engine.graph();
    let mut defs: Vec<_> = g
        .definitions()
        .into_iter()
        .filter(|d| d.file == id && d.name == name)
        .collect();
    defs.sort_by_key(|d| d.start_byte);
    let res = cortex_core::index::Index::new(g).resolve_all();
    res.use_count(&defs[nth])
}

#[test]
fn named_import_of_a_namespace_uses_its_members() {
    let e = load(&[
        ("src/util.ts", "export namespace util {\n  export function assertNever(x: never): never { throw x; }\n  export function other(): void {}\n}\n"),
        ("src/en.ts", "import { util } from './util.js';\nexport const f = (i: never) => util.assertNever(i);\n"),
    ]);
    assert!(uses_nth(&e, "src/util.ts", "assertNever", 0) > 0);
    assert_eq!(uses_nth(&e, "src/util.ts", "other", 0), 0);
}

#[test]
fn qualified_type_in_a_sibling_namespace_uses_the_member() {
    let src = "export interface Typed<I = unknown> { a: I }\n\
export declare namespace Typed {\n  export type Infer<S extends Typed> = S['a'];\n}\n\
export interface Schema<I = unknown> extends Typed<I> {}\n\
export declare namespace Schema {\n  export type Infer<S extends Typed> = Typed.Infer<S>;\n}\n";
    let e = load(&[("a.ts", src)]);
    assert!(
        uses_nth(&e, "a.ts", "Infer", 0) > 0,
        "Typed.Infer used from Schema.Infer"
    );
}

#[test]
fn module_augmentation_interface_is_exported() {
    let src = "import * as z from 'zod/mini';\ndeclare module 'zod/v4/core' {\n  interface $ZodType {\n    _core(): string;\n  }\n}\nexport const a = z;\n";
    let e = load(&[("m.ts", src)]);
    let id = e.id_of("m.ts").unwrap();
    let d = e
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == "$ZodType")
        .unwrap();
    assert!(
        d.exported,
        "augmentation members describe something outside the file"
    );
}

// exported namespace members and augmentations are public API: an unused one
// reads `exported`, like a top-level export
#[test]
fn exported_namespace_member_has_the_exported_reach_note() {
    let e = load(&[
        ("src/u.ts", "export namespace util {\n  export function find(): void {}\n  function hidden(): void {}\n}\n"),
        ("src/t.test.ts", "declare module 'zod/v4' {\n  interface ZodType { x(): void }\n}\nexport {};\n"),
    ]);
    let g = e.graph();
    let note = |file: &str, name: &str| {
        let id = e.id_of(file).unwrap();
        let d = g
            .definitions()
            .into_iter()
            .find(|d| d.file == id && d.name == name)
            .unwrap();
        g.reach_note(&d)
    };
    assert_eq!(note("src/u.ts", "find"), Some("exported"));
    assert_eq!(note("src/u.ts", "hidden"), None);
    assert_eq!(note("src/t.test.ts", "ZodType"), Some("exported"));
}
