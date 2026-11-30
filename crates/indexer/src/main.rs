//! Builds data/laws.db from the deterministic git history in data/laws-repo.

mod parse;

use anyhow::{Context, Result};
use git2::{Commit, Delta, ObjectType, Repository, Sort, Tree};
use parse::{parse_markdown, parse_message, Section};
use rusqlite::{params, Connection, OpenFlags};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

const USAGE: &str = "Usage: indexer [--repo <path>] [--db <path>]\n  --repo  git repository to index (default: data/laws-repo)\n  --db    SQLite output database (default: data/laws.db)";

/// Fixed probe set so the reported FTS timing is comparable across builds.
const FTS_QUERIES: [&str; 20] = [
    "contract",
    "murder",
    "public order",
    "section 66",
    "theft",
    "assault",
    "fundamental rights",
    "article 19",
    "constitution",
    "fraud",
    "breach of contract",
    "negligence",
    "bail",
    "appeal",
    "evidence",
    "jurisdiction",
    "limitation",
    "marriage",
    "property",
    "amendment",
];

const SCHEMA: &str = "
CREATE TABLE acts (
  act_id TEXT PRIMARY KEY, path TEXT NOT NULL, title TEXT NOT NULL,
  short_title TEXT NOT NULL, enacted TEXT NOT NULL, enforced TEXT NOT NULL,
  status TEXT NOT NULL, branch TEXT NOT NULL, latest_commit TEXT NOT NULL,
  gazette_ref TEXT NOT NULL DEFAULT '', source_url TEXT NOT NULL DEFAULT '',
  amending_act TEXT NOT NULL DEFAULT '', title_hi TEXT, short_title_hi TEXT, hi_source TEXT
);
CREATE TABLE aliases (alias TEXT NOT NULL, act_id TEXT NOT NULL, PRIMARY KEY (alias, act_id));
CREATE TABLE revisions (
  commit_sha TEXT PRIMARY KEY, act_id TEXT NOT NULL, branch TEXT NOT NULL,
  enforced_date TEXT NOT NULL DEFAULT '', amending_act TEXT NOT NULL DEFAULT '',
  gazette_ref TEXT NOT NULL DEFAULT '', bill_url TEXT NOT NULL DEFAULT '',
  message TEXT NOT NULL, parent_sha TEXT NOT NULL DEFAULT '',
  commit_date TEXT NOT NULL DEFAULT '', amending_act_hi TEXT, summary_hi TEXT
);
CREATE TABLE sections (
  id TEXT NOT NULL, act_id TEXT NOT NULL, commit_sha TEXT NOT NULL,
  section_num TEXT NOT NULL, heading TEXT NOT NULL, body_md TEXT NOT NULL,
  order_index INTEGER NOT NULL, heading_hi TEXT, body_md_hi TEXT, PRIMARY KEY (commit_sha, id)
);
CREATE VIRTUAL TABLE sections_fts USING fts5(
  title, aliases, section_num, heading, body_md, title_hi, heading_hi, body_md_hi,
  tokenize='porter unicode61'
);
CREATE TABLE section_revisions (
  act_id TEXT NOT NULL, section_num TEXT NOT NULL, commit_sha TEXT NOT NULL,
  prev_commit_sha TEXT NOT NULL DEFAULT '', change_type TEXT NOT NULL,
  content_hash TEXT NOT NULL
);
CREATE INDEX idx_section_revisions_lookup ON section_revisions(act_id, section_num);
-- A commit reachable from both branches is one historical change, not two.
CREATE UNIQUE INDEX idx_section_revisions_once ON section_revisions(act_id, section_num, commit_sha);
CREATE INDEX idx_revisions_act ON revisions(act_id, commit_date);
CREATE INDEX idx_sections_act_commit ON sections(act_id, commit_sha, order_index);
CREATE INDEX idx_aliases_alias ON aliases(alias);
";

#[derive(Default)]
struct Summary {
    acts: usize,
    revisions: usize,
    sections: usize,
    section_revisions: usize,
    fts: usize,
}

#[derive(Clone, Default)]
struct ActState {
    path: String,
    title: String,
    short_title: String,
    enacted: String,
    enforced: String,
    status: String,
    amending_act: String,
    gazette_ref: String,
    source_url: String,
    aliases: Vec<String>,
    latest_commit: String,
    sections: Vec<Section>,
    title_hi: String,
    short_title_hi: String,
    hi_source: String,
}

