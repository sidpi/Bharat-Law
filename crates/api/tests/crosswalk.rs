//! Crosswalk hydration must use real corpus text on both sides.

use std::fs;
use std::path::Path;

use api::db;
use api::models::CrosswalkSource;
use rusqlite::{Connection, OpenFlags};

#[test]
fn crosswalk_hydrates_every_mapping_from_the_ingested_corpus() {
    let db_path = Path::new("data/laws.db");
    if !db_path.exists() {
        eprintln!("skipping: data/laws.db has not been built");
        return;
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let raw = fs::read_to_string("data/crosswalks/ipc-bns.json").unwrap();
    let source: Vec<CrosswalkSource> = serde_json::from_str(&raw).unwrap();
    let response = db::load_crosswalk(&conn, &source).unwrap();

    assert_eq!(response.total, source.len());
    assert!(!response.mappings.is_empty());
    for mapping in &response.mappings {
        assert!(
            !mapping.ipc_text.trim().is_empty(),
            "IPC {} has no text", mapping.ipc_section
        );
        assert!(
            !mapping.bns_text.trim().is_empty(),
            "BNS {} has no text", mapping.bns_section
        );
        assert!(
            mapping.ipc_act_id.starts_with("ind-"),
            "IPC side is not the ingested corpus Act: {}", mapping.ipc_act_id
        );
        assert_eq!(mapping.ipc_source, "parquet");
        assert!(
            mapping.bns_act_id.starts_with("ind-"),
            "BNS side is not the ingested corpus Act: {}", mapping.bns_act_id
        );
        assert_eq!(mapping.bns_source, "parquet");
    }
}
