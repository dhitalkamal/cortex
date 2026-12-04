// `import * as ns from "./m"` then `ns.member` (or `ns.Type`) uses the
// definition in the target module, also through an index barrel. Without it,
// exported helpers of a util module show 0 uses.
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

// number of usages of the definition `name` in `file`
fn uses(engine: &Engine, file: &str, name: &str) -> usize {
    let id = engine.id_of(file).unwrap();
    let def = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == id && d.name == name)
        .unwrap_or_else(|| panic!("no def {name}"));
    engine.graph().usages(&def).len()
}

fn messages(engine: &Engine) -> Vec<String> {
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

const UTIL: &str = "export function helper(): number { return 1; }\nexport function lonely(): number { return 2; }\nexport interface Opts { a: number }\n";

#[test]
fn namespace_member_call_counts_as_use() {
    let e = load(&[
        ("src/util.ts", UTIL),
        (
            "src/use.ts",
            "import * as u from './util.js';\nexport const x = u.helper();\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/util.ts", "helper"), 1);
    assert_eq!(uses(&e, "src/util.ts", "lonely"), 0);
}

#[test]
fn namespace_member_type_counts_as_use() {
    let e = load(&[
        ("src/util.ts", UTIL),
        (
            "src/use.ts",
            "import * as u from './util.js';\nexport const x: u.Opts = { a: 1 };\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/util.ts", "Opts"), 1);
}

#[test]
fn namespace_member_through_barrel_counts_as_use() {
    let e = load(&[
        ("src/core/index.ts", "export * from './util.js';\n"),
        ("src/core/util.ts", UTIL),
        (
            "src/use.ts",
            "import * as core from './core/index.js';\nexport const x = core.helper();\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/core/util.ts", "helper"), 1);
    assert_eq!(messages(&e), Vec::<String>::new());
}

#[test]
fn named_import_through_barrel_counts_as_use() {
    let e = load(&[
        ("src/core/index.ts", "export * from './util.js';\n"),
        ("src/core/util.ts", UTIL),
        (
            "src/use.ts",
            "import { helper } from './core/index.js';\nexport const x = helper();\n",
        ),
    ]);
    // the import site counts too, same as a direct named import
    let direct = load(&[
        ("src/util.ts", UTIL),
        (
            "src/use.ts",
            "import { helper } from './util.js';\nexport const x = helper();\n",
        ),
    ]);
    assert_eq!(
        uses(&e, "src/core/util.ts", "helper"),
        uses(&direct, "src/util.ts", "helper")
    );
}

#[test]
fn unknown_member_of_namespace_stays_quiet() {
    let e = load(&[
        ("src/util.ts", UTIL),
        (
            "src/use.ts",
            "import * as u from './util.js';\nexport const x = u.missing();\n",
        ),
    ]);
    assert_eq!(messages(&e), Vec::<String>::new());
}

#[test]
fn member_of_a_non_namespace_object_is_not_a_use() {
    let e = load(&[
        ("src/util.ts", UTIL),
        (
            "src/use.ts",
            "const u = { helper() { return 1; } };\nexport const x = u.helper();\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/util.ts", "helper"), 0);
}

#[test]
fn reexport_with_source_counts_as_use_of_the_definition() {
    let e = load(&[
        ("src/core/util.ts", UTIL),
        (
            "src/mini.ts",
            "export { helper as help } from './core/util.js';\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/core/util.ts", "helper"), 1);
    assert_eq!(uses(&e, "src/core/util.ts", "lonely"), 0);
}

#[test]
fn local_export_list_is_not_a_reexport() {
    let e = load(&[("src/a.ts", "function go() {}\nexport { go };\n")]);
    assert_eq!(messages(&e), Vec::<String>::new());
}

#[test]
fn generic_call_and_reexport_chain_count_as_uses() {
    let e = load(&[
        ("src/core/util.ts", "export function derived<T>(x: T): T { return x; }\nexport class Gen {}\n"),
        ("src/core/index.ts", "export { Gen } from './util.js';\n"),
        (
            "src/classic/s.ts",
            "import * as util from '../core/util.js';\nexport const a = /*@__PURE__*/ util.derived<string>('x');\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/core/util.ts", "derived"), 1);
    assert_eq!(uses(&e, "src/core/util.ts", "Gen"), 1);
}

// `export * from "./m"` is a real edge: a non-index module forwards everything
// m exports, one or more levels deep
#[test]
fn export_star_edge_in_a_plain_module_forwards_members() {
    let e = load(&[
        ("src/schemas.ts", UTIL),
        ("src/external.ts", "export * from './schemas.js';\n"),
        (
            "src/use.ts",
            "import * as z from './external.js';\nexport const x = z.helper();\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/schemas.ts", "helper"), 1);
    assert_eq!(uses(&e, "src/schemas.ts", "lonely"), 0);
}

#[test]
fn export_star_chain_two_levels_deep() {
    let e = load(&[
        ("src/schemas.ts", UTIL),
        ("src/external.ts", "export * from './schemas.js';\n"),
        ("src/mid.ts", "export * from './external.js';\n"),
        (
            "src/use.ts",
            "import { helper } from './mid.js';\nexport const x = helper();\n",
        ),
    ]);
    assert!(uses(&e, "src/schemas.ts", "helper") >= 1);
}

#[test]
fn unrelated_sibling_is_not_reached_by_a_plain_module() {
    let e = load(&[
        ("src/schemas.ts", UTIL),
        (
            "src/other.ts",
            "export function helper(): number { return 3; }\n",
        ),
        ("src/external.ts", "export * from './other.js';\n"),
        (
            "src/use.ts",
            "import * as z from './external.js';\nexport const x = z.helper();\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/schemas.ts", "helper"), 0);
    assert_eq!(uses(&e, "src/other.ts", "helper"), 1);
}

#[test]
fn export_star_cycle_terminates() {
    let e = load(&[
        (
            "src/a.ts",
            "export * from './b.js';\nexport function fa() {}\n",
        ),
        ("src/b.ts", "export * from './a.js';\n"),
        (
            "src/use.ts",
            "import * as z from './b.js';\nexport const x = z.fa();\n",
        ),
    ]);
    assert_eq!(uses(&e, "src/a.ts", "fa"), 1);
}
