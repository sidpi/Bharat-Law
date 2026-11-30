//! Weighted BM25, citation pinning and jurisdiction ranking against the real corpus.

use std::path::Path;

use api::db;
use api::models::SearchResponse;
use rusqlite::{Connection, OpenFlags};

fn corpus() -> Option<Connection> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/laws.db");
    if !path.exists() {
        eprintln!("skipping: data/laws.db has not been built");
        return None;
    }
    Some(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap())
}

fn show(label: &str, response: &SearchResponse) {
    let top: Vec<String> = response
        .results
        .iter()
        .take(5)
        .map(|h| format!("{}{}", h.act_id, if h.section_num.is_empty() { String::new() } else { format!("#{}", h.section_num) }))
        .collect();
    eprintln!("{label}: {}", top.join(", "));
}

#[test]
fn public_order_ranks_constitution_ahead_of_police_act() {
    let Some(conn) = corpus() else { return };
    let response = db::search_in(&conn, "public order", None, "all").unwrap();
    show("public order [all]", &response);
    let constitution = response
        .results
        .iter()
        .position(|hit| hit.act_id == "constitution-1950")
        .expect("Constitution of India missing from 'public order' results");
    let police = response
        .results
        .iter()
        .position(|hit| hit.act_id == "ind-central-2264");
    assert!(
        police.is_none_or(|index| constitution < index),
        "Police Act 1861 outranks the Constitution"
    );
    assert!(
        response.results.iter().any(|hit| hit.snippet.contains("<mark>")),
        "fulltext results are not highlighted"
    );
}

#[test]
fn structured_citations_pin_the_exact_section() {
    let Some(conn) = corpus() else { return };
    let article = db::search_in(&conn, "Article 21", None, "all").unwrap();
    show("Article 21 [all]", &article);
    assert_eq!(article.results[0].act_id, "constitution-1950");
    assert_eq!(article.results[0].section_num, "21");

    let bns = db::search_in(&conn, "BNS 103", None, "all").unwrap();
    show("BNS 103 [all]", &bns);
    assert_eq!(bns.results[0].act_id, "ind-central-20062");
    assert_eq!(bns.results[0].section_num, "103");
}

#[test]
fn citation_punctuation_never_breaks_fts() {
    let Some(conn) = corpus() else { return };
    for query in ["Section 19(2)", "66-A", "45/2023", "s. 66-A"] {
        let response = db::search_in(&conn, query, None, "all")
            .unwrap_or_else(|error| panic!("{query} failed: {error}"));
        show(query, &response);
    }
}

#[test]
fn bihar_jurisdiction_ranks_bihar_acts() {
    let Some(conn) = corpus() else { return };
    for (query, expected) in [
        ("Bihar Prohibition", "br-2016-20"),
        ("BGST", "br-2017-12"),
    ] {
        let response = db::search_in(&conn, query, None, "br").unwrap();
        show(&format!("{query} [br]"), &response);
        assert_eq!(response.results[0].act_id, expected, "{query} did not pin its Bihar Act");
        assert!(
            response.results.iter().all(|hit| hit.act_id.starts_with("br-")),
            "jurisdiction filter leaked a non-Bihar Act"
        );
    }
}
