use cortex_bench::model::{DefOutcome, Exclusion, Pos, Role, Site, SiteResult, UsageCounts};
use cortex_bench::score::{
    def_outcome, def_outcome_via_import, relativize, summarize, usage_counts,
};
use std::path::Path;

fn p(path: &str, line: usize, col: usize) -> Pos {
    Pos {
        path: path.into(),
        line,
        col,
    }
}

#[test]
fn relativize_strips_root_and_rejects_outside() {
    let root = Path::new("/work/repo");
    assert_eq!(
        relativize(root, Path::new("/work/repo/src/a.rs")),
        Some("src/a.rs".to_string())
    );
    assert_eq!(
        relativize(root, Path::new("/home/u/.rustup/lib/vec.rs")),
        None
    );
    // a sibling dir sharing the prefix string is still outside
    assert_eq!(relativize(root, Path::new("/work/repo2/src/a.rs")), None);
}

#[test]
fn def_outcome_buckets() {
    let a = p("src/a.rs", 3, 4);
    let b = p("src/b.rs", 9, 1);
    assert_eq!(
        def_outcome(std::slice::from_ref(&a), std::slice::from_ref(&a), false),
        DefOutcome::Agree
    );
    assert_eq!(
        def_outcome(std::slice::from_ref(&b), std::slice::from_ref(&a), false),
        DefOutcome::Wrong
    );
    assert_eq!(
        def_outcome(&[], std::slice::from_ref(&a), false),
        DefOutcome::Missed
    );
    assert_eq!(
        def_outcome(std::slice::from_ref(&a), &[], false),
        DefOutcome::Extra
    );
    assert_eq!(def_outcome(&[], &[], false), DefOutcome::BothEmpty);
    assert_eq!(def_outcome(&[], &[], true), DefOutcome::External);
}

#[test]
fn def_agree_matches_on_line_not_column() {
    // cortex may point at an item start while the oracle points at the name
    assert_eq!(
        def_outcome(&[p("src/a.rs", 3, 1)], &[p("src/a.rs", 3, 8)], false),
        DefOutcome::Agree
    );
}

// the right target plus a wrong one: an agent acting on the answer can pick
// the wrong one, so this is not an agreement (just `shell.command` listed a
// same-named test struct's field beside the real one)
#[test]
fn def_overlap_with_lines_the_oracle_lacks_is_pooled() {
    let hits = [p("src/a.rs", 3, 1), p("src/b.rs", 7, 1)];
    assert_eq!(
        def_outcome(&hits, &[p("src/b.rs", 7, 4)], false),
        DefOutcome::Pooled
    );
}

// rust-analyzer itself can answer with several targets (cfg twins, a
// shorthand field that is also a local): naming any of them is agreement
#[test]
fn def_inside_a_multi_target_oracle_answer_agrees() {
    let oracle = [p("src/a.rs", 3, 4), p("src/b.rs", 7, 4)];
    assert_eq!(
        def_outcome(&[p("src/b.rs", 7, 1)], &oracle, false),
        DefOutcome::Agree
    );
    let both = [p("src/a.rs", 3, 1), p("src/b.rs", 7, 1)];
    assert_eq!(def_outcome(&both, &oracle, false), DefOutcome::Agree);
}

#[test]
fn pooled_counts_against_precision_but_for_recall() {
    use DefOutcome::*;
    let s = summarize(&[
        r(Some(Agree), None),
        r(Some(Pooled), None),
        r(Some(Missed), None),
    ]);
    assert_eq!(s.def.pooled, 1);
    // precision: agree / (agree + pooled + wrong + extra) = 1 / 2
    assert_eq!(s.def_precision, Some(0.5));
    // recall: (agree + pooled) / (agree + pooled + wrong + missed) = 2 / 3
    assert_eq!(s.def_recall, Some(2.0 / 3.0));
}

#[test]
fn a_pooled_site_keeps_its_evidence() {
    let mut x = r(Some(DefOutcome::Pooled), None);
    cortex_bench::score::attach_evidence(
        &mut x,
        vec![p("a.rs", 1, 1), p("b.rs", 2, 1)],
        vec![p("b.rs", 2, 1)],
    );
    assert_eq!(x.cortex.len(), 2);
    assert_eq!(x.oracle.len(), 1);
}

