//! Read-only queries over data/laws.db. Everything here takes a fresh
//! connection owned by the caller; no connection is ever shared across tasks.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use similar::{ChangeTag, TextDiff};

use crate::models::{
    Act, ActsResponse, AmendmentsResponse, CrosswalkMapping, CrosswalkResponse, CrosswalkSource,
    DiffResponse, DiffSection, Revision, SearchHit, SearchResponse, Section, SectionHistoryEntry,
    SectionHistoryResponse, TocItem, WordChange,
};

const ACT_COLS: &str =
    "act_id,path,title,short_title,enacted,enforced,status,branch,latest_commit,gazette_ref,source_url,amending_act";
const REV_COLS: &str =
    "commit_sha,act_id,branch,enforced_date,amending_act,gazette_ref,bill_url,message,parent_sha,commit_date";

fn row_to_act(r: &Row<'_>) -> rusqlite::Result<Act> {
    Ok(Act {
        act_id: r.get("act_id")?,
        path: r.get("path")?,
        title: r.get("title")?,
        short_title: r.get("short_title")?,
        enacted: r.get("enacted")?,
        enforced: r.get("enforced")?,
        status: r.get("status")?,
        branch: r.get("branch")?,
        latest_commit: r.get("latest_commit")?,
        gazette_ref: r.get("gazette_ref")?,
        source_url: r.get("source_url")?,
        amending_act: r.get("amending_act")?,
        aliases: Vec::new(),
    })
}

fn row_to_revision(r: &Row<'_>) -> rusqlite::Result<Revision> {
    Ok(Revision {
        commit_sha: r.get("commit_sha")?,
        act_id: r.get("act_id")?,
        branch: r.get("branch")?,
        enforced_date: r.get("enforced_date")?,
        amending_act: r.get("amending_act")?,
        gazette_ref: r.get("gazette_ref")?,
        bill_url: r.get("bill_url")?,
        message: r.get("message")?,
        parent_sha: r.get("parent_sha")?,
        commit_date: r.get("commit_date")?,
    })
}

fn row_to_section(r: &Row<'_>) -> rusqlite::Result<Section> {
    Ok(Section {
        id: r.get("id")?,
        act_id: r.get("act_id")?,
        commit_sha: r.get("commit_sha")?,
        section_num: r.get("section_num")?,
        heading: r.get("heading")?,
        body_md: r.get("body_md")?,
        order_index: r.get("order_index")?,
    })
}

pub fn toc(sections: &[Section]) -> Vec<TocItem> {
    sections
        .iter()
        .map(|s| TocItem {
            id: s.id.clone(),
            section_num: s.section_num.clone(),
            heading: s.heading.clone(),
            order_index: s.order_index,
        })
        .collect()
}

pub fn resolve_alias(conn: &Connection, alias: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT act_id FROM aliases WHERE LOWER(alias)=LOWER(?) ORDER BY act_id LIMIT 1",
        [alias],
        |r| r.get::<_, String>(0),
    )
    .optional()
}

fn load_aliases(conn: &Connection, act_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT alias FROM aliases WHERE act_id=? ORDER BY alias")?;
    let rows = stmt.query_map([act_id], |r| r.get::<_, String>(0))?;
    rows.collect()
}

pub fn load_act(conn: &Connection, act_id: &str) -> rusqlite::Result<Option<Act>> {
    let mut stmt = conn.prepare(&format!("SELECT {ACT_COLS} FROM acts WHERE act_id=?"))?;
    let mut act = stmt.query_row([act_id], row_to_act).optional()?;
    if let Some(a) = act.as_mut() {
        a.aliases = load_aliases(conn, act_id)?;
    }
    Ok(act)
}

pub fn load_acts(
    conn: &Connection,
    status: Option<&str>,
    branch: Option<&str>,
    limit: i64,
    offset: i64,
) -> rusqlite::Result<ActsResponse> {
    let mut where_sql = String::from(" WHERE 1=1");
    let mut params: Vec<Value> = Vec::new();
    if let Some(s) = status {
        where_sql.push_str(" AND status=?");
        params.push(Value::Text(s.to_string()));
    }
    if let Some(b) = branch {
        where_sql.push_str(" AND branch=?");
        params.push(Value::Text(b.to_string()));
    }
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM acts{where_sql}"),
        params_from_iter(params.iter()),
        |r| r.get(0),
    )?;

    let sql = format!(
        "SELECT {ACT_COLS} FROM acts{where_sql} ORDER BY title, act_id LIMIT ? OFFSET ?"
    );
    params.push(Value::Integer(limit));
    params.push(Value::Integer(offset));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(params.iter()), row_to_act)?;
    let mut acts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    for act in &mut acts {
        act.aliases = load_aliases(conn, &act.act_id)?;
    }
    Ok(ActsResponse {
        acts,
        limit,
        offset,
        total,
    })
}

