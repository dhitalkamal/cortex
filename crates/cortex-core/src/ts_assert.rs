//! js/ts type-level assertion aliases: `type verify = Expect<Equal<A, B>>`.
//! The alias exists so the compiler checks the assertion; nothing ever names
//! it, so it must not be reported as an unused definition.

use ropey::Rope;
use tree_sitter::Node;

use crate::walk::Up;

/// Helper names that make an alias an assertion, besides any `Expect*` or
/// `Assert*` name.
const ASSERT_HELPERS: &[&str] = &[
    "Equal",
    "Equals",
    "IsEqual",
    "IsExact",
    "TypeEqual",
    "Extends",
    "IsTrue",
    "IsFalse",
];

/// Whether `name` (the name node of a definition) is a type alias whose value
/// is a call of an assertion helper, such as `Expect<Equal<A, B>>` or
/// `util.AssertEqual<A, B>`.
pub(crate) fn is_assertion_alias<'t>(name: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> bool {
    let Some(decl) = up.up(name).filter(|d| d.kind() == "type_alias_declaration") else {
        return false;
    };
    let Some(value) = decl.child_by_field_name("value") else {
        return false;
    };
    if value.kind() != "generic_type" {
        return false;
    }
    let Some(helper) = value.child_by_field_name("name") else {
        return false;
    };
    // `a.b.Expect<..>`: the helper is the last segment
    let helper = if helper.kind() == "nested_type_identifier" {
        helper.child_by_field_name("name").unwrap_or(helper)
    } else {
        helper
    };
    let text = rope.byte_slice(helper.byte_range()).to_string();
    is_assertion_name(&text)
}

fn is_assertion_name(name: &str) -> bool {
    ["Expect", "Assert"].iter().any(|p| helper_word(name, p)) || ASSERT_HELPERS.contains(&name)
}

// `Expect`, `ExpectTrue`, `AssertEqual`, but not `ExpectedShape` or
// `AssertionError`: the prefix must be a whole camel-case word
fn helper_word(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .is_some_and(|rest| rest.chars().next().is_none_or(|c| c.is_ascii_uppercase()))
}
