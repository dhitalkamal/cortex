// python: `self.m()` in a subclass reaches the method a base class defines,
// certain rather than "maybe"; the nearest override wins; cycles end.
use cortex_agent::{Agent, Location};

const BASES: &str = "\
class BaseSender:
    def _send(self, msg):
        pass

    def helper(self):
        pass

class MidSender(BaseSender):
    pass

class EmailSender(MidSender):
    def deliver(self):
        self._send('x')
        self.helper()

class Loud(EmailSender):
    def _send(self, msg):
        pass

    def shout(self):
        self._send('y')

class Other:
    def run(self, thing):
        thing._send('z')
";

fn kinds(hits: &[Location]) -> Vec<(usize, Option<&'static str>)> {
    hits.iter().map(|h| (h.line, h.kind)).collect()
}

fn at(src: &str, needle: &str, skip: usize) -> usize {
    src.find(needle).unwrap() + skip
}

#[test]
fn inherited_self_call_is_a_certain_use_of_the_base_method() {
    let mut agent = Agent::new();
    let f = agent.open("m.py", BASES);
    let hits = agent.find_usages(f, at(BASES, "def _send", 4));
    let k = kinds(&hits);
    assert!(k.contains(&(13, None)), "{k:?}");
    assert!(k.contains(&(25, Some("maybe"))), "{k:?}");
    // line 21 binds to Loud's own override, not to the base method
    assert!(!k.iter().any(|(l, _)| *l == 21), "{k:?}");
}

#[test]
fn own_method_through_self_is_certain() {
    let src = "class A:\n    def go(self):\n        self.helper()\n\n    def helper(self):\n        pass\n\nclass B:\n    def helper(self):\n        pass\n";
    let mut agent = Agent::new();
    let f = agent.open("a.py", src);
    let hits = agent.find_usages(f, at(src, "def helper", 4));
    assert_eq!(kinds(&hits), vec![(3, None)], "{hits:?}");
}

#[test]
fn nearest_override_wins_for_goto() {
    let mut agent = Agent::new();
    let f = agent.open("m.py", BASES);
    let defs = agent.goto_definition(f, at(BASES, "self._send('y')", 5));
    assert_eq!(defs.len(), 1, "{defs:?}");
    assert_eq!(defs[0].line, 17, "{defs:?}");
}

#[test]
fn multi_level_goto_reaches_the_base() {
    let mut agent = Agent::new();
    let f = agent.open("m.py", BASES);
    let defs = agent.goto_definition(f, at(BASES, "self._send('x')", 5));
    assert_eq!(defs.len(), 1, "{defs:?}");
    assert_eq!(defs[0].line, 2, "{defs:?}");
}

#[test]
fn imported_base_across_files() {
    let mut agent = Agent::new();
    let base_src = "class BaseSender:\n    def _send(self, msg):\n        pass\n";
    let base = agent.open("base.py", base_src);
    agent.open(
        "email.py",
        "from base import BaseSender\n\nclass EmailSender(BaseSender):\n    def deliver(self):\n        self._send('x')\n",
    );
    let hits = agent.find_usages(base, at(base_src, "def _send", 4));
    let uses: Vec<_> = hits.iter().filter(|h| h.path == "email.py").collect();
    assert_eq!(uses.len(), 1, "{hits:?}");
    assert_eq!(uses[0].kind, None, "{hits:?}");
}

#[test]
fn callers_see_the_inherited_self_call() {
    let mut agent = Agent::new();
    let f = agent.open("m.py", BASES);
    let callers = agent.callers_at(f, "helper", None);
    assert!(callers.iter().any(|c| c.name == "deliver"), "{callers:?}");
}

#[test]
fn cyclic_bases_terminate() {
    let src = "class A(B):\n    def go(self):\n        self.nope()\n\nclass B(A):\n    pass\n";
    let mut agent = Agent::new();
    let f = agent.open("c.py", src);
    let defs = agent.goto_definition(f, at(src, "self.nope", 5));
    assert!(defs.is_empty(), "{defs:?}");
}

#[test]
fn unresolved_base_method_stays_maybe() {
    let src = "from lib import Thing\n\nclass Mine(Thing):\n    def go(self):\n        self.other()\n\nclass Unrelated:\n    def other(self):\n        pass\n";
    let mut agent = Agent::new();
    let f = agent.open("u.py", src);
    let hits = agent.find_usages(f, at(src, "def other", 4));
    assert_eq!(kinds(&hits), vec![(5, Some("maybe"))], "{hits:?}");
}