pub fn load_revisions(conn: &Connection, act_id: &str) -> rusqlite::Result<Vec<Revision>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {REV_COLS} FROM revisions WHERE act_id=? ORDER BY commit_date DESC, rowid DESC"
    ))?;
    let rows = stmt.query_map([act_id], row_to_revision)?;
    rows.collect()
}

pub fn load_revision(
    conn: &Connection,
    act_id: &str,
    sha: &str,
) -> rusqlite::Result<Option<Revision>> {
    conn.query_row(
        &format!("SELECT {REV_COLS} FROM revisions WHERE act_id=? AND commit_sha=?"),
        params![act_id, sha],
        row_to_revision,
    )
    .optional()
}

/// Current text = latest revision, preferring `main` over `upcoming`.
pub fn latest_commit_sha(conn: &Connection, act_id: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT commit_sha FROM revisions WHERE act_id=? \
         ORDER BY (branch='main') DESC, commit_date DESC, rowid DESC LIMIT 1",
        [act_id],
        |r| r.get(0),
    )
    .optional()
}

pub fn load_sections(
    conn: &Connection,
    act_id: &str,
    sha: &str,
) -> rusqlite::Result<Vec<Section>> {
    let mut stmt = conn.prepare(
        "SELECT id,act_id,commit_sha,section_num,heading,body_md,order_index \
         FROM sections WHERE act_id=? AND commit_sha=? ORDER BY order_index, id",
    )?;
    let rows = stmt.query_map(params![act_id, sha], row_to_section)?;
    rows.collect()
}

/// Commits that actually touched one section, newest first. Backed by
/// `section_revisions`, so a commit editing Article 19 never appears in
/// Article 21's history.
pub fn section_history(
    conn: &Connection,
    act_id: &str,
    section_num: &str,
) -> rusqlite::Result<SectionHistoryResponse> {
    let mut stmt = conn.prepare(
        "SELECT sr.commit_sha, sr.prev_commit_sha, sr.change_type, sr.content_hash, \
                COALESCE(r.enforced_date, ''), COALESCE(r.amending_act, ''), \
                COALESCE(r.gazette_ref, ''), COALESCE(r.message, ''), \
                COALESCE(r.commit_date, '') \
         FROM section_revisions sr \
         LEFT JOIN revisions r ON r.commit_sha = sr.commit_sha \
         WHERE sr.act_id=? AND sr.section_num=? \
         ORDER BY COALESCE(r.commit_date, '') DESC, sr.rowid DESC",
    )?;
    let rows = stmt.query_map(params![act_id, section_num], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, String>(7)?,
            r.get::<_, String>(8)?,
        ))
    })?;

    let mut revisions = Vec::new();
    for row in rows {
        let (sha, prev_sha, change_type, hash, enforced, amending, gazette, message, date) = row?;
        let current = section_text(conn, act_id, section_num, &sha)?;
        let previous = section_text(conn, act_id, section_num, &prev_sha)?;
        let (heading, to_body) = current.unwrap_or_else(|| (String::new(), String::new()));
        let from_body = previous.map(|(_, body)| body).unwrap_or_default();
        revisions.push(SectionHistoryEntry {
            commit_sha: sha,
            prev_commit_sha: prev_sha,
            change_type,
            content_hash: hash,
            enforced_date: enforced,
            amending_act: amending,
            gazette_ref: gazette,
            message,
            commit_date: date,
            heading,
            from_body: from_body.clone(),
            to_body: to_body.clone(),
            words: word_diff(&from_body, &to_body),
        });
    }
    Ok(SectionHistoryResponse {
        act_id: act_id.to_string(),
        section_num: section_num.to_string(),
        revisions,
    })
}

