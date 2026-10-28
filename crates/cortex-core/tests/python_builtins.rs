use cortex_core::Engine;

// open a python file and return every diagnostic message
fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("m.py", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn common_builtin_calls_resolve() {
    let src = "def run(x):\n    print(len(x))\n    return sorted(x), isinstance(x, list)\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn builtin_functions_a_to_h_resolve() {
    let src = "def run(x):\n    abs(x)\n    all(x)\n    any(x)\n    bin(x)\n    bool(x)\n    bytes(x)\n    callable(x)\n    chr(x)\n    dict(x)\n    dir(x)\n    divmod(x, 2)\n    enumerate(x)\n    filter(None, x)\n    float(x)\n    format(x)\n    frozenset(x)\n    getattr(x, 'a')\n    hasattr(x, 'a')\n    hash(x)\n    hex(x)\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn builtin_functions_i_to_z_resolve() {
    let src = "def run(x):\n    id(x)\n    input(x)\n    int(x)\n    issubclass(x, int)\n    iter(x)\n    list(x)\n    map(None, x)\n    max(x)\n    min(x)\n    next(x)\n    object()\n    oct(x)\n    open(x)\n    ord(x)\n    pow(x, 2)\n    range(x)\n    repr(x)\n    reversed(x)\n    round(x)\n    set(x)\n    setattr(x, 'a', 1)\n    slice(x)\n    str(x)\n    sum(x)\n    super()\n    tuple(x)\n    type(x)\n    vars(x)\n    zip(x, x)\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn builtin_exceptions_resolve_when_raised() {
    let src = "def a():\n    raise ValueError('x')\n\ndef b():\n    raise RuntimeError('x')\n\ndef c():\n    raise TypeError('x')\n\ndef d():\n    raise KeyError('x')\n\ndef e():\n    raise IndexError('x')\n\ndef f():\n    raise AttributeError('x')\n\ndef g():\n    raise NotImplementedError('x')\n\ndef h():\n    raise StopIteration('x')\n\ndef i():\n    raise OSError('x')\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn more_builtin_exceptions_resolve_when_called() {
    let src = "def run():\n    IOError('x')\n    ImportError('x')\n    AssertionError('x')\n    ZeroDivisionError('x')\n    FileNotFoundError('x')\n    PermissionError('x')\n    KeyboardInterrupt()\n    BaseException('x')\n    Exception('x')\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn except_clauses_resolve_builtin_exceptions() {
    let src = "def run(x):\n    try:\n        print(x)\n    except RuntimeError:\n        print(1)\n    except ValueError as err:\n        print(err)\n    except (KeyError, OSError):\n        print(2)\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn dunder_module_names_resolve() {
    let src = "if __name__ == \"__main__\":\n    __file__.upper()\n    __doc__.upper()\n    __package__.upper()\n    __spec__.upper()\n    __name__.upper()\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn builtin_constants_resolve() {
    let src = "def run(x):\n    NotImplemented.real\n    Ellipsis.real\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn misspelled_builtin_is_still_reported() {
    let msgs = messages("def run(x):\n    return lenn(x)\n");
    assert_eq!(msgs.len(), 1, "got {msgs:?}");
}
