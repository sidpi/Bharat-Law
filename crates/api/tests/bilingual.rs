//! Hindi corpus, FTS and graceful-fallback checks against the real database.

use std::path::Path;

use api::{db, i18n};
use rusqlite::{params, Connection, OpenFlags};

fn corpus() -> Option<Connection> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/laws.db");
    if !path.exists() {
        eprintln!("skipping: data/laws.db has not been built");
        return None;
    }
    Some(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap())
}

#[test]
fn constitution_hindi_text_differs_across_revisions() {
    let Some(conn) = corpus() else { return };
    let mut stmt = conn
        .prepare(
            "SELECT commit_sha FROM revisions WHERE act_id='constitution-1950' ORDER BY enforced_date",
        )
        .unwrap();
    let shas: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(shas.len(), 13, "Constitution must replay 13 commits");
    let bodies: Vec<String> = shas
        .iter()
        .map(|sha| {
            conn.query_row(
                "SELECT body_md_hi FROM sections WHERE act_id='constitution-1950' \
                 AND section_num='19' AND commit_sha=? LIMIT 1",
                params![sha],
                |row| row.get::<_, Option<String>>(0),
            )
            .unwrap()
            .unwrap_or_default()
        })
        .collect();
    assert!(
        bodies.iter().all(|body| !body.is_empty()),
        "every revision needs Hindi Article 19"
    );
    let first_change = i18n::words(&bodies[0], &bodies[1])
        .into_iter()
        .any(|change| change.op != "equal" && change.value.chars().any(|c| c.is_alphanumeric()));
    assert!(first_change, "1950 -> 42nd Hindi diff has no word changes");
    for pair in bodies.windows(2) {
        let changes = i18n::words(&pair[0], &pair[1]);
        assert!(!changes.is_empty(), "Hindi diff must produce word triples");
    }
}

#[test]
fn devanagari_queries_are_searchable() {
    let Some(conn) = corpus() else { return };
    for query in ["प्राण और दैहिक स्वतंत्रता", "संविधान", "बिहार मद्यनिषेध"] {
        let response = db::search_in(&conn, query, None, "all")
            .unwrap_or_else(|error| panic!("{query} failed: {error}"));
        assert!(!response.results.is_empty(), "{query} returned no results");
        eprintln!("{query}: {}", response.results[0].act_id);
    }
}

#[test]
fn untranslated_acts_fall_back_to_english() {
    let Some(conn) = corpus() else { return };
    let mut act = db::load_act(&conn, "ind-central-2264")
        .unwrap()
        .expect("Police Act 1861 missing");
    let english = act.title.clone();
    let complete = i18n::localize_act(&conn, &mut act);
    assert!(!complete, "untranslated Act must report a fallback");
    assert_eq!(act.title, english, "English title must remain on fallback");
}
