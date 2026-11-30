//! Canonical intermediate representation shared by seed, Parquet and overlay ingestion.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Seed {
    pub act_id: String,
    pub path: String,
    pub title: String,
    pub short_title: String,
    pub aliases: Vec<String>,
    pub enacted: String,
    pub gazette_ref: String,
    pub source_url: String,
    #[serde(default)]
    pub source_publisher: String,
    #[serde(default)]
    pub coverage_scope: Vec<String>,
    #[serde(default)]
    pub coverage_note: String,
    #[serde(default = "default_jurisdiction")]
    pub jurisdiction: String,
    #[serde(default = "default_jurisdiction_label")]
    pub jurisdiction_label: String,
    #[serde(default = "default_has_text")]
    pub has_text: bool,
    #[serde(default)]
    pub title_hi: String,
    #[serde(default)]
    pub short_title_hi: String,
    #[serde(default = "default_hi_source")]
    pub hi_source: String,
    pub revisions: Vec<RevisionSeed>,
}

fn default_jurisdiction() -> String {
    "central".to_string()
}
fn default_jurisdiction_label() -> String {
    "Central".to_string()
}
fn default_has_text() -> bool {
    true
}
fn default_hi_source() -> String {
    "none".to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct RevisionSeed {
    pub id: String,
    pub date: String,
    pub message: String,
    pub amending_act: String,
    pub enforced: String,
    pub gazette_ref: String,
    pub bill_url: String,
    pub branch: String,
    pub status: String,
    #[serde(default)]
    pub delete_path: bool,
    #[serde(default)]
    pub amending_act_hi: String,
    #[serde(default)]
    pub summary_hi: String,
    pub chapters: Vec<Chapter>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Chapter {
    pub title: String,
    pub sections: Vec<SectionSeed>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SectionSeed {
    pub number: String,
    pub kind: String,
    pub heading: String,
    pub body: String,
    #[serde(default)]
    pub footnotes: Vec<String>,
    #[serde(default)]
    pub heading_hi: String,
    #[serde(default)]
    pub body_hi: String,
}
