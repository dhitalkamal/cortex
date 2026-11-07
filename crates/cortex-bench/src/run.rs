//! Drives one repo end to end: index with cortex, start the oracle, sample
//! sites, ask both, score only what the oracle can actually see.

use crate::lsp::LspClient;
use crate::model::{Exclusion, Pos, RawLoc, Role, Site, SiteResult};
use crate::regions::FileRegions;
use crate::report::{disagreements, Pool, RepoReport};
use crate::repos::Repo;
use crate::sample::{imports_name_at, pick, sites};
use crate::score::{
    attach_evidence, confirmed_by_goto, def_outcome_via_import, for_site, relativize, summarize,
    usage_counts,
};
use cortex_agent::{Agent, Location};
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Opts {
    /// reference sites scored with goto-definition
    pub defs: usize,
    /// declaration sites scored with find-usages (slower on the oracle side)
    pub usages: usize,
    pub seed: u64,
    pub oracle_timeout: Duration,
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name();
        if p.is_dir() {
            if name != ".git" && name != "target" {
                rs_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// rust-analyzer plus what it can see. A file is blind when a declaration in
/// it does not resolve to itself: any loaded file always does, so an empty
/// answer means the file is outside the oracle's workspace or cfg.
struct Oracle {
    ra: LspClient,
    root: PathBuf,
    /// one declaration per file to probe with, collected while sampling
    probes: HashMap<String, Pos>,
    blind: HashMap<String, bool>,
    regions: HashMap<String, FileRegions>,
    opened: HashSet<PathBuf>,
}

impl Oracle {
    fn open(&mut self, rel: &str) -> io::Result<PathBuf> {
        let abs = self.root.join(rel);
        if self.opened.insert(abs.clone()) {
            self.ra.open(&abs, &std::fs::read_to_string(&abs)?)?;
        }
        Ok(abs)
    }

    fn is_blind(&mut self, rel: &str) -> io::Result<bool> {
        if let Some(&b) = self.blind.get(rel) {
            return Ok(b);
        }
        // no declaration to probe with: nothing proves blindness, assume seen
        let b = match self.probes.get(rel).cloned() {
            Some(p) => {
                let abs = self.open(rel)?;
                let at = ((p.line - 1) as u32, (p.col - 1) as u32);
                self.ra.definition(&abs, at.0, at.1)?.is_empty()
            }
            None => false,
        };
        self.blind.insert(rel.to_string(), b);
        Ok(b)
    }

    fn region(&mut self, rel: &str) -> &FileRegions {
        let root = &self.root;
        self.regions.entry(rel.to_string()).or_insert_with(|| {
            let src = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
            FileRegions::of(&src)
        })
    }

    fn excluded_region(&mut self, p: &Pos) -> bool {
        self.region(&p.path).excluded(p.line, p.col)
    }

    fn trait_member(&mut self, p: &Pos) -> bool {
        self.region(&p.path).trait_impl_member(p.line, p.col)
    }

    /// drops answers from either tool that land where the oracle cannot judge
    fn visible(&mut self, ps: Vec<Pos>) -> io::Result<Vec<Pos>> {
        let mut out = Vec::with_capacity(ps.len());
        for p in ps {
            if !self.excluded_region(&p) && !self.is_blind(&p.path)? {
                out.push(p);
            }
        }
        Ok(out)
    }

    /// in-repo answers plus an "also went outside the repo" flag
    fn answer(&self, locs: Vec<RawLoc>) -> (Vec<Pos>, bool) {
        let mut inside = Vec::new();
        let mut external = false;
        for l in locs {
            match relativize(&self.root, &l.abs_path) {
                Some(path) => inside.push(Pos {
                    path,
                    line: l.line0 as usize + 1,
                    col: l.char0 as usize + 1,
                }),
                None => external = true,
            }
        }
        (inside, external)
    }
}

/// cortex answers as positions; "maybe" usages are cortex saying it is unsure,
/// so they are left out of the score
fn cortex_pos(root: &Path, locs: &[Location]) -> Vec<Pos> {
    locs.iter()
        .filter(|l| l.kind != Some("maybe"))
        .filter_map(|l| {
            Some(Pos {
                path: relativize(root, Path::new(&l.path))?,
                line: l.line,
                col: l.column,
            })
        })
        .collect()
}

fn score_site(agent: &Agent, or: &mut Oracle, site: Site) -> io::Result<SiteResult> {
    let mut r = SiteResult {
        site,
        def: None,
        usages: None,
        cortex: vec![],
        oracle: vec![],
        excluded: None,
    };
    if or.is_blind(&r.site.pos.path)? {
        r.excluded = Some(Exclusion::OracleBlind);
        return Ok(r);
    }
    let abs = or.open(&r.site.pos.path)?;
    let Some(file) = agent.id_of(&abs.to_string_lossy()) else {
        r.excluded = Some(Exclusion::OracleBlind);
        return Ok(r);
    };
    let at = ((r.site.pos.line - 1) as u32, (r.site.pos.col - 1) as u32);
    let (c, o) = match r.site.role {
        Role::Ref => {
            let locs = agent.goto_definition(file, r.site.byte);
            let all_imports = locs.iter().all(|l| {
                std::fs::read_to_string(&l.path)
                    .is_ok_and(|t| imports_name_at(&t, l.line, l.column, &r.site.name))
            });
            let c = cortex_pos(&or.root, &locs);
            let c = or.visible(c)?;
            let raw = or.ra.definition(&abs, at.0, at.1)?;
            let (o, ext) = or.answer(raw);
            let o = or.visible(o)?;
            let outcome = def_outcome_via_import(&c, &o, ext, all_imports);
            r.def = Some(for_site(&r.site.name, outcome));
            (c, o)
        }
        Role::Decl if or.trait_member(&r.site.pos) => {
            r.excluded = Some(Exclusion::TraitImplMember);
            return Ok(r);
        }
        Role::Decl => {
            let c = cortex_pos(&or.root, &agent.find_usages(file, r.site.byte));
            let c = or.visible(c)?;
            let raw = or.ra.references(&abs, at.0, at.1)?;
            let (o, _) = or.answer(raw);
            let mut o = or.visible(o)?;
            // a cortex usage the oracle's references leave out is still a true
            // use when the oracle's goto, asked at it, lands on the declaration
            let listed: HashSet<(String, usize)> =
                o.iter().map(|p| (p.path.clone(), p.line)).collect();
            for u in &c {
                if listed.contains(&(u.path.clone(), u.line)) {
                    continue;
                }
                let use_abs = or.open(&u.path)?;
                let raw = or
                    .ra
                    .definition(&use_abs, (u.line - 1) as u32, (u.col - 1) as u32)?;
                let (landed, _) = or.answer(raw);
                if confirmed_by_goto(&r.site.pos, &landed) {
                    o.push(u.clone());
                }
            }
            r.usages = Some(usage_counts(&c, &o));
            (c, o)
        }
    };
    attach_evidence(&mut r, c, o);
    Ok(r)
}

pub fn run_repo(repo: &Repo, checkout: &Path, o: &Opts) -> io::Result<RepoReport> {
    // rust-analyzer reports canonical paths (/private/var on macos), so the
    // root must be canonical too or every answer looks external
    let root = checkout.canonicalize()?;
    let mut files = Vec::new();
    rs_files(&root, &mut files);
    files.sort();

    eprintln!("[{}] indexing with cortex", repo.name);
    let mut agent = Agent::new();
    agent.load_project(&root.to_string_lossy());

    let mut pool = Pool {
        files: files.len(),
        ..Pool::default()
    };
    // syntax pass: candidate sites per file plus one declaration to probe with
    let mut per_file = Vec::new();
    let mut probes = HashMap::new();
    let mut regions = HashMap::new();
    for f in &files {
        if agent.id_of(&f.to_string_lossy()).is_none() {
            pool.files_not_indexed += 1;
            continue;
        }
        let Ok(src) = std::fs::read_to_string(f) else {
            continue;
        };
        let rel = relativize(&root, f).unwrap_or_default();
        let reg = FileRegions::of(&src);
        let mut keep = Vec::new();
        for s in sites(&rel, &src) {
            if s.in_macro {
                pool.macro_sites += 1;
            } else if reg.cfg_gated(s.pos.line, s.pos.col) {
                pool.cfg_sites += 1;
            } else {
                if s.role == Role::Decl {
                    probes.entry(rel.clone()).or_insert_with(|| s.pos.clone());
                }
                keep.push(s);
            }
        }
        regions.insert(rel.clone(), reg);
        per_file.push((rel, keep));
    }

    eprintln!(
        "[{}] starting rust-analyzer (build scripts and proc macros off)",
        repo.name
    );
    let mut or = Oracle {
        ra: LspClient::start_rust_analyzer(&root, o.oracle_timeout)?,
        root,
        probes,
        blind: HashMap::new(),
        regions,
        opened: HashSet::new(),
    };
    let (mut refs, mut decls) = (Vec::new(), Vec::new());
    for (rel, keep) in per_file {
        if or.is_blind(&rel)? {
            pool.oracle_blind_files += 1;
            continue;
        }
        for s in keep {
            if s.role == Role::Decl {
                decls.push(s);
            } else {
                refs.push(s);
            }
        }
    }
    pool.ref_sites = refs.len();
    pool.decl_sites = decls.len();
    let picked: Vec<Site> = pick(&refs, o.defs, o.seed)
        .into_iter()
        .chain(pick(&decls, o.usages, o.seed))
        .collect();
    let mut results = Vec::with_capacity(picked.len());
    for (i, site) in picked.into_iter().enumerate() {
        if i % 100 == 0 {
            eprintln!("[{}] site {i}", repo.name);
        }
        results.push(score_site(&agent, &mut or, site)?);
    }
    or.ra.shutdown()?;
    Ok(RepoReport {
        name: repo.name.clone(),
        sha: repo.sha.clone(),
        seed: o.seed,
        pool,
        summary: summarize(&results),
        results: disagreements(results),
    })
}