fn section_text(
    conn: &Connection,
    act_id: &str,
    section_num: &str,
    sha: &str,
) -> rusqlite::Result<Option<(String, String)>> {
    if sha.is_empty() {
        return Ok(None);
    }
    conn.query_row(
        "SELECT heading, body_md FROM sections \
         WHERE act_id=? AND section_num=? AND commit_sha=? LIMIT 1",
        params![act_id, section_num, sha],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn load_amendments(
    conn: &Connection,
    branch: &str,
    limit: i64,
    offset: i64,
) -> rusqlite::Result<AmendmentsResponse> {
    let total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM revisions WHERE branch=?",
        [branch],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {REV_COLS} FROM revisions WHERE branch=? \
         ORDER BY commit_date DESC, rowid DESC LIMIT ? OFFSET ?"
    ))?;
    let rows = stmt.query_map(params![branch, limit, offset], row_to_revision)?;
    Ok(AmendmentsResponse {
        branch: branch.to_string(),
        amendments: rows.collect::<rusqlite::Result<Vec<_>>>()?,
        limit,
        offset,
        total,
    })
}

// ---------------------------------------------------------------------------
// Crosswalks

fn normalize_section_num(value: &str) -> String {
    let mut value = value.trim();
    if value.len() >= 8 && value[..8].eq_ignore_ascii_case("section ") {
        value = &value[8..];
    }
    value.trim().trim_end_matches('.').trim().to_string()
}

fn source_label(act_id: &str) -> &'static str {
    if act_id.starts_with("ind-") {
        "parquet"
    } else {
        "seed"
    }
}