fn parse_args() -> Result<(PathBuf, PathBuf)> {
    let mut repo = PathBuf::from("data/laws-repo");
    let mut db = PathBuf::from("data/laws.db");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--repo" | "--db" => {
                i += 1;
                let value = args.get(i).context(format!("{arg} needs a path"))?;
                if arg == "--repo" {
                    repo = value.into();
                } else {
                    db = value.into();
                }
            }
            _ => {
                if let Some(value) = arg.strip_prefix("--repo=") {
                    repo = value.into();
                } else if let Some(value) = arg.strip_prefix("--db=") {
                    db = value.into();
                } else {
                    anyhow::bail!("unknown argument: {arg}\n{USAGE}");
                }
            }
        }
        i += 1;
    }
    Ok((repo, db))
}

fn recreate_db(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(format!("{}-wal", path.display()));
    let _ = fs::remove_file(format!("{}-shm", path.display()));
    Ok(())
}

/// Commits reachable from a branch, oldest first (topological, then time).
fn branch_commits(repo: &Repository, refname: &str) -> Result<Vec<git2::Oid>> {
    let Ok(reference) = repo.find_reference(refname) else {
        eprintln!("warning: {refname} is missing, skipping it");
        return Ok(Vec::new());
    };
    let Ok(tip) = reference.peel_to_commit() else {
        eprintln!("warning: {refname} does not point to a commit, skipping it");
        return Ok(Vec::new());
    };
    let mut walk = repo.revwalk()?;
    walk.push(tip.id())?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    let mut commits = Vec::new();
    for oid in walk {
        if let Ok(oid) = oid {
            commits.push(oid);
        }
    }
    commits.reverse();
    Ok(commits)
}

fn blob_text(repo: &Repository, tree: &Tree, path: &Path) -> Option<String> {
    let entry = tree.get_path(path).ok()?;
    if entry.kind() != Some(ObjectType::Blob) {
        return None;
    }
    let blob = repo.find_blob(entry.id()).ok()?;
    Some(String::from_utf8_lossy(blob.content()).into_owned())
}

fn commit_date(commit: &Commit) -> String {
    chrono::DateTime::from_timestamp(commit.time().seconds(), 0)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn pick(new: &str, old: &str) -> String {
    if new.is_empty() {
        old.to_string()
    } else {
        new.to_string()
    }
}

/// Stable hash of a section's normalized heading + body. Only real text changes
/// produce a new section revision; frontmatter-only commits do not.
fn section_hash(heading: &str, body_md: &str) -> String {
    let normalized = format!("{}\n{}", heading.trim(), body_md.trim());
    format!("{:x}", Sha256::digest(normalized.as_bytes()))
}

/// Hindi overlays are read from the same committed directory the builder uses.
fn load_hi_translations(dir: &Path) -> Result<HashMap<String, serde_json::Value>> {
    let mut out = HashMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().and_then(|v| v.to_str()) != Some("json") {
            continue;
        }
        let act_id = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_string();
        let value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path)?).context("parsing Hindi overlay")?;
        out.insert(act_id, value);
    }
    Ok(out)
}

