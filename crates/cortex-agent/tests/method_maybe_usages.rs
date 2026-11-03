// a member use whose receiver type is unknown is listed by find_usages and
// counted by the outline, tagged "maybe"; rename leaves it alone.
use cortex_agent::Agent;

fn setup() -> (Agent, u32) {
    let mut agent = Agent::new();
    let store = agent.open(
        "store.py",
        "class Store:\n    def save(self):\n        return 1\n",
    );
    agent.open("app.py", "def run(thing):\n    thing.save()\n");
    (agent, store)
}

#[test]
fn find_usages_lists_possible_uses_tagged_maybe() {
    let (agent, store) = setup();
    let byte = agent.locate(store, "save").unwrap();
    let hits = agent.find_usages(store, byte);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(
        (hits[0].path.as_str(), hits[0].kind),
        ("app.py", Some("maybe"))
    );
    let json = serde_json::to_value(&hits).unwrap();
    assert_eq!(json[0]["kind"], "maybe");
}

#[test]
fn outline_counts_possible_uses() {
    let (agent, _) = setup();
    let save = agent
        .outline()
        .into_iter()
        .find(|d| d.name == "save")
        .unwrap();
    assert_eq!(save.usage_count, 1);
}

#[test]
fn rename_reports_no_change_in_possible_use_files() {
    let (mut agent, store) = setup();
    let byte = agent.locate(store, "save").unwrap();
    let report = agent.rename(store, byte, "persist");
    assert_eq!(report.changed_files, vec!["store.py".to_string()]);
    let app = agent.id_of("app.py").unwrap();
    assert!(agent.source(app).contains("thing.save()"));
}