// older baselines were written before the pooled count existed
#[test]
fn a_summary_without_a_pooled_count_still_loads() {
    let json =
        r#"{"agree":1,"wrong":0,"missed":0,"extra":0,"both_empty":0,"external":0,"import":0}"#;
    let d: cortex_bench::score::DefCounts = serde_json::from_str(json).unwrap();
    assert_eq!(d.pooled, 0);
}

#[test]
fn cortex_answer_for_an_external_target_is_wrong() {
    // oracle says std, cortex picked a same-named item in the repo
    assert_eq!(
        def_outcome(&[p("src/a.rs", 3, 1)], &[], true),
        DefOutcome::Wrong
    );
}

#[test]
fn cortex_stopping_at_an_explicit_import_of_an_external_item_is_import() {
    // cortex only indexes the repo, so the import line is its correct answer
    assert_eq!(
        def_outcome_via_import(&[p("src/a.rs", 3, 1)], &[], true, true),
        DefOutcome::Import
    );
    // the same import answer when the oracle found an in-repo target is wrong
    assert_eq!(
        def_outcome_via_import(&[p("src/a.rs", 3, 1)], &[p("src/b.rs", 1, 1)], false, true),
        DefOutcome::Wrong
    );
}

#[test]
fn usage_counts_compare_line_sets() {
    let cortex = [p("a.rs", 1, 1), p("a.rs", 2, 5), p("b.rs", 4, 1)];
    let oracle = [p("a.rs", 2, 9), p("b.rs", 4, 3), p("c.rs", 8, 1)];
    assert_eq!(
        usage_counts(&cortex, &oracle),
        UsageCounts {
            tp: 2,
            fp: 1,
            fn_: 1
        }
    );
}

#[test]
fn usage_counts_collapse_duplicate_lines() {
    let cortex = [p("a.rs", 2, 1), p("a.rs", 2, 9)];
    let oracle = [p("a.rs", 2, 5)];
    assert_eq!(
        usage_counts(&cortex, &oracle),
        UsageCounts {
            tp: 1,
            fp: 0,
            fn_: 0
        }
    );
}

fn site(in_macro: bool) -> Site {
    Site {
        pos: p("a.rs", 1, 1),
        byte: 0,
        name: "x".into(),
        role: Role::Ref,
        in_macro,
    }
}

fn r(def: Option<DefOutcome>, usages: Option<UsageCounts>) -> SiteResult {
    SiteResult {
        site: site(false),
        def,
        usages,
        cortex: vec![],
        oracle: vec![],
        excluded: None,
    }
}

#[test]
fn evidence_is_kept_only_when_the_tools_disagree() {
    use cortex_bench::score::attach_evidence;
    let a = vec![p("src/a.rs", 3, 1)];
    let b = vec![p("src/b.rs", 9, 1)];
    let mut agree = r(Some(DefOutcome::Agree), None);
    attach_evidence(&mut agree, a.clone(), a.clone());
    assert!(agree.cortex.is_empty() && agree.oracle.is_empty());

    let mut wrong = r(Some(DefOutcome::Wrong), None);
    attach_evidence(&mut wrong, a.clone(), b.clone());
    assert_eq!((wrong.cortex, wrong.oracle), (a.clone(), b.clone()));

    let mut partial = r(
        None,
        Some(UsageCounts {
            tp: 1,
            fp: 0,
            fn_: 2,
        }),
    );
    attach_evidence(&mut partial, a.clone(), b.clone());
    assert_eq!(partial.oracle, b);

    let mut exact = r(
        None,
        Some(UsageCounts {
            tp: 1,
            fp: 0,
            fn_: 0,
        }),
    );
    attach_evidence(&mut exact, a.clone(), a);
    assert!(exact.cortex.is_empty());
}

#[test]
fn summary_precision_and_recall() {
    use DefOutcome::*;
    let results = vec![
        r(Some(Agree), None),
        r(Some(Agree), None),
        r(Some(Agree), None),
        r(Some(Wrong), None),
        r(Some(Missed), None),
        r(Some(Missed), None),
        r(Some(Extra), None),
        r(Some(External), None),
        r(Some(BothEmpty), None),
        r(
            None,
            Some(UsageCounts {
                tp: 3,
                fp: 1,
                fn_: 0,
            }),
        ),
        r(
            None,
            Some(UsageCounts {
                tp: 1,
                fp: 0,
                fn_: 4,
            }),
        ),
    ];
    let s = summarize(&results);
    assert_eq!(s.sites, 11);
    assert_eq!(s.def.agree, 3);
    assert_eq!(s.def.external, 1);
    assert_eq!(s.def.import, 0);
    // precision: agree / (agree + wrong + extra) = 3 / 5
    assert_eq!(s.def_precision, Some(0.6));
    // recall: agree / (agree + wrong + missed) = 3 / 6
    assert_eq!(s.def_recall, Some(0.5));
    assert_eq!(
        s.usages,
        UsageCounts {
            tp: 4,
            fp: 1,
            fn_: 4
        }
    );
    assert_eq!(s.usage_precision, Some(0.8));
    assert_eq!(s.usage_recall, Some(0.5));
}

