// every ts/tsx import binds its names in the importing file whether or not
// the module resolves, so using them never reports an unresolved reference.
// '@/' and '~/' are path aliases, never scoped npm packages. '@/*' maps to
// src/* when tsconfig.json declares it under compilerOptions.paths.
use cortex_core::module::is_bare_package_specifier;
use cortex_core::{Engine, Symbol};

// load files as one program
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

// load files as one program and return every diagnostic message
fn messages_of(files: &[(&str, &str)]) -> Vec<String> {
    load(files)
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

// a lone file whose body calls `name` after the given import line
fn call_messages(path: &str, import: &str, name: &str) -> Vec<String> {
    let src = format!("{import}\nexport function run() {{ return {name}(); }}\n");
    messages_of(&[(path, &src)])
}

#[test]
fn relative_named_import_of_missing_module_binds_in_ts() {
    let got = call_messages("a.ts", "import { go } from './missing';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn at_alias_named_import_of_missing_module_binds_in_ts() {
    let got = call_messages("a.ts", "import { go } from '@/lib/missing';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn tilde_alias_named_import_of_missing_module_binds_in_ts() {
    let got = call_messages("a.ts", "import { go } from '~/lib/missing';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn bare_package_named_import_binds_in_ts() {
    let got = call_messages("a.ts", "import { go } from 'some-pkg';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn scoped_package_named_import_binds_in_ts() {
    let got = call_messages("a.ts", "import { go } from '@scope/pkg';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn default_import_binds_in_ts() {
    let got = call_messages("a.ts", "import go from '@/lib/missing';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn aliased_import_binds_the_local_name_in_ts() {
    let got = call_messages("a.ts", "import { go as go2 } from '@/lib/missing';", "go2");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn namespace_import_binds_in_ts() {
    let got = call_messages("a.ts", "import * as ns from '@/lib/missing';", "ns.go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn type_only_import_binds_in_ts() {
    let src = "import type { Props } from '@/types/missing';\n\
export const p: Props = {} as Props;\n";
    assert_eq!(messages_of(&[("a.ts", src)]), Vec::<String>::new());
}

#[test]
fn inline_type_modifier_import_binds_in_ts() {
    let src = "import { type Props } from '@/types/missing';\n\
export const p: Props = {} as Props;\n";
    assert_eq!(messages_of(&[("a.ts", src)]), Vec::<String>::new());
}

#[test]
fn at_alias_named_import_used_as_jsx_binds_in_tsx() {
    let src = "import { Button } from '@/components/ui/button';\n\
export function App() { return <Button />; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn at_alias_named_import_used_as_call_binds_in_tsx() {
    let got = call_messages("a.tsx", "import { go } from '@/lib/missing';", "go");
    assert_eq!(got, Vec::<String>::new());
}

#[test]
fn tilde_alias_import_used_as_jsx_binds_in_tsx() {
    let src = "import { Button } from '~/components/button';\n\
export function App() { return <div><Button>hi</Button></div>; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn default_import_used_as_jsx_binds_in_tsx() {
    let src = "import Button from '@/components/ui/button';\n\
export function App() { return <Button />; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn aliased_import_used_as_jsx_binds_in_tsx() {
    let src = "import { Button as Btn } from '@/components/ui/button';\n\
export function App() { return <Btn />; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn namespace_import_member_tag_binds_in_tsx() {
    let src = "import * as UI from '@/components/ui';\n\
export function App() { return <UI.Button />; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn bare_package_import_used_as_jsx_binds_in_tsx() {
    let src = "import { Dialog } from '@radix-ui/react-dialog';\n\
export function App() { return <Dialog />; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn type_only_imports_bind_in_tsx() {
    let src = "import type { A } from '@/types/a';\n\
import { type B } from '@/types/b';\n\
export function App(p: A, q: B) { return <div />; }\n";
    assert_eq!(messages_of(&[("App.tsx", src)]), Vec::<String>::new());
}

#[test]
fn name_that_is_not_imported_is_still_unresolved_in_tsx() {
    let src = "import { Button } from '@/components/ui/button';\n\
export function App() { return <Card><Button /></Card>; }\n";
    let got = messages_of(&[("App.tsx", src)]);
    assert_eq!(got.len(), 1, "only Card is unresolved: {got:?}");
    assert!(got[0].contains("Card"), "{got:?}");
}

#[test]
fn alias_specifiers_are_never_scoped_npm_packages() {
    for spec in [
        "@/x",
        "@/components/ui/button",
        "~/x",
        "~/components/ui/button",
    ] {
        assert!(!is_bare_package_specifier(spec), "{spec}");
    }
}

#[test]
fn real_scoped_and_plain_packages_are_still_bare_packages() {
    for spec in ["@scope/pkg", "@testing-library/react", "react", "some-pkg"] {
        assert!(is_bare_package_specifier(spec), "{spec}");
    }
}

const TSCONFIG: &str = r#"{
  "compilerOptions": {
    "baseUrl": ".",
    "paths": { "@/*": ["src/*"] }
  }
}
"#;
const BUTTON_TSX: &str = "export function Button() { return <button/>; }\n";
const APP_TSX: &str = "import { Button } from '@/components/ui/button';\n\
export function App() { return <Button />; }\n";

// resolve the Button reference in src/App.tsx
fn resolve_button(engine: &Engine) -> Vec<Symbol> {
    let app = engine.id_of("src/App.tsx").expect("app loaded");
    let r = engine
        .graph()
        .references()
        .into_iter()
        .rfind(|r| r.file == app && r.name == "Button")
        .expect("Button reference");
    engine.graph().resolve(&r)
}

#[test]
fn at_alias_resolves_to_src_definition_with_tsconfig_paths() {
    let engine = load(&[
        ("tsconfig.json", TSCONFIG),
        ("src/components/ui/button.tsx", BUTTON_TSX),
        ("src/App.tsx", APP_TSX),
    ]);
    let button = engine.id_of("src/components/ui/button.tsx").unwrap();
    let target = resolve_button(&engine);
    assert_eq!(target.len(), 1, "one Button definition: {target:?}");
    assert_eq!(target[0].file, button);
}

#[test]
fn at_alias_picks_the_src_file_over_a_same_named_decoy() {
    let engine = load(&[
        ("tsconfig.json", TSCONFIG),
        ("decoy/Button.tsx", BUTTON_TSX),
        ("src/components/ui/button.tsx", BUTTON_TSX),
        ("src/App.tsx", APP_TSX),
    ]);
    let button = engine.id_of("src/components/ui/button.tsx").unwrap();
    let target = resolve_button(&engine);
    assert_eq!(target.len(), 1, "only the src Button: {target:?}");
    assert_eq!(target[0].file, button);
}

#[test]
fn at_alias_with_tsconfig_but_no_matching_file_still_binds() {
    // nothing defines src/components/ui/button, the name still binds
    let files = [("tsconfig.json", TSCONFIG), ("src/App.tsx", APP_TSX)];
    assert_eq!(messages_of(&files), Vec::<String>::new());
}
