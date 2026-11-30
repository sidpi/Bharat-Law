//! Integration test: section-level history must be independent per section.

use api::db;
use rusqlite::{params, Connection};

const SCHEMA: &str = "
CREATE TABLE revisions (
  commit_sha TEXT PRIMARY KEY, act_id TEXT NOT NULL, branch TEXT NOT NULL,
  enforced_date TEXT NOT NULL DEFAULT '', amending_act TEXT NOT NULL DEFAULT '',
  gazette_ref TEXT NOT NULL DEFAULT '', bill_url TEXT NOT NULL DEFAULT '',
  message TEXT NOT NULL, parent_sha TEXT NOT NULL DEFAULT '',
  commit_date TEXT NOT NULL DEFAULT ''
);
CREATE TABLE sections (
  id TEXT NOT NULL, act_id TEXT NOT NULL, commit_sha TEXT NOT NULL,
  section_num TEXT NOT NULL, heading TEXT NOT NULL, body_md TEXT NOT NULL,
  order_index INTEGER NOT NULL, PRIMARY KEY (commit_sha, id)
);
CREATE TABLE section_revisions (
  act_id TEXT NOT NULL, section_num TEXT NOT NULL, commit_sha TEXT NOT NULL,
  prev_commit_sha TEXT NOT NULL DEFAULT '', change_type TEXT NOT NULL,
  content_hash TEXT NOT NULL
);
";

const ACT: &str = "constitution-of-india";
const SHA_1950: &str = "sha1950";
const SHA_1951: &str = "sha1951";

fn fixture() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(SCHEMA).unwrap();
    conn.execute(
        "INSERT INTO revisions VALUES (?1,?2,'main','1950-01-26','','','',
         'Commencement of the Constitution of India','','1950-01-26')",
        params![SHA_1950, ACT],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO revisions VALUES (?1,?2,'main','1951-06-18',?3,'GSR 1','',
         'Constitution (First Amendment) Act, 1951',?4,'1951-06-18')",
        params![SHA_1951, ACT, "Constitution (First Amendment) Act, 1951", SHA_1950],
    )
    .unwrap();

    for (sha, body) in [
        (SHA_1950, "All citizens shall have the right to freedom of speech."),
        (SHA_1951, "All citizens shall have the right to freedom of speech and public order."),
    ] {
        conn.execute(
            "INSERT INTO sections VALUES ('s-19',?1,?2,'19','Freedom of speech',?3,0)",
            params![ACT, sha, body],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sections VALUES ('s-21',?1,?2,'21','Protection of life and personal liberty',?3,1)",
            params![ACT, sha, "No person shall be deprived of his life or personal liberty."],
        )
        .unwrap();
    }

    conn.execute(
        "INSERT INTO section_revisions VALUES (?1,'19',?2,'','added','h1')",
        params![ACT, SHA_1950],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO section_revisions VALUES (?1,'21',?2,'','added','h2')",
        params![ACT, SHA_1950],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO section_revisions VALUES (?1,'19',?2,?3,'modified','h3')",
        params![ACT, SHA_1951, SHA_1950],
    )
    .unwrap();
    conn
}

#[test]
fn article19_edit_does_not_appear_in_article21_history() {
    let conn = fixture();
    let nineteen = db::section_history(&conn, ACT, "19").unwrap();
    let twenty_one = db::section_history(&conn, ACT, "21").unwrap();

    assert_eq!(nineteen.revisions.len(), 2);
    assert_eq!(nineteen.revisions[0].commit_sha, SHA_1951);
    assert_eq!(nineteen.revisions[0].change_type, "modified");
    assert_eq!(nineteen.revisions[0].prev_commit_sha, SHA_1950);
    assert_eq!(
        nineteen.revisions[0].amending_act,
        "Constitution (First Amendment) Act, 1951"
    );
    assert!(nineteen.revisions[0]
        .words
        .iter()
        .any(|w| w.op == "insert" && w.value.contains("public")));

    assert_eq!(twenty_one.revisions.len(), 1);
    assert_eq!(twenty_one.revisions[0].commit_sha, SHA_1950);
    assert!(
        twenty_one
            .revisions
            .iter()
            .all(|entry| entry.commit_sha != SHA_1951),
        "the Article 19 amendment leaked into Article 21's history"
    );
}
