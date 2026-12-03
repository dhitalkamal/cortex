//! Token scanner for tsconfig.json text. The engine has no json crate, so this
//! keeps only strings and structural punctuation, skipping comments, and pulls
//! out the two things alias resolution needs: a string value by key and the
//! `paths` entries.

#[derive(Debug, PartialEq)]
pub(crate) enum Tok {
    Str(String),
    Punct(char),
}

pub(crate) fn tokenize(text: &str) -> Vec<Tok> {
    let chars: Vec<char> = text.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    // keep the escaped char as-is; paths rarely need more
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                toks.push(Tok::Str(s));
            }
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 1;
            }
            c @ ('{' | '}' | '[' | ']' | ':' | ',') => toks.push(Tok::Punct(c)),
            _ => {}
        }
        i += 1;
    }
    toks
}

/// The string value of the first `"key": "value"` pair.
pub(crate) fn string_after_key(toks: &[Tok], key: &str) -> Option<String> {
    toks.windows(3).find_map(|w| match w {
        [Tok::Str(k), Tok::Punct(':'), Tok::Str(v)] if k == key => Some(v.clone()),
        _ => None,
    })
}

/// The `(pattern, targets)` pairs of the `"paths": { ... }` object.
pub(crate) fn paths_entries(toks: &[Tok]) -> Vec<(String, Vec<String>)> {
    let start = toks
        .windows(3)
        .position(|w| matches!(w, [Tok::Str(k), Tok::Punct(':'), Tok::Punct('{')] if k == "paths"));
    let Some(start) = start else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut i = start + 3;
    while i < toks.len() && toks[i] != Tok::Punct('}') {
        // expect: "pattern" : [ "target" , ... ]
        if let (Tok::Str(pattern), Some(Tok::Punct(':')), Some(Tok::Punct('['))) =
            (&toks[i], toks.get(i + 1), toks.get(i + 2))
        {
            let mut targets = Vec::new();
            i += 3;
            while i < toks.len() && toks[i] != Tok::Punct(']') {
                if let Tok::Str(t) = &toks[i] {
                    targets.push(t.clone());
                }
                i += 1;
            }
            out.push((pattern.clone(), targets));
        }
        i += 1;
    }
    out
}