fn crosswalk_act_id(conn: &Connection, code: &str, title_part: &str) -> rusqlite::Result<String> {
    // Prefer an exact alias, then a canonical act id, then the best title match.
    if let Ok(Some(id)) = conn.query_row(
        "SELECT act_id FROM aliases WHERE UPPER(alias)=UPPER(?) ORDER BY act_id LIMIT 1",
        [code],
        |r| r.get::<_, String>(0),
    ).optional() {
        return Ok(id);
    }
    if let Ok(Some(id)) = conn.query_row(
        "SELECT act_id FROM acts WHERE LOWER(act_id)=LOWER(?) LIMIT 1",
        [code],
        |r| r.get::<_, String>(0),
    ).optional() {
        return Ok(id);
    }
    let title_pat = format!("%{title_part}%");
    conn.query_row(
        "SELECT a.act_id FROM acts a LEFT JOIN sections s ON s.act_id=a.act_id \
         WHERE a.title LIKE ? GROUP BY a.act_id ORDER BY COUNT(s.id) DESC, a.act_id LIMIT 1",
        [title_pat],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map(|v| v.unwrap_or_default())
}

fn crosswalk_text(conn: &Connection, act_id: &str, section_num: &str) -> rusqlite::Result<String> {
    if act_id.is_empty() {
        return Ok(String::new());
    }
    let wanted = normalize_section_num(section_num);
    let mut stmt = conn.prepare("SELECT section_num, body_md FROM sections WHERE act_id=?")?;
    let rows = stmt.query_map([act_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows.flatten() {
        if normalize_section_num(&row.0) == wanted {
            return Ok(row.1);
        }
    }
    Ok(String::new())
}

/// Hydrate the ID/notes-only crosswalk JSON with section bodies from laws.db.
pub fn load_crosswalk(
    conn: &Connection,
    source: &[CrosswalkSource],
) -> rusqlite::Result<CrosswalkResponse> {
    let ipc_act_id = crosswalk_act_id(conn, "IPC", "Indian Penal Code")?;
    let bns_act_id = crosswalk_act_id(conn, "BNS", "Bharatiya Nyaya Sanhita")?;
    let mappings = source
        .iter()
        .map(|m| {
            Ok(CrosswalkMapping {
                ipc_section: m.ipc_section.clone(),
                bns_section: m.bns_section.clone(),
                topic: m.topic.clone(),
                notes: m.notes.clone(),
                ipc_text: crosswalk_text(conn, &ipc_act_id, &m.ipc_section)?,
                bns_text: crosswalk_text(conn, &bns_act_id, &m.bns_section)?,
                ipc_act_id: ipc_act_id.clone(),
                bns_act_id: bns_act_id.clone(),
                ipc_source: source_label(&ipc_act_id).to_string(),
                bns_source: source_label(&bns_act_id).to_string(),
            })
        })
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(CrosswalkResponse {
        total: mappings.len(),
        mappings,
    })
}

// ---------------------------------------------------------------------------
// Search

fn like_pattern(q: &str) -> String {
    let mut out = String::from("%");
    for c in q.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '%' => out.push_str("\\%"),
            '_' => out.push_str("\\_"),
            _ => out.push(c),
        }
    }
    out.push('%');
    out
}

fn act_number_path(q: &str) -> Option<String> {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let q = q.trim();
    let parsed = if let Some((num, year)) = q.split_once(" of ") {
        Some((num.trim(), year.trim()))
    } else {
        q.split_once('/').map(|(year, num)| (num.trim(), year.trim()))
    };
    parsed.and_then(|(num, year)| {
        if digits(num) && year.len() == 4 && digits(year) {
            Some(format!("%/{year}/{num}.md%"))
        } else {
            None
        }
    })
}

/// Quote every whitespace-separated token, strip user-supplied double quotes,
/// and join with AND so the FTS expression cannot be forged into other syntax.
fn fts_query(q: &str) -> String {
    q.split_whitespace()
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn snippet(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = flat.chars();
    match (chars.next(), chars.nth(279)) {
        (None, _) => String::new(),
        (Some(_), None) => flat,
        (Some(_), Some(_)) => {
            let mut s: String = flat.chars().take(279).collect();
            s.push('…');
            s
        }
    }
}

fn add_hit(hits: &mut Vec<SearchHit>, seen: &mut HashSet<String>, hit: SearchHit) {
    let key = format!("{}|{}|{}", hit.act_id, hit.match_type, hit.section_num);
    if seen.insert(key) {
        hits.push(hit);
    }
}

fn map_basic_hit(r: &Row<'_>, match_type: &str) -> rusqlite::Result<SearchHit> {
    Ok(SearchHit {
        act_id: r.get(0)?,
        path: r.get(1)?,
        title: r.get(2)?,
        short_title: r.get(3)?,
        status: r.get(4)?,
        branch: r.get(5)?,
        section_num: String::new(),
        heading: String::new(),
        snippet: String::new(),
        match_type: match_type.to_string(),
    })
}

fn map_number_hit(r: &Row<'_>) -> rusqlite::Result<SearchHit> {
    map_basic_hit(r, "number")
}

fn priority(match_type: &str) -> u8 {
    match match_type {
        "title" => 0,
        "alias" => 1,
        "number" => 2,
        _ => 3,
    }
}

pub fn search(
    conn: &Connection,
    query: &str,
    branch: Option<&str>,
) -> rusqlite::Result<SearchResponse> {
    let q = query.trim();
    let mut hits: Vec<SearchHit> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if q.is_empty() {
        return Ok(SearchResponse {
            query: query.to_string(),
            branch: branch.unwrap_or("").to_string(),
            results: hits,
        });
    }

    let pat = like_pattern(q);
    let esc = " ESCAPE '\\'";

    // Instant: title / short_title.
    {
        let mut sql = format!(
            "SELECT a.act_id,a.path,a.title,a.short_title,a.status,a.branch \
             FROM acts a WHERE (a.title LIKE ?{esc} OR a.short_title LIKE ?{esc})"
        );
        let mut params: Vec<String> = vec![pat.clone(), pat.clone()];
        if let Some(b) = branch {
            sql.push_str(" AND branch=?");
            params.push(b.to_string());
        }
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(params.iter()), |r| map_basic_hit(r, "title"))?;
        for h in rows {
            add_hit(&mut hits, &mut seen, h?);
        }
    }

    // Instant: alias.
    {
        let mut sql = format!(
            "SELECT a.act_id,a.path,a.title,a.short_title,a.status,a.branch \
             FROM acts a JOIN aliases al ON al.act_id=a.act_id WHERE al.alias LIKE ?{esc}"
        );
        let mut params: Vec<String> = vec![pat.clone()];
        if let Some(b) = branch {
            sql.push_str(" AND a.branch=?");
            params.push(b.to_string());
        }
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(params.iter()), |r| map_basic_hit(r, "alias"))?;
        for h in rows {
            add_hit(&mut hits, &mut seen, h?);
        }
    }

    // Instant: act id / section number.
    {
        let mut sql = format!(
            "SELECT DISTINCT a.act_id,a.path,a.title,a.short_title,a.status,a.branch \
             FROM acts a LEFT JOIN sections s ON s.act_id=a.act_id \
             WHERE (a.act_id LIKE ?{esc} OR s.section_num LIKE ?{esc})"
        );
        let mut params: Vec<String> = vec![pat.clone(), pat.clone()];
        if let Some(b) = branch {
            sql.push_str(" AND a.branch=?");
            params.push(b.to_string());
        }
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(params.iter()), |r| map_basic_hit(r, "number"))?;
        for h in rows {
            add_hit(&mut hits, &mut seen, h?);
        }
    }

    // "45 of 2023" / "2023/45" -> the canonical path laws/central/2023/45.md
    if let Some(path_pat) = act_number_path(q) {
        let mut sql = format!(
            "SELECT a.act_id,a.path,a.title,a.short_title,a.status,a.branch \
             FROM acts a WHERE a.path LIKE ?{esc}"
        );
        let mut params: Vec<String> = vec![path_pat];
        if let Some(b) = branch {
            sql.push_str(" AND a.branch=?");
            params.push(b.to_string());
        }
        if let Ok(mut stmt) = conn.prepare(&sql) {
            let mapped = if params.len() == 1 {
                stmt.query_map(params![params[0]], map_number_hit)
            } else {
                stmt.query_map(params![params[0], params[1]], map_number_hit)
            };
            if let Ok(rows) = mapped {
                for h in rows.flatten() {
                    add_hit(&mut hits, &mut seen, h);
                }
            }
        }
    }

    // Fulltext via FTS5. A malformed FTS expression must not fail the whole search.
    let fts = fts_query(q);
    if !fts.is_empty() {
        let mut sql = String::from(
            "SELECT sections_fts.title,sections_fts.aliases,sections_fts.section_num,\
             sections_fts.heading,sections_fts.body_md,\
             a.act_id,a.path,a.short_title,a.status,a.branch \
             FROM sections_fts JOIN acts a ON a.title=sections_fts.title \
             WHERE sections_fts MATCH ?",
        );
        let mut params: Vec<String> = vec![fts];
        if let Some(b) = branch {
            sql.push_str(" AND a.branch=?");
            params.push(b.to_string());
        }
        sql.push_str(" LIMIT 200");
        if let Ok(mut stmt) = conn.prepare(&sql) {
            let mapped = if params.len() == 1 {
                stmt.query_map(params![params[0]], map_fulltext_hit)
            } else {
                stmt.query_map(params![params[0], params[1]], map_fulltext_hit)
            };
            if let Ok(rows) = mapped {
                for h in rows.flatten() {
                    add_hit(&mut hits, &mut seen, h);
                }
            }
        }
    }

    hits.sort_by_key(|h| priority(&h.match_type));
    Ok(SearchResponse {
        query: query.to_string(),
        branch: branch.unwrap_or("").to_string(),
        results: hits,
    })
}

