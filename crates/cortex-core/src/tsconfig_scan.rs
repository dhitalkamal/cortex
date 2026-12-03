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