fn index(repo: &Repository, db_path: &Path) -> Result<Summary> {
    let mut conn = Connection::open(db_path)?;
    // WAL + synchronous OFF make the single bulk transaction cheap; restore below.
    conn.execute_batch("PRAGMA synchronous = OFF; PRAGMA journal_mode = WAL;")?;
    conn.execute_batch(SCHEMA)?;
    let tx = conn.transaction()?;
    let mut ins_act = tx.prepare(
        "INSERT INTO acts (act_id, path, title, short_title, enacted, enforced, status, \
         branch, latest_commit, gazette_ref, source_url, amending_act, title_hi, short_title_hi, hi_source) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
    )?;
    let mut ins_alias =
        tx.prepare("INSERT OR IGNORE INTO aliases (alias, act_id) VALUES (?1, ?2)")?;
    let mut ins_rev = tx.prepare(
        "INSERT OR IGNORE INTO revisions (commit_sha, act_id, branch, enforced_date, \
         amending_act, gazette_ref, bill_url, message, parent_sha, commit_date, amending_act_hi, summary_hi) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )?;
    let mut ins_sec = tx.prepare(
        "INSERT OR REPLACE INTO sections (id, act_id, commit_sha, section_num, heading, \
         body_md, order_index, heading_hi, body_md_hi) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;
    let mut ins_section_rev = tx.prepare(
        "INSERT OR IGNORE INTO section_revisions (act_id, section_num, commit_sha, \
         prev_commit_sha, change_type, content_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    let mut ins_fts = tx.prepare(
        "INSERT INTO sections_fts (title, aliases, section_num, heading, body_md, title_hi, heading_hi, body_md_hi) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;

    let hi_translations = load_hi_translations(Path::new("data/translations/hi"))?;
    let main_commits = branch_commits(repo, "refs/heads/main")?;
    let upcoming_commits = branch_commits(repo, "refs/heads/upcoming")?;
    let main_set: HashSet<_> = main_commits.iter().copied().collect();
    let upcoming_set: HashSet<_> = upcoming_commits.iter().copied().collect();

    // One global oldest-first order; a shared commit is stored once in `revisions`
    // but contributes to the current state of both branches that contain it.
    let mut walk = repo.revwalk()?;
    let mut pushed = HashSet::new();
    for oid in main_commits.iter().chain(upcoming_commits.iter()) {
        if pushed.insert(*oid) {
            walk.push(*oid)?;
        }
    }
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    let mut order: Vec<_> = walk.filter_map(|oid| oid.ok()).collect();
    order.reverse();

    let empty_tree = repo.find_tree(repo.treebuilder(None)?.write()?)?;
    let mut states: BTreeMap<(String, String), ActState> = BTreeMap::new();
    // (act, branch) -> (section number -> (hash, commit that last changed it))
    let mut section_history: BTreeMap<(String, String), BTreeMap<String, (String, String)>> =
        BTreeMap::new();
    let mut aliases: BTreeSet<(String, String)> = BTreeSet::new();
    let mut summary = Summary::default();

    for oid in &order {
        let Ok(commit) = repo.find_commit(*oid) else {
            continue;
        };
        let mut branches = Vec::new();
        if main_set.contains(oid) {
            branches.push("main");
        }
        if upcoming_set.contains(oid) {
            branches.push("upcoming");
        }
        if branches.is_empty() {
            continue;
        }

        let sha = commit.id().to_string();
        let parent_sha = commit
            .parent_id(0)
            .map(|id| id.to_string())
            .unwrap_or_default();
        let (message, trailers) = parse_message(commit.message().unwrap_or(""));
        let tree = match commit.tree() {
            Ok(tree) => tree,
            Err(_) => continue,
        };
        let parent_tree = commit.parent(0).ok().and_then(|p| p.tree().ok());
        let base = parent_tree.as_ref().unwrap_or(&empty_tree);
        let diff = match repo.diff_tree_to_tree(Some(base), Some(&tree), None) {
            Ok(diff) => diff,
            Err(e) => {
                eprintln!("warning: cannot diff {sha}: {e}");
                continue;
            }
        };

        let mut revision_written = false;
        for delta in diff.deltas() {
            let deleted = delta.status() == Delta::Deleted;
            let path = if deleted {
                delta.old_file().path()
            } else {
                delta.new_file().path().or_else(|| delta.old_file().path())
            };
            let Some(path) = path else { continue };
            let path_str = path.to_string_lossy().replace('\\', "/");
            if !path_str.starts_with("laws/")
                || !(path_str.ends_with(".md") || path_str.ends_with(".markdown"))
            {
                continue;
            }
            let text = match blob_text(repo, if deleted { base } else { &tree }, path) {
                Some(text) => text,
                None => continue,
            };
            let (fm, mut sections) = parse_markdown(&text);
            let act_id = if fm.act_id.is_empty() {
                Path::new(&path_str)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string()
            } else {
                fm.act_id.clone()
            };
            if act_id.is_empty() {
                continue;
            }

            for alias in &fm.aliases {
                if !alias.is_empty() {
                    aliases.insert((alias.clone(), act_id.clone()));
                }
            }

            if !revision_written {
                let date = if !trailers.date.is_empty() {
                    trailers.date.clone()
                } else if !fm.date.is_empty() {
                    fm.date.clone()
                } else {
                    commit_date(&commit)
                };
                ins_rev.execute(params![
                    sha,
                    act_id,
                    branches[0],
                    trailers.enforced,
                    trailers.amending_act,
                    trailers.gazette_ref,
                    trailers.bill_url,
                    message,
                    parent_sha,
                    date,
                    if fm.amending_act_hi.is_empty() {
                        trailers.amending_act.clone()
                    } else {
                        fm.amending_act_hi.clone()
                    },
                    fm.summary_hi.clone(),
                ])?;
                summary.revisions += 1;
                revision_written = true;
            }

            if !deleted {
                for section in &mut sections {
                    let hi_section = hi_translations
                        .get(&act_id)
                        .and_then(|doc| {
                            doc.get("revisions")
                                .and_then(|r| r.get(&fm.revision_id))
                                .and_then(|r| r.get("sections"))
                                .and_then(|s| s.get(&section.section_num))
                        })
                        .or_else(|| {
                            hi_translations
                                .get(&act_id)
                                .and_then(|doc| doc.get("sections"))
                                .and_then(|s| s.get(&section.section_num))
                        });
                    let heading_hi = hi_section
                        .and_then(|s| s.get("heading_hi"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let body_md_hi = hi_section
                        .and_then(|s| s.get("body_md_hi"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    section.heading_hi = heading_hi.to_string();
                    section.body_md_hi = body_md_hi.to_string();
                    ins_sec.execute(params![
                        section.id,
                        act_id,
                        sha,
                        section.section_num,
                        section.heading,
                        section.body_md,
                        section.order_index,
                        heading_hi,
                        body_md_hi,
                    ])?;
                    summary.sections += 1;
                }
            }

            for branch in &branches {
                let key = (act_id.clone(), (*branch).to_string());
                let old = states.get(&key).cloned().unwrap_or_default();
                let mut enforced = pick(&fm.enforced, &old.enforced);
                if enforced.is_empty() {
                    enforced = trailers.enforced.clone();
                }
                let mut amending_act = pick(&fm.amending_act, &old.amending_act);
                if amending_act.is_empty() {
                    amending_act = trailers.amending_act.clone();
                }
                let mut gazette_ref = pick(&fm.gazette_ref, &old.gazette_ref);
                if gazette_ref.is_empty() {
                    gazette_ref = trailers.gazette_ref.clone();
                }
                let status = if !trailers.status.is_empty() {
                    trailers.status.clone()
                } else {
                    fm.status.clone()
                };
                let status = if deleted || status.eq_ignore_ascii_case("repealed") {
                    "repealed".to_string()
                } else if status.is_empty() {
                    "in_force".to_string()
                } else {
                    status
                };
                let tracked = section_history.entry(key.clone()).or_default();
                let mut present: BTreeSet<String> = BTreeSet::new();
                if !deleted {
                    for section in &sections {
                        present.insert(section.section_num.clone());
                        let hash = section_hash(&section.heading, &section.body_md);
                        match tracked.get(&section.section_num) {
                            None => {
                                summary.section_revisions += ins_section_rev.execute(params![
                                    act_id,
                                    section.section_num,
                                    sha,
                                    "",
                                    "added",
                                    hash,
                                ])?;
                                tracked.insert(section.section_num.clone(), (hash, sha.clone()));
                            }
                            Some((old_hash, prev_sha)) if old_hash != &hash => {
                                summary.section_revisions += ins_section_rev.execute(params![
                                    act_id,
                                    section.section_num,
                                    sha,
                                    prev_sha,
                                    "modified",
                                    hash,
                                ])?;
                                tracked.insert(section.section_num.clone(), (hash, sha.clone()));
                            }
                            Some(_) => {}
                        }
                    }
                }
                let removed: Vec<String> = tracked
                    .keys()
                    .filter(|num| !present.contains(*num))
                    .cloned()
                    .collect();
                for num in removed {
                    if let Some((_, prev_sha)) = tracked.remove(&num) {
                        summary.section_revisions += ins_section_rev.execute(params![
                            act_id,
                            num,
                            sha,
                            prev_sha,
                            "deleted",
                            section_hash("", ""),
                        ])?;
                    }
                }

                states.insert(
                    key,
                    ActState {
                        path: path_str.clone(),
                        title: pick(&fm.title, &old.title),
                        short_title: pick(&fm.short_title, &old.short_title),
                        enacted: pick(&fm.enacted, &old.enacted),
                        enforced,
                        status,
                        amending_act,
                        gazette_ref,
                        source_url: pick(&fm.source_url, &old.source_url),
                        aliases: if fm.aliases.is_empty() {
                            old.aliases.clone()
                        } else {
                            fm.aliases.clone()
                        },
                        latest_commit: sha.clone(),
                        sections: if deleted {
                            Vec::new()
                        } else {
                            sections.clone()
                        },
                        title_hi: if fm.title_hi.is_empty() {
                            old.title_hi.clone()
                        } else {
                            fm.title_hi.clone()
                        },
                        short_title_hi: if fm.short_title_hi.is_empty() {
                            old.short_title_hi.clone()
                        } else {
                            fm.short_title_hi.clone()
                        },
                        hi_source: if fm.hi_source.is_empty() {
                            old.hi_source.clone()
                        } else {
                            fm.hi_source.clone()
                        },
                    },
                );
            }
        }
    }

    for ((act_id, branch), state) in &states {
        // `acts` has one row per act: prefer main over upcoming.
        if branch == "main" || !states.contains_key(&(act_id.clone(), "main".to_string())) {
            ins_act.execute(params![
                act_id,
                state.path,
                state.title,
                state.short_title,
                state.enacted,
                state.enforced,
                state.status,
                branch,
                state.latest_commit,
                state.gazette_ref,
                state.source_url,
                state.amending_act,
                if state.title_hi.is_empty() {
                    None
                } else {
                    Some(state.title_hi.clone())
                },
                if state.short_title_hi.is_empty() {
                    None
                } else {
                    Some(state.short_title_hi.clone())
                },
                if state.hi_source.is_empty() {
                    None
                } else {
                    Some(state.hi_source.clone())
                },
            ])?;
            summary.acts += 1;
        }
        if state.status != "repealed" {
            for section in &state.sections {
                ins_fts.execute(params![
                    state.title,
                    state.aliases.join(" "),
                    section.section_num,
                    section.heading,
                    section.body_md,
                    &state.title_hi,
                    &section.heading_hi,
                    &section.body_md_hi,
                ])?;
                summary.fts += 1;
            }
        }
    }
    for (alias, act_id) in &aliases {
        ins_alias.execute(params![alias, act_id])?;
    }

    drop(ins_act);
    drop(ins_alias);
    drop(ins_rev);
    drop(ins_sec);
    drop(ins_section_rev);
    drop(ins_fts);
    tx.commit()?;
    conn.execute_batch(
        "PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;",
    )?;
    Ok(summary)
}

/// Mean wall-clock milliseconds over the probe set. A query that fails is skipped.
fn average_fts_query_ms(db_path: &Path) -> f64 {
    let Ok(conn) = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return 0.0;
    };
    let Ok(mut stmt) =
        conn.prepare("SELECT rowid FROM sections_fts WHERE sections_fts MATCH ? LIMIT 10")
    else {
        return 0.0;
    };
    let mut total_ms = 0.0;
    let mut measured = 0;
    for query in FTS_QUERIES {
        let start = Instant::now();
        if let Ok(mut rows) = stmt.query_map(params![query], |row| row.get::<_, i64>(0)) {
            while let Some(Ok(_)) = rows.next() {}
            total_ms += start.elapsed().as_secs_f64() * 1000.0;
            measured += 1;
        }
    }
    if measured == 0 {
        0.0
    } else {
        total_ms / measured as f64
    }
}

fn main() -> Result<()> {
    let (repo_path, db_path) = parse_args()?;
    recreate_db(&db_path)?;
    let repo = Repository::open(&repo_path)
        .with_context(|| format!("opening git repo {}", repo_path.display()))?;
    let summary = index(&repo, &db_path)?;
    println!(
        "Indexed {} acts, {} revisions, {} sections, {} section revisions, {} FTS rows -> {}",
        summary.acts,
        summary.revisions,
        summary.sections,
        summary.section_revisions,
        summary.fts,
        db_path.display()
    );

    let db_size_bytes = fs::metadata(&db_path)?.len();
    let fts_ms = average_fts_query_ms(&db_path);
    // Default --db data/laws.db -> data/ingestion-report.json.
    let report_path = db_path.with_file_name("ingestion-report.json");
    let mut report: Map<String, Value> = match fs::read_to_string(&report_path) {
        Ok(text) => serde_json::from_str(&text)
            .with_context(|| format!("parsing {}", report_path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", report_path.display())),
    };
    report.insert("db_size_bytes".into(), json!(db_size_bytes));
    report.insert("average_fts_query_ms".into(), json!(fts_ms));
    report.insert(
        "total_section_revisions".into(),
        json!(summary.section_revisions),
    );
    let report_json = serde_json::to_string_pretty(&Value::Object(report))?;
    fs::write(&report_path, format!("{report_json}\n"))?;
    println!(
        "Ingestion report {} -> db_size_bytes={}, average_fts_query_ms={:.3}, total_section_revisions={}",
        report_path.display(),
        db_size_bytes,
        fts_ms,
        summary.section_revisions
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_probe_tolerates_missing_database() {
        let missing = std::env::temp_dir().join("bharatlaw-indexer-no-such-db.db");
        let _ = fs::remove_file(&missing);
        assert_eq!(average_fts_query_ms(&missing), 0.0);
    }
}