/// What alias resolution needs from one config file: top-level structure only.
#[derive(Debug, PartialEq, Default, Clone)]
#[allow(dead_code)]
pub(crate) struct RawConfig {
    pub extends: Vec<String>,
    pub base_url: Option<String>,
    pub paths: Option<Vec<(String, Vec<String>)>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Ctx {
    Root,
    CompilerOptions,
    Other,
}

/// Reads `extends`, `baseUrl` and `paths` from one config's text. `baseUrl` and
/// `paths` count only as direct keys of the root's `compilerOptions`; the stack
/// tracks depth through both objects and arrays so deeper look-alikes are ignored.
// wired in a later task (alias resolution still goes through add_tsconfig)
#[allow(dead_code)]
pub(crate) fn scan_config(text: &str) -> RawConfig {
    let toks = tokenize(text);
    let mut out = RawConfig::default();
    let mut stack: Vec<Ctx> = Vec::new();
    for (i, tok) in toks.iter().enumerate() {
        match tok {
            Tok::Punct('{') => {
                let opens_options = i >= 2
                    && stack.last() == Some(&Ctx::Root)
                    && toks[i - 1] == Tok::Punct(':')
                    && toks[i - 2] == Tok::Str("compilerOptions".into());
                stack.push(if i == 0 {
                    Ctx::Root
                } else if opens_options {
                    Ctx::CompilerOptions
                } else {
                    Ctx::Other
                });
            }
            Tok::Punct('[') => stack.push(Ctx::Other),
            Tok::Punct('}' | ']') => {
                stack.pop();
            }
            Tok::Str(key) if toks.get(i + 1) == Some(&Tok::Punct(':')) => {
                let value = toks.get(i + 2);
                match (stack.last(), key.as_str(), value) {
                    (Some(Ctx::Root), "extends", Some(Tok::Str(v))) => out.extends.push(v.clone()),
                    (Some(Ctx::Root), "extends", Some(Tok::Punct('['))) => {
                        let items = toks[i + 3..].iter().take_while(|t| **t != Tok::Punct(']'));
                        out.extends.extend(items.filter_map(|t| match t {
                            Tok::Str(v) => Some(v.clone()),
                            _ => None,
                        }));
                    }
                    (Some(Ctx::CompilerOptions), "baseUrl", Some(Tok::Str(v))) => {
                        out.base_url.get_or_insert_with(|| v.clone());
                    }
                    (Some(Ctx::CompilerOptions), "paths", Some(Tok::Punct('{'))) => {
                        out.paths.get_or_insert_with(|| paths_entries(&toks[i..]));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> String {
        v.to_string()
    }

    #[test]
    fn extends_string_gives_one_entry() {
        let got = scan_config(r#"{ "extends": "./base.json" }"#);
        assert_eq!(
            got,
            RawConfig {
                extends: vec![s("./base.json")],
                base_url: None,
                paths: None
            }
        );
    }

    #[test]
    fn extends_array_keeps_entries_in_order() {
        let got = scan_config(r#"{ "extends": ["./a.json", "@x/tsconfig", "./c.json"] }"#);
        assert_eq!(
            got,
            RawConfig {
                extends: vec![s("./a.json"), s("@x/tsconfig"), s("./c.json")],
                base_url: None,
                paths: None
            }
        );
    }

    #[test]
    fn nested_keys_outside_compiler_options_are_ignored() {
        let text = r#"{
            "ts-node": { "paths": { "@n/*": ["n/*"] }, "baseUrl": "nope", "extends": "x" },
            "vueCompilerOptions": { "paths": { "@v/*": ["v/*"] } },
            "compilerOptions": {
                "baseUrl": "src",
                "plugins": [{ "paths": { "@p/*": ["p/*"] }, "baseUrl": "deep" }],
                "other": { "paths": { "@o/*": ["o/*"] } }
            }
        }"#;
        assert_eq!(
            scan_config(text),
            RawConfig {
                extends: vec![],
                base_url: Some(s("src")),
                paths: None
            }
        );
    }

    #[test]
    fn base_url_and_paths_read_from_compiler_options() {
        let text = r#"{ "compilerOptions": {
            "baseUrl": ".",
            "paths": { "@app/*": ["src/app/*", "lib/app/*"], "utils": ["src/utils.ts"] }
        } }"#;
        assert_eq!(
            scan_config(text),
            RawConfig {
                extends: vec![],
                base_url: Some(s(".")),
                paths: Some(vec![
                    (s("@app/*"), vec![s("src/app/*"), s("lib/app/*")]),
                    (s("utils"), vec![s("src/utils.ts")]),
                ]),
            }
        );
    }

    #[test]
    fn trailing_commas_and_comments_are_tolerated() {
        let text = r#"{
            // line comment
            "extends": "./base", /* block */
            "compilerOptions": {
                "baseUrl": "src", // why
                "paths": { "@a/*": ["a/*",], /* more */ },
            },
        }"#;
        assert_eq!(
            scan_config(text),
            RawConfig {
                extends: vec![s("./base")],
                base_url: Some(s("src")),
                paths: Some(vec![(s("@a/*"), vec![s("a/*")])]),
            }
        );
    }

    #[test]
    fn empty_paths_is_some_empty_and_absent_is_none() {
        let present = scan_config(r#"{ "compilerOptions": { "paths": {} } }"#);
        assert_eq!(
            present,
            RawConfig {
                extends: vec![],
                base_url: None,
                paths: Some(vec![])
            }
        );
        let absent = scan_config(r#"{ "compilerOptions": { "baseUrl": "." } }"#);
        assert_eq!(absent.paths, None);
    }

    #[test]
    fn garbage_text_gives_default_without_panic() {
        for text in [
            "{{{ not json",
            "",
            "]]]}}}",
            "\"unterminated",
            "{ \"compilerOptions\": [",
        ] {
            assert_eq!(scan_config(text), RawConfig::default(), "input: {text:?}");
        }
    }
}
