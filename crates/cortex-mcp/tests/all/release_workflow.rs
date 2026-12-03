// the release workflow must be able to build assets for an existing tag by
// hand (a runner image can be retired after the tag is pushed), so nothing in
// it may read the ref it happens to run on.
use std::fs;
use std::path::Path;

fn workflow() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap()
}

#[test]
fn it_can_be_started_by_hand_for_a_tag() {
    let wf = workflow();
    assert!(wf.contains("workflow_dispatch:"), "no manual trigger");
    assert!(wf.contains("inputs.tag"), "the manual trigger takes no tag");
}

// a manual run happens on a branch, so github.ref_name would be "main"
#[test]
fn steps_use_the_resolved_tag_not_the_ref() {
    let wf = workflow();
    let uses_ref = wf
        .lines()
        .filter(|l| l.contains("GITHUB_REF_NAME") || l.contains("github.ref_name"))
        .filter(|l| !l.trim_start().starts_with("TAG:"))
        .count();
    assert_eq!(uses_ref, 0, "steps must read $TAG");
}

// both jobs build the tagged source, not the branch the run started on
#[test]
fn every_checkout_is_of_the_tag() {
    let wf = workflow();
    let checkouts = wf.matches("actions/checkout@").count();
    assert!(checkouts >= 2);
    assert_eq!(wf.matches("ref: ${{ env.TAG }}").count(), checkouts);
}
