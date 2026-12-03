// type-aware resolution for Go. unlike the class-nested languages, Go methods
// are receiver-bound (`func (c Config) level()`), so the receiver type is the
// method's container; construction is a composite literal (`Config{}`) and a
// method call is a selector inside a call. mirrors the cases in type_inference.rs.
use cortex_core::Engine;

#[test]
fn go_resolves_method_calls_by_receiver_type() {
    let src = "type Config struct{}\n\
func (c Config) level() int { return 0 }\n\
func f(c Config) int { return c.level() }\n";
    let mut engine = Engine::new();
    let file = engine.open("t.go", src);

    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "level");
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}

#[test]
fn go_infers_short_var_from_call_return() {
    let src = "type Config struct{}\n\
func (c Config) level() int { return 0 }\n\
func create() Config { return Config{} }\n\
func f() int {\n\
\tt := create()\n\
\treturn t.level()\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.go", src);
    let at = src.find("t.level()").unwrap();

    // t := create() -> t: Config (create's result type).
    assert_eq!(engine.type_of(file, "t", at).as_deref(), Some("Config"));
    let call = src.rfind("level").unwrap() + 1;
    assert_eq!(engine.resolve_method_call(file, call).len(), 1);
}

#[test]
fn go_infers_composite_literal_and_chains() {
    // Config.build() -> Widget; Widget.render() -> Frame; Frame.show() -> int.
    let src = "type Config struct{}\n\
type Widget struct{}\n\
type Frame struct{}\n\
func (c Config) build() Widget { return Widget{} }\n\
func (w Widget) render() Frame { return Frame{} }\n\
func (f Frame) show() int { return 0 }\n\
func run(c Config) int {\n\
\tw := c.build()\n\
\treturn w.render().show()\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.go", src);

    // w := c.build() -> w: Widget.
    let at = src.find("w.render()").unwrap();
    assert_eq!(engine.type_of(file, "w", at).as_deref(), Some("Widget"));

    // w.render().show() -> .show resolves on the chain's Frame return type.
    let show = src.find(".show()").unwrap() + 1;
    let s = engine.resolve_method_call(file, show);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].container.as_deref(), Some("Frame"));
}

#[test]
fn go_pointer_receiver_is_the_container() {
    // a pointer receiver `(c *Config)` still keys the method under `Config`.
    let src = "type Config struct{}\n\
func (c *Config) level() int { return 0 }\n\
func f(c Config) int { return c.level() }\n";
    let mut engine = Engine::new();
    let file = engine.open("t.go", src);

    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}