fn map_fulltext_hit(r: &Row<'_>) -> rusqlite::Result<SearchHit> {
    let body: String = r.get(4)?;
    Ok(SearchHit {
        title: r.get(0)?,
        section_num: r.get(2)?,
        heading: r.get(3)?,
        snippet: snippet(&body),
        act_id: r.get(5)?,
        path: r.get(6)?,
        short_title: r.get(7)?,
        status: r.get(8)?,
        branch: r.get(9)?,
        match_type: "fulltext".to_string(),
    })
}

// ---------------------------------------------------------------------------
// Diff

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ac = a.chars().peekable();
    let mut bc = b.chars().peekable();
    loop {
        match (ac.peek(), bc.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(&ca), Some(&cb)) => {
                if ca.is_ascii_digit() && cb.is_ascii_digit() {
                    let mut an = String::new();
                    let mut bn = String::new();
                    while let Some(&d) = ac.peek() {
                        if d.is_ascii_digit() {
                            an.push(d);
                            ac.next();
                        } else {
                            break;
                        }
                    }
                    while let Some(&d) = bc.peek() {
                        if d.is_ascii_digit() {
                            bn.push(d);
                            bc.next();
                        } else {
                            break;
                        }
                    }
                    let av: u128 = an.parse().unwrap_or(u128::MAX);
                    let bv: u128 = bn.parse().unwrap_or(u128::MAX);
                    match av.cmp(&bv) {
                        Ordering::Equal => {}
                        o => return o,
                    }
                } else {
                    match ca.cmp(&cb) {
                        Ordering::Equal => {
                            ac.next();
                            bc.next();
                        }
                        o => return o,
                    }
                }
            }
        }
    }
}

