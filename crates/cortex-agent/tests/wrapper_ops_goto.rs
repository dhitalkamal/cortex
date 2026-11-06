// a project type behind std wrappers keeps its type through the unwrapping
// operations (`?`, unwrap, expect, lock().unwrap(), borrow, as_ref), but a
// wrapper never answers for itself: `Option<T>.build()` is not `T::build`
// and not a free fn named `build`.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "\
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

pub struct Builder;
impl Builder {
    pub fn build(&self) -> u8 { 0 }
}
pub struct State;
impl State {
    pub fn is_closed(&self) -> bool { false }
}
pub struct App;
impl App {
    pub fn new() -> Result<App, String> { todo!() }
    pub fn config(&self) -> u8 { 0 }
}
pub struct Mock {
    state: Arc<Mutex<State>>,
    cell: Rc<RefCell<State>>,
    opt: Option<State>,
}
pub fn build() -> u8 { 0 }
pub fn is_closed() -> u8 { 0 }
fn make() -> Result<Builder, String> { todo!() }
fn find() -> Option<Builder> { todo!() }
fn try_it() -> Result<u8, String> {
    let b = make()?;
    b.build();
    let app = App::new()?;
    app.config();
    Ok(0)
}
fn unwrapped() -> u8 { make().unwrap().build() }
fn expected() -> u8 { make().expect(\"x\").build() }
fn from_param(o: Option<Builder>) -> u8 { o.unwrap().build() }
fn mapped() -> u8 { make().map_err(drop).unwrap().build() }
impl Mock {
    fn locked(&self) -> bool { self.state.lock().unwrap().is_closed() }
    fn borrowed(&self) -> bool { self.cell.borrow().is_closed() }
    fn borrowed_mut(&self) -> bool { self.cell.borrow_mut().is_closed() }
    fn as_ref_unwrap(&self) -> bool { self.opt.as_ref().unwrap().is_closed() }
    fn derefd(&self) -> bool { (*self.cell.borrow()).is_closed() }
}
fn bare_option(o: Option<Builder>) -> u8 { o.build() }
fn bare_result() -> u8 { make().build() }
fn bare_let() -> u8 { let o = find(); o.build() }
fn bare_mutex(m: &Mutex<State>) -> bool { m.is_closed() }
";

fn lines(at: &str) -> Vec<usize> {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", LIB),
    ]);
    p.goto("src/lib.rs", at)
        .into_iter()
        .map(|(_, l)| l)
        .collect()
}

fn line_of(needle: &str) -> usize {
    LIB.lines().position(|l| l.contains(needle)).unwrap() + 1
}

#[test]
fn question_mark_unwraps_result() {
    let want = vec![line_of("pub fn build(&self)")];
    assert_eq!(lines("    b.|build();"), want);
    assert_eq!(lines("    app.|config();"), vec![line_of("pub fn config")]);
}

#[test]
fn unwrap_and_expect() {
    let want = vec![line_of("pub fn build(&self)")];
    assert_eq!(lines("make().unwrap().|build() }"), want);
    assert_eq!(lines("make().expect(\"x\").|build() }"), want);
    assert_eq!(lines("o.unwrap().|build() }"), want);
    assert_eq!(lines("map_err(drop).unwrap().|build()"), want);
}

#[test]
fn mutex_and_refcell_guards() {
    let want = vec![line_of("pub fn is_closed(&self)")];
    assert_eq!(lines("lock().unwrap().|is_closed()"), want);
    assert_eq!(lines("cell.borrow().|is_closed() }"), want);
    assert_eq!(lines("borrow_mut().|is_closed()"), want);
    assert_eq!(lines("as_ref().unwrap().|is_closed()"), want);
    assert_eq!(lines("(*self.cell.borrow()).|is_closed()"), want);
}

#[test]
fn wrapper_never_answers_for_itself() {
    assert!(lines("bare_option(o: Option<Builder>) -> u8 { o.|build() }").is_empty());
    assert!(lines("make().|build() }").is_empty());
    assert!(lines("let o = find(); o.|build()").is_empty());
    assert!(lines("m.|is_closed() }").is_empty());
}

const BLANKET: &str = "\
pub trait Sink { fn finish(&mut self) -> u8; }
pub struct Real;
impl Sink for Real { fn finish(&mut self) -> u8 { 0 } }
impl<'a, S: Sink> Sink for &'a mut S {
    fn finish(&mut self) -> u8 { (**self).finish() }
}
";

#[test]
fn double_deref_is_not_the_impl_type() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", BLANKET),
    ]);
    assert!(p.goto("src/lib.rs", "(**self).|finish() }").is_empty());
}
