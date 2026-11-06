//! Rust type-inference queries: local bindings (`@name` -> `@type`) and
//! function return types (`@fname` -> `@ret`). Generic heads (`Wrapper<'a, T>`)
//! count as their head type, except std containers and wrappers: `Option<T>`
//! is not a project type, and typing it would let `opt.open()` borrow the
//! return type of an unrelated free fn named `open`. Those wrappers are
//! captured whole by separate patterns and carried with their layers.

macro_rules! std_heads {
    () => {
        "\"Option\" \"Result\" \"Vec\" \"VecDeque\" \"Box\" \"Rc\" \"Arc\" \"Cell\" \
         \"RefCell\" \"Mutex\" \"RwLock\" \"HashMap\" \"HashSet\" \"BTreeMap\" \
         \"BTreeSet\" \"Cow\" \"Pin\" \"PhantomData\" \"Poll\" \"Weak\" \"Range\""
    };
}

/// Wrappers that carry a project type through: captured whole (`@type` spans
/// `Arc<Mutex<State>>`) and parsed by `canon_type`.
macro_rules! wrap_heads {
    () => {
        "\"Option\" \"Result\" \"Vec\" \"Mutex\" \"RwLock\" \"RefCell\" \"Box\" \"Rc\" \"Arc\" \
         \"HashMap\" \"BTreeMap\" \"HashSet\" \"BTreeSet\" \"VecDeque\""
    };
}

/// A bare or `&`-referenced head type in a binding position, plus struct literals.
pub(crate) const BINDINGS: &str = concat!(
    "(parameter pattern: (identifier) @name type: (type_identifier) @type)\n\
     (parameter pattern: (identifier) @name \
        type: (reference_type type: (type_identifier) @type))\n\
     (let_declaration pattern: (identifier) @name type: (type_identifier) @type)\n\
     (let_declaration pattern: (identifier) @name \
        type: (reference_type type: (type_identifier) @type))\n\
     (let_declaration pattern: (identifier) @name \
        value: (struct_expression name: (type_identifier) @type))\n\
     (parameter pattern: (identifier) @name \
        type: (generic_type type: (type_identifier) @type) (#not-any-of? @type ",
    std_heads!(),
    "))\n\
     (parameter pattern: (identifier) @name type: (reference_type \
        type: (generic_type type: (type_identifier) @type)) (#not-any-of? @type ",
    std_heads!(),
    "))\n\
     (let_declaration pattern: (identifier) @name \
        type: (generic_type type: (type_identifier) @type) (#not-any-of? @type ",
    std_heads!(),
    "))\n\
     (let_declaration pattern: (identifier) @name type: (reference_type \
        type: (generic_type type: (type_identifier) @type)) (#not-any-of? @type ",
    std_heads!(),
    "))\n\
     (parameter pattern: (identifier) @name \
        type: (generic_type type: (type_identifier) @h) @type (#any-of? @h ",
    wrap_heads!(),
    "))\n\
     (parameter pattern: (identifier) @name type: (reference_type \
        type: (generic_type type: (type_identifier) @h) @type) (#any-of? @h ",
    wrap_heads!(),
    "))\n\
     (let_declaration pattern: (identifier) @name \
        type: (generic_type type: (type_identifier) @h) @type (#any-of? @h ",
    wrap_heads!(),
    "))\n\
     (let_declaration pattern: (identifier) @name type: (reference_type \
        type: (generic_type type: (type_identifier) @h) @type) (#any-of? @h ",
    wrap_heads!(),
    "))"
);

/// `-> T`, `-> &T`, `-> &mut T`, `-> G<..>` and `-> &G<..>`.
pub(crate) const RETURNS: &str = concat!(
    "(function_item name: (identifier) @fname return_type: (type_identifier) @ret)\n\
     (function_item name: (identifier) @fname \
        return_type: (reference_type type: (type_identifier) @ret))\n\
     (function_item name: (identifier) @fname \
        return_type: (generic_type type: (type_identifier) @ret) (#not-any-of? @ret ",
    std_heads!(),
    "))\n\
     (function_item name: (identifier) @fname return_type: (reference_type \
        type: (generic_type type: (type_identifier) @ret)) (#not-any-of? @ret ",
    std_heads!(),
    "))\n\
     (function_item name: (identifier) @fname \
        return_type: (generic_type type: (type_identifier) @h) @ret (#any-of? @h ",
    wrap_heads!(),
    "))\n\
     (function_item name: (identifier) @fname return_type: (reference_type \
        type: (generic_type type: (type_identifier) @h) @ret) (#any-of? @h ",
    wrap_heads!(),
    "))\n\
     (function_item name: (identifier) @fname return_type: (tuple_type) @ret)"
);
