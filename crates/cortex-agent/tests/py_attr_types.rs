// python: a class-body annotation (`sender: EmailSender`, dataclass or
// pydantic style, or `self.x: T = ..` in __init__) types `self.sender`, so
// `self.sender.send()` reaches that class's method precisely.
use cortex_agent::Agent;

const SRC: &str = "\
from typing import Optional

class EmailSender:
    def send(self):
        pass

class SmsSender:
    def send(self):
        pass

class Notifier:
    sender: EmailSender
    backup: Optional[SmsSender] = None
    other: 'SmsSender | None'

    def run(self):
        self.sender.send()

    def fallback(self):
        self.backup.send()

class Late:
    def __init__(self):
        self.sender: EmailSender = EmailSender()

    def go(self):
        self.sender.send()

class Unknown:
    def __init__(self, s):
        self.sender = s

    def go(self):
        self.sender.send()

def free(thing):
    thing.send()
";

fn line_of(needle: &str) -> usize {
    SRC.lines().position(|l| l.contains(needle)).unwrap() + 1
}

type Uses = Vec<(usize, Option<&'static str>)>;

// find_usages of the `send` defined at 1-based `def_line`
fn usages_of(agent: &Agent, f: u32, def_line: usize) -> Uses {
    let off: usize = SRC.lines().take(def_line - 1).map(|l| l.len() + 1).sum();
    let at = off + SRC.lines().nth(def_line - 1).unwrap().find("send").unwrap();
    agent
        .find_usages(f, at)
        .iter()
        .map(|h| (h.line, h.kind))
        .collect()
}

const EMAIL_SEND: usize = 4;
const SMS_SEND: usize = 8;

#[test]
fn annotated_field_types_the_receiver() {
    let mut agent = Agent::new();
    let f = agent.open("n.py", SRC);
    let k = usages_of(&agent, f, EMAIL_SEND);
    assert!(k.contains(&(line_of("self.sender.send()"), None)), "{k:?}");
    // the `.backup.send()` is SmsSender, not a use of EmailSender.send
    assert!(
        !k.iter().any(|(l, _)| *l == line_of("self.backup.send()")),
        "{k:?}"
    );
}

#[test]
fn optional_unwraps_to_its_type() {
    let mut agent = Agent::new();
    let f = agent.open("n.py", SRC);
    let k = usages_of(&agent, f, SMS_SEND);
    assert!(k.contains(&(line_of("self.backup.send()"), None)), "{k:?}");
}

#[test]
fn init_annotation_types_the_attribute() {
    let mut agent = Agent::new();
    let f = agent.open("n.py", SRC);
    let k = usages_of(&agent, f, EMAIL_SEND);
    let late_go = line_of("class Late") + 5;
    assert!(k.contains(&(late_go, None)), "{k:?}");
}

#[test]
fn unannotated_attribute_and_free_receivers_stay_maybe() {
    let mut agent = Agent::new();
    let f = agent.open("n.py", SRC);
    let k = usages_of(&agent, f, EMAIL_SEND);
    assert!(
        k.contains(&(line_of("    thing.send()"), Some("maybe"))),
        "{k:?}"
    );
    let unknown = line_of("class Unknown") + 5;
    assert!(k.contains(&(unknown, Some("maybe"))), "{k:?}");
}

#[test]
fn typed_receiver_does_not_list_unrelated_classes_as_maybe() {
    let mut agent = Agent::new();
    let f = agent.open("n.py", SRC);
    // SmsSender has no subclass, so an EmailSender receiver is not a
    // possible use of SmsSender.send
    let k = usages_of(&agent, f, SMS_SEND);
    assert!(
        !k.iter().any(|(l, _)| *l == line_of("self.sender.send()")),
        "{k:?}"
    );
}

#[test]
fn goto_follows_the_annotated_attribute() {
    let mut agent = Agent::new();
    let f = agent.open("n.py", SRC);
    let at = SRC.find("self.sender.send()").unwrap() + "self.sender.".len();
    let defs = agent.goto_definition(f, at);
    assert_eq!(defs.len(), 1, "{defs:?}");
    assert_eq!(defs[0].line, EMAIL_SEND, "{defs:?}");
}