#[test]
fn summary_counts_macro_sites_separately_and_has_no_ratio_without_data() {
    let results = vec![SiteResult {
        site: site(true),
        def: None,
        usages: None,
        cortex: vec![],
        oracle: vec![],
        excluded: None,
    }];
    let s = summarize(&results);
    assert_eq!(s.excluded_macro, 1);
    assert_eq!(s.def_precision, None);
    assert_eq!(s.usage_recall, None);
}

#[test]
fn excluded_sites_are_counted_by_reason_and_never_scored() {
    let mut wrong = r(Some(DefOutcome::Wrong), None);
    wrong.excluded = Some(Exclusion::OracleBlind);
    let mut fp = r(
        None,
        Some(UsageCounts {
            tp: 0,
            fp: 9,
            fn_: 0,
        }),
    );
    fp.excluded = Some(Exclusion::Cfg);
    let s = summarize(&[r(Some(DefOutcome::Agree), None), wrong, fp]);
    assert_eq!(s.excluded_oracle_blind, 1);
    assert_eq!(s.excluded_cfg, 1);
    assert_eq!(s.def.wrong, 0);
    assert_eq!(s.def_precision, Some(1.0));
    assert_eq!(s.usage_precision, None);
}

#[test]
fn trait_impl_members_are_counted_but_not_scored() {
    let mut x = r(
        None,
        Some(UsageCounts {
            tp: 0,
            fp: 38,
            fn_: 0,
        }),
    );
    x.excluded = Some(Exclusion::TraitImplMember);
    let s = summarize(&[x]);
    assert_eq!(s.excluded_trait_impl, 1);
    assert_eq!(s.usage_precision, None);
}

#[test]
fn evidence_is_sorted_so_reports_are_byte_stable() {
    use cortex_bench::score::attach_evidence;
    // the oracle returns references in hash order, which varies run to run
    let mut x = r(Some(DefOutcome::Wrong), None);
    attach_evidence(
        &mut x,
        vec![p("b.rs", 2, 1), p("a.rs", 9, 1)],
        vec![p("z.rs", 1, 1), p("c.rs", 5, 3), p("c.rs", 5, 1)],
    );
    assert_eq!(x.cortex, vec![p("a.rs", 9, 1), p("b.rs", 2, 1)]);
    assert_eq!(
        x.oracle,
        vec![p("c.rs", 5, 1), p("c.rs", 5, 3), p("z.rs", 1, 1)]
    );
}

// rust-analyzer can drop references it knows: for axum's async trait-impl
// parameters it returns no references, yet goto-definition at the use in the
// body lands on the parameter. A cortex usage the oracle's own goto confirms
// counts as a true use.
#[test]
fn a_use_is_confirmed_when_the_oracles_goto_lands_on_the_declaration() {
    use cortex_bench::score::confirmed_by_goto;
    let decl = p("src/a.rs", 145, 52);
    // goto from the use lands on the declaration's line
    assert!(confirmed_by_goto(&decl, &[p("src/a.rs", 145, 52)]));
    // a different line, or nothing, does not confirm
    assert!(!confirmed_by_goto(&decl, &[p("src/a.rs", 90, 5)]));
    assert!(!confirmed_by_goto(&decl, &[]));
    // same line in another file does not confirm
    assert!(!confirmed_by_goto(&decl, &[p("src/b.rs", 145, 52)]));
}

// goto on `Self` answers the impl header (the oracle's line) and the self
// type's declaration by design, so that second line is not a wrong target
#[test]
fn a_pooled_self_keyword_answer_agrees() {
    use cortex_bench::score::for_site;
    assert_eq!(for_site("Self", DefOutcome::Pooled), DefOutcome::Agree);
    assert_eq!(for_site("Self", DefOutcome::Wrong), DefOutcome::Wrong);
    assert_eq!(for_site("call", DefOutcome::Pooled), DefOutcome::Pooled);
}
