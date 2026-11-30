//! Wire types for the REST + MCP contract in docs/ARCHITECTURE.md.
//! Field names are intentionally snake_case: they match the DB columns and
//! the TypeScript shapes in the contract exactly (no serde rename_all).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub struct Act {
    pub act_id: String,
    pub path: String,
    pub title: String,
    pub short_title: String,
    pub enacted: String,
    pub enforced: String,
    pub status: String,
    pub branch: String,
    pub latest_commit: String,
    pub gazette_ref: String,
    pub source_url: String,
    pub amending_act: String,
    pub aliases: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_hi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_title_hi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hi_source: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TocItem {
    pub id: String,
    pub section_num: String,
    pub heading: String,
    pub order_index: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Section {
    pub id: String,
    pub act_id: String,
    pub commit_sha: String,
    pub section_num: String,
    pub heading: String,
    pub body_md: String,
    pub order_index: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_hi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_md_hi: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Revision {
    pub commit_sha: String,
    pub act_id: String,
    pub branch: String,
    pub enforced_date: String,
    pub amending_act: String,
    pub gazette_ref: String,
    pub bill_url: String,
    pub message: String,
    pub parent_sha: String,
    pub commit_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amending_act_hi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_hi: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WordChange {
    pub op: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffSection {
    pub section_num: String,
    pub heading: String,
    pub status: String,
    pub from_body: String,
    pub to_body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_body_hi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_body_hi: Option<String>,
    pub words: Vec<WordChange>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub act_id: String,
    pub path: String,
    pub title: String,
    pub short_title: String,
    pub status: String,
    pub branch: String,
    pub section_num: String,
    pub heading: String,
    pub snippet: String,
    pub match_type: String,
}

#[derive(Debug, Serialize)]
pub struct SearchResponse {
    pub query: String,
    pub branch: String,
    pub results: Vec<SearchHit>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

#[derive(Debug, Serialize)]
pub struct ActsResponse {
    pub acts: Vec<Act>,
    pub limit: i64,
    pub offset: i64,
    pub total: i64,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

#[derive(Debug, Serialize)]
pub struct ActDetail {
    pub act: Act,
    pub toc: Vec<TocItem>,
    pub sections: Vec<Section>,
    pub revisions: Vec<Revision>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

#[derive(Debug, Serialize)]
pub struct RevisionDetail {
    pub act: Act,
    pub revision: Revision,
    pub toc: Vec<TocItem>,
    pub sections: Vec<Section>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

#[derive(Debug, Serialize)]
pub struct DiffResponse {
    pub act_id: String,
    pub from: Option<Revision>,
    pub to: Option<Revision>,
    pub sections: Vec<DiffSection>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

#[derive(Debug, Serialize)]
pub struct AmendmentsResponse {
    pub branch: String,
    pub amendments: Vec<Revision>,
    pub limit: i64,
    pub offset: i64,
    pub total: i64,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

#[derive(Debug, Serialize)]
pub struct SectionHistoryEntry {
    pub commit_sha: String,
    pub prev_commit_sha: String,
    pub change_type: String,
    pub content_hash: String,
    pub enforced_date: String,
    pub amending_act: String,
    pub gazette_ref: String,
    pub message: String,
    pub commit_date: String,
    pub heading: String,
    pub from_body: String,
    pub to_body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_body_hi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_body_hi: Option<String>,
    pub words: Vec<WordChange>,
}

#[derive(Debug, Serialize)]
pub struct SectionHistoryResponse {
    pub act_id: String,
    pub section_num: String,
    pub revisions: Vec<SectionHistoryEntry>,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}

/// One entry from data/crosswalks/ipc-bns.json (IDs and notes only).
#[derive(Debug, Clone, Deserialize)]
pub struct CrosswalkSource {
    pub ipc_section: String,
    pub bns_section: String,
    pub topic: String,
    pub notes: String,
}

#[derive(Debug, Serialize)]
pub struct CrosswalkMapping {
    pub ipc_section: String,
    pub bns_section: String,
    pub topic: String,
    pub notes: String,
    pub ipc_text: String,
    pub bns_text: String,
    pub ipc_act_id: String,
    pub bns_act_id: String,
    pub ipc_source: String,
    pub bns_source: String,
}

#[derive(Debug, Serialize)]
pub struct CrosswalkResponse {
    pub mappings: Vec<CrosswalkMapping>,
    pub total: usize,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub fallback_to_en: bool,
}
