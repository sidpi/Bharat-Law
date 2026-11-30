//! Section-level isolation for the reconstructed Constitution history.

use std::path::Path;

use api::db;
use rusqlite::{Connection, OpenFlags};

const ACT: &str = "constitution-1950";

fn conn() -> Option<Connection> {
    let path = Path::new("data/laws.db");
    if !path.exists() {
        eprintln!("skipping: data/laws.db has not been built");
        return None;
    }
    Some(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap())
}

fn acts(conn: &Connection, section: &str) -> Vec<String> {
    db::section_history(conn, ACT, section)
        .unwrap()
        .revisions
        .into_iter()
        .map(|entry| entry.amending_act)
        .collect()
}

#[test]
fn constitution_has_thirteen_reconstructed_commits() {
    let Some(conn) = conn() else { return };
    let revisions = db::load_revisions(&conn, ACT).unwrap();
    assert_eq!(revisions.len(), 13, "expected base + 12 landmark amendments");
    assert!(revisions
        .iter()
        .any(|r| r.commit_date == "1950-01-26" && r.message.contains("original text")));
    assert!(revisions.iter().any(|r| r.commit_date == "2026-04-16"
        && r.amending_act.contains("One Hundred and Sixth")));
}

#[test]
fn section_revisions_are_isolated_across_articles() {
    let Some(conn) = conn() else { return };

    let nineteen = acts(&conn, "19");
    for needle in [
        "First Amendment",
        "Sixteenth Amendment",
        "Forty-fourth Amendment",
        "Ninety-seventh Amendment",
    ] {
        assert!(
            nineteen.iter().any(|act| act.contains(needle)),
            "Article 19 history is missing {needle}: {nineteen:?}"
        );
    }

    let twenty_one_a = acts(&conn, "21A");
    assert_eq!(twenty_one_a.len(), 1, "Article 21A should only be added once");
    assert!(twenty_one_a[0].contains("Eighty-sixth Amendment"));

    let three_twenty_six = acts(&conn, "326");
    assert_eq!(three_twenty_six.len(), 2, "Article 326 should be original + 61st");
    assert!(three_twenty_six.iter().any(|act| act.contains("Sixty-first Amendment")));

    let three_fifty_two = acts(&conn, "352");
    assert!(three_fifty_two
        .iter()
        .any(|act| act.contains("Forty-fourth Amendment")));

    // Article 21 was never patched by this milestone set.
    assert_eq!(acts(&conn, "21").len(), 1);
}
