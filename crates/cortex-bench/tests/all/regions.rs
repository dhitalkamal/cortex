use cortex_bench::regions::FileRegions;

const SRC: &str = "\
fn live() { helper(); }
#[cfg(feature = \"x\")]
fn gated() {
    helper();
}
#[cfg(test)]
mod tests {
    fn t() { helper(); }
}
macro_rules! m {
    () => { helper() };
}
fn args() { println!(\"{}\", helper()); }
#[cfg(not(unix))]
mod win {
    fn deep() { helper(); }
}
";

#[test]
fn plain_code_is_neither_gated_nor_macro() {
    let r = FileRegions::of(SRC);
    assert!(!r.cfg_gated(1, 13));
    assert!(!r.in_macro(1, 13));
}

#[test]
fn cfg_feature_item_body_is_gated_including_its_name() {
    let r = FileRegions::of(SRC);
    assert!(r.cfg_gated(3, 4), "fn name");
    assert!(r.cfg_gated(4, 5), "body");
}

#[test]
fn cfg_test_is_not_gated_because_the_oracle_enables_it() {
    let r = FileRegions::of(SRC);
    assert!(!r.cfg_gated(8, 14));
}

#[test]
fn nested_items_inherit_an_outer_cfg() {
    let r = FileRegions::of(SRC);
    assert!(r.cfg_gated(16, 17));
}

#[test]
fn macro_definition_bodies_and_invocation_args_are_macro_regions() {
    let r = FileRegions::of(SRC);
    assert!(r.in_macro(11, 13), "macro_rules body");
    assert!(r.in_macro(13, 29), "println args");
    assert!(!r.in_macro(13, 4), "fn name before the macro");
}

#[test]
fn out_of_range_positions_are_plain() {
    let r = FileRegions::of(SRC);
    assert!(!r.cfg_gated(999, 1));
    assert!(!r.in_macro(1, 999));
}

#[test]
fn members_of_trait_impls_are_flagged_by_their_name_only() {
    let src = "\
impl Service for S {
    type Error = E;
    fn call(&mut self) { let local = 1; }
}
impl S {
    fn inherent(&self) {}
}
";
    let r = FileRegions::of(src);
    assert!(r.trait_impl_member(2, 10), "assoc type name");
    assert!(r.trait_impl_member(3, 8), "method name");
    // a local inside the method is an ordinary binding
    assert!(!r.trait_impl_member(3, 30));
    // inherent impls are not trait impls
    assert!(!r.trait_impl_member(6, 8));
}
