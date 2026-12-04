// callees lists what a function calls: functions and methods it invokes,
// including through `self.x()`. It used to resolve every reference in the
// body, so enum variants, modules, parameters and locals showed up as calls,
// while method calls (stored as member uses) were missed (warden cortex
// tour, App::handle).
use cortex_core::Engine;

fn callees(engine: &Engine, file: u32, name: &str) -> Vec<String> {
    let mut out: Vec<String> = engine
        .callees(file, name)
        .into_iter()
        .map(|s| s.name)
        .collect();
    out.sort();
    out
}

const APP: &str = "\
mod scan;
pub enum Action { Open, Quit }
pub struct App { n: u8 }
impl App {
    pub fn handle(&mut self, action: Action) -> u8 {
        let local = 1;
        match action {
            Action::Open => {
                self.enter_dir();
                scan::scan_dir() + local
            }
            Action::Quit => helper(self.n),
        }
    }
    fn enter_dir(&mut self) {}
}
fn helper(x: u8) -> u8 { x }
";

#[test]
fn only_calls_count_including_self_method_calls() {
    let mut engine = Engine::new();
    let f = engine.open("src/lib.rs", APP);
    engine.open("src/scan.rs", "pub fn scan_dir() -> u8 { 0 }\n");
    assert_eq!(
        callees(&engine, f, "handle"),
        vec!["enter_dir", "helper", "scan_dir"]
    );
}

#[test]
fn a_python_method_calling_another_through_self() {
    let src = "class C:\n    def a(self, n):\n        k = n\n        self.b()\n        return helper(k)\n\n    def b(self):\n        pass\n\ndef helper(x):\n    return x\n";
    let mut engine = Engine::new();
    let f = engine.open("m.py", src);
    assert_eq!(callees(&engine, f, "a"), vec!["b", "helper"]);
}