fn word_diff(from: &str, to: &str) -> Vec<WordChange> {
    TextDiff::from_words(from, to)
        .iter_all_changes()
        .map(|c| {
            let op = match c.tag() {
                ChangeTag::Equal => "equal",
                ChangeTag::Delete => "delete",
                ChangeTag::Insert => "insert",
            };
            WordChange {
                op: op.to_string(),
                value: c.value().to_string(),
            }
        })
        .collect()
}

pub fn diff_act(
    conn: &Connection,
    act_id: &str,
    from_sha: &str,
    to_sha: &str,
) -> rusqlite::Result<DiffResponse> {
    let from_rev = load_revision(conn, act_id, from_sha)?;
    let to_rev = load_revision(conn, act_id, to_sha)?;

    let from_map: HashMap<String, (String, String)> = load_sections(conn, act_id, from_sha)?
        .into_iter()
        .map(|s| (s.section_num, (s.heading, s.body_md)))
        .collect();
    let to_map: HashMap<String, (String, String)> = load_sections(conn, act_id, to_sha)?
        .into_iter()
        .map(|s| (s.section_num, (s.heading, s.body_md)))
        .collect();

    let mut numbers: Vec<String> = from_map.keys().chain(to_map.keys()).cloned().collect();
    numbers.sort_by(|a, b| natural_cmp(a, b));
    numbers.dedup();

    let sections = numbers
        .into_iter()
        .map(|num| {
            let (status, from_body, to_body, heading, words) = match (
                from_map.get(&num),
                to_map.get(&num),
            ) {
                (Some(f), Some(t)) => {
                    let status = if f.1 == t.1 { "same" } else { "changed" };
                    let words = if status == "changed" {
                        word_diff(&f.1, &t.1)
                    } else {
                        Vec::new()
                    };
                    (status, f.1.clone(), t.1.clone(), t.0.clone(), words)
                }
                (None, Some(t)) => ("added", String::new(), t.1.clone(), t.0.clone(), Vec::new()),
                (Some(f), None) => ("removed", f.1.clone(), String::new(), f.0.clone(), Vec::new()),
                (None, None) => unreachable!(),
            };
            DiffSection {
                section_num: num,
                heading,
                status: status.to_string(),
                from_body,
                to_body,
                words,
            }
        })
        .collect();

    Ok(DiffResponse {
        act_id: act_id.to_string(),
        from: from_rev,
        to: to_rev,
        sections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_query_quotes_and_joins_tokens() {
        assert_eq!(fts_query("  right \"freedom\"  speech "), "\"right\" AND \"freedom\" AND \"speech\"");
        assert_eq!(fts_query("  \"\"   "), "");
    }

    #[test]
    fn section_numbers_sort_naturally() {
        let mut nums = vec!["19A".to_string(), "2".to_string(), "10".to_string()];
        nums.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(nums, vec!["2", "10", "19A"]);
    }

    #[test]
    fn snippet_is_bounded_and_collapses_whitespace() {
        let s = snippet(&format!("{} word", "x".repeat(300)));
        assert!(s.chars().count() <= 280, "snippet length {}", s.chars().count());
        assert!(s.ends_with('…'));
        assert_eq!(snippet("a\n\tb"), "a b");
    }

    #[test]
    fn word_diff_emits_change_triples() {
        let words = word_diff("right to speech", "right of speech");
        assert!(words.iter().any(|w| w.op == "delete" && w.value == "to"));
        assert!(words.iter().any(|w| w.op == "insert" && w.value == "of"));
        assert!(words.iter().any(|w| w.op == "equal"));
    }

    fn query_fixture() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE acts (act_id TEXT PRIMARY KEY, path TEXT NOT NULL DEFAULT '', \
             title TEXT NOT NULL DEFAULT '', short_title TEXT NOT NULL DEFAULT '', \
             enacted TEXT NOT NULL DEFAULT '', enforced TEXT NOT NULL DEFAULT '', \
             status TEXT NOT NULL DEFAULT '', branch TEXT NOT NULL DEFAULT '', \
             latest_commit TEXT NOT NULL DEFAULT '', gazette_ref TEXT NOT NULL DEFAULT '', \
             source_url TEXT NOT NULL DEFAULT '', amending_act TEXT NOT NULL DEFAULT ''); \
             CREATE TABLE aliases (alias TEXT NOT NULL, act_id TEXT NOT NULL); \
             CREATE TABLE revisions (commit_sha TEXT PRIMARY KEY, act_id TEXT NOT NULL, \
             branch TEXT NOT NULL, enforced_date TEXT NOT NULL DEFAULT '', \
             amending_act TEXT NOT NULL DEFAULT '', gazette_ref TEXT NOT NULL DEFAULT '', \
             bill_url TEXT NOT NULL DEFAULT '', message TEXT NOT NULL DEFAULT '', \
             parent_sha TEXT NOT NULL DEFAULT '', commit_date TEXT NOT NULL DEFAULT ''); \
             CREATE TABLE sections (id TEXT NOT NULL, act_id TEXT NOT NULL, \
             commit_sha TEXT NOT NULL, section_num TEXT NOT NULL, heading TEXT NOT NULL, \
             body_md TEXT NOT NULL, order_index INTEGER NOT NULL);",
        )
        .unwrap();
        for (id, title, short, status) in [
            ("ipc", "Indian Penal Code", "IPC", "in_force"),
            ("bns", "Bharatiya Nyaya Sanhita", "BNS", "in_force"),
            ("other", "Other Act", "Other", "in_force"),
            ("old", "Old Act", "Old", "repealed"),
        ] {
            conn.execute(
                "INSERT INTO acts (act_id,path,title,short_title,status,branch,latest_commit) \
                 VALUES (?1,?2,?3,?4,?5,'main','sha')",
                params![id, format!("laws/{id}.md"), title, short, status],
            )
            .unwrap();
        }
        conn.execute("INSERT INTO aliases VALUES ('IPC','ipc')", [])
            .unwrap();
        for (sha, date) in [("s1", "1950-01-26"), ("s2", "1951-06-18"), ("s3", "1960-01-01")] {
            conn.execute(
                "INSERT INTO revisions (commit_sha,act_id,branch,commit_date) VALUES (?1,'ipc','main',?2)",
                params![sha, date],
            )
            .unwrap();
        }
        for (id, act, num, body) in [
            ("s-302", "ipc", "302", "IPC body for murder"),
            ("s-103", "bns", "103", "BNS body for murder"),
        ] {
            conn.execute(
                "INSERT INTO sections VALUES (?1,?2,'sha',?3,'Murder',?4,0)",
                params![id, act, num, body],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn acts_pagination_reports_total_and_applied_window() {
        let conn = query_fixture();
        let first = load_acts(&conn, Some("in_force"), Some("main"), 2, 0).unwrap();
        assert_eq!(first.total, 3);
        assert_eq!((first.limit, first.offset), (2, 0));
        assert_eq!(first.acts.len(), 2);
        let second = load_acts(&conn, Some("in_force"), Some("main"), 2, 2).unwrap();
        assert_eq!(second.total, 3);
        assert_eq!((second.limit, second.offset), (2, 2));
        assert_eq!(second.acts.len(), 1);
        assert_ne!(first.acts[0].act_id, second.acts[0].act_id);
    }

    #[test]
    fn amendments_pagination_reports_total_and_applied_window() {
        let conn = query_fixture();
        let page = load_amendments(&conn, "main", 1, 1).unwrap();
        assert_eq!(page.total, 3);
        assert_eq!((page.limit, page.offset), (1, 1));
        assert_eq!(page.amendments.len(), 1);
        assert_eq!(page.amendments[0].commit_sha, "s2");
    }

    #[test]
    fn crosswalk_hydrates_text_and_act_ids() {
        let conn = query_fixture();
        let source: Vec<CrosswalkSource> = serde_json::from_str(
            r#"[{"ipc_section":"302","bns_section":"103","topic":"Murder","notes":"n"},
                {"ipc_section":"999","bns_section":"999","topic":"Missing","notes":"n"}]"#,
        )
        .unwrap();
        let response = load_crosswalk(&conn, &source).unwrap();
        assert_eq!(response.total, 2);
        assert_eq!(response.mappings.len(), 2);
        assert_eq!(response.mappings[0].ipc_act_id, "ipc");
        assert_eq!(response.mappings[0].bns_act_id, "bns");
        assert_eq!(response.mappings[0].ipc_text, "IPC body for murder");
        assert_eq!(response.mappings[0].bns_text, "BNS body for murder");
        assert_eq!(response.mappings[0].topic, "Murder");
        assert_eq!(response.mappings[1].ipc_text, "");
        assert_eq!(response.mappings[1].bns_text, "");
    }
}
