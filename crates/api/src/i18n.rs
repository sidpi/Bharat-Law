//! Hindi localization helpers. Every helper falls back to English when a
//! translation is absent, so no response field is ever left blank.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use similar::{ChangeTag, TextDiff};

use crate::models::{
    Act, DiffResponse, Revision, SearchResponse, Section, WordChange,
};

pub fn is_hi(lang: &str) -> bool {
    lang.eq_ignore_ascii_case("hi")
}

fn text(conn: &Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> Result<Option<String>> {
    Ok(conn
        .query_row(sql, params, |row| row.get::<_, Option<String>>(0))
        .optional()?
        .flatten()
        .filter(|value| !value.is_empty()))
}

/// Returns false when at least one Act lacked Hindi text.
pub fn localize_acts(conn: &Connection, acts: &mut [Act]) -> bool {
    let mut complete = true;
    for act in acts {
        if !localize_act(conn, act) {
            complete = false;
        }
    }
    complete
}

pub fn localize_act(conn: &Connection, act: &mut Act) -> bool {
    let title = text(
        conn,
        "SELECT title_hi FROM acts WHERE act_id=?",
        &[&act.act_id],
    )
    .unwrap_or(None);
    let short = text(
        conn,
        "SELECT short_title_hi FROM acts WHERE act_id=?",
        &[&act.act_id],
    )
    .unwrap_or(None);
    let source = text(
        conn,
        "SELECT hi_source FROM acts WHERE act_id=?",
        &[&act.act_id],
    )
    .unwrap_or(None);
    act.title_hi = title.clone();
    act.short_title_hi = short.clone();
    act.hi_source = source;
    if let Some(title) = title {
        act.title = title;
    }
    if let Some(short) = short {
        act.short_title = short;
    }
    act.title_hi.is_some()
}

pub fn localize_revisions(conn: &Connection, revisions: &mut [Revision]) -> bool {
    let mut complete = true;
    for revision in revisions {
        let amending = text(
            conn,
            "SELECT amending_act_hi FROM revisions WHERE commit_sha=?",
            &[&revision.commit_sha],
        )
        .unwrap_or(None);
        let summary = text(
            conn,
            "SELECT summary_hi FROM revisions WHERE commit_sha=?",
            &[&revision.commit_sha],
        )
        .unwrap_or(None);
        revision.amending_act_hi = amending.clone();
        revision.summary_hi = summary.clone();
        if let Some(amending) = amending {
            revision.amending_act = amending;
        }
        if let Some(summary) = summary {
            revision.message = summary;
        } else {
            complete = false;
        }
    }
    complete
}

pub fn localize_sections(conn: &Connection, act_id: &str, sections: &mut [Section]) -> bool {
    let mut complete = true;
    for section in sections {
        let hi = conn
            .query_row(
                "SELECT heading_hi,body_md_hi FROM sections WHERE act_id=?1 AND section_num=?2 \
                 AND (body_md_hi IS NOT NULL OR heading_hi IS NOT NULL) ORDER BY rowid DESC LIMIT 1",
                params![act_id, section.section_num],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .optional()
            .unwrap_or(None);
        match hi {
            Some((heading, body))
                if heading.as_deref().is_some_and(|v| !v.is_empty())
                    || body.as_deref().is_some_and(|v| !v.is_empty()) =>
            {
                section.heading_hi = heading.clone();
                section.body_md_hi = body.clone();
                if let Some(heading) = heading.filter(|v| !v.is_empty()) {
                    section.heading = heading;
                }
                if let Some(body) = body.filter(|v| !v.is_empty()) {
                    section.body_md = body;
                }
            }
            _ => complete = false,
        }
    }
    complete
}

pub fn words(from: &str, to: &str) -> Vec<WordChange> {
    TextDiff::from_words(from, to)
        .iter_all_changes()
        .map(|change| WordChange {
            op: match change.tag() {
                ChangeTag::Delete => "delete".to_string(),
                ChangeTag::Insert => "insert".to_string(),
                ChangeTag::Equal => "equal".to_string(),
            },
            value: change.value().to_string(),
        })
        .collect()
}

/// Recompute diffs from Hindi section bodies when both revisions have them.
pub fn localize_diff(conn: &Connection, diff: &mut DiffResponse, from: &str, to: &str) -> bool {
    let mut complete = true;
    let get = |sha: &str, num: &str| -> Option<String> {
        conn.query_row(
            "SELECT body_md_hi FROM sections WHERE act_id=?1 AND section_num=?2 AND commit_sha=?3 \
             AND body_md_hi IS NOT NULL AND body_md_hi != '' LIMIT 1",
            params![diff.act_id, num, sha],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .unwrap_or(None)
    };
    for section in &mut diff.sections {
        match (get(from, &section.section_num), get(to, &section.section_num)) {
            (Some(from_hi), Some(to_hi)) => {
                section.from_body_hi = Some(from_hi.clone());
                section.to_body_hi = Some(to_hi.clone());
                section.from_body = from_hi.clone();
                section.to_body = to_hi.clone();
                section.words = words(&from_hi, &to_hi);
            }
            _ => complete = false,
        }
    }
    complete
}

pub fn localize_search(conn: &Connection, response: &mut SearchResponse) -> bool {
    let mut complete = true;
    for hit in &mut response.results {
        let title = text(
            conn,
            "SELECT title_hi FROM acts WHERE act_id=?",
            &[&hit.act_id],
        )
        .unwrap_or(None);
        let section = if hit.section_num.is_empty() {
            None
        } else {
            conn.query_row(
                "SELECT heading_hi,body_md_hi FROM sections WHERE act_id=?1 AND section_num=?2 \
                 AND (heading_hi IS NOT NULL OR body_md_hi IS NOT NULL) ORDER BY rowid DESC LIMIT 1",
                params![hit.act_id, hit.section_num],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                    ))
                },
            )
            .optional()
            .unwrap_or(None)
        };
        match (&title, &section) {
            (Some(title), _) => hit.title = title.clone(),
            (None, _) => complete = false,
        }
        if let Some((heading, body)) = section {
            if let Some(heading) = heading.filter(|v| !v.is_empty()) {
                hit.heading = heading;
            }
            if let Some(body) = body.filter(|v| !v.is_empty()) {
                hit.snippet = body.chars().take(240).collect::<String>();
            }
        }
    }
    complete
}
