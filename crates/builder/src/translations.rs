//! Committed Hindi translation overlays applied after ingestion.
//! Each `data/translations/hi/<act_id>.json` is resumable cache data: the
//! builder embeds its fields in frontmatter; the indexer reads the same files
//! to populate the Hindi columns and FTS index.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::types::Seed;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HindiSection {
    #[serde(default)]
    pub heading_hi: String,
    #[serde(default)]
    pub body_md_hi: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HindiRevision {
    #[serde(default)]
    pub amending_act_hi: String,
    #[serde(default)]
    pub summary_hi: String,
    #[serde(default)]
    pub sections: HashMap<String, HindiSection>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Translation {
    #[serde(default)]
    pub title_hi: String,
    #[serde(default)]
    pub short_title_hi: String,
    #[serde(default)]
    pub hi_source: String,
    #[serde(default)]
    pub amending_act_hi: String,
    #[serde(default)]
    pub summary_hi: String,
    #[serde(default)]
    pub sections: HashMap<String, HindiSection>,
    #[serde(default)]
    pub revisions: HashMap<String, HindiRevision>,
}

/// Load every overlay whose filename matches an ingested Act.
pub fn load(dir: &Path) -> Result<HashMap<String, Translation>> {
    let mut out = HashMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().and_then(|v| v.to_str()) != Some("json") {
            continue;
        }
        let act_id = path
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_string();
        let text = fs::read_to_string(&path)
            .with_context(|| format!("reading translation {}", path.display()))?;
        let translation: Translation = serde_json::from_str(&text)
            .with_context(|| format!("parsing translation {}", path.display()))?;
        out.insert(act_id, translation);
    }
    Ok(out)
}

/// Merge translations into seeds. Existing English text is never overwritten.
pub fn apply(seeds: &mut [Seed], translations: &HashMap<String, Translation>) {
    for seed in seeds {
        let Some(translation) = translations.get(&seed.act_id) else {
            continue;
        };
        if !translation.title_hi.is_empty() {
            seed.title_hi = translation.title_hi.clone();
        }
        if !translation.short_title_hi.is_empty() {
            seed.short_title_hi = translation.short_title_hi.clone();
        }
        let source = if translation.hi_source.is_empty() {
            "translated"
        } else {
            &translation.hi_source
        };
        seed.hi_source = source.to_string();
        for revision in &mut seed.revisions {
            let specific = translation.revisions.get(&revision.id);
            revision.amending_act_hi = specific
                .and_then(|r| {
                    if r.amending_act_hi.is_empty() {
                        None
                    } else {
                        Some(r.amending_act_hi.clone())
                    }
                })
                .or_else(|| {
                    if translation.amending_act_hi.is_empty() {
                        None
                    } else {
                        Some(translation.amending_act_hi.clone())
                    }
                })
                .unwrap_or_default();
            revision.summary_hi = specific
                .and_then(|r| {
                    if r.summary_hi.is_empty() {
                        None
                    } else {
                        Some(r.summary_hi.clone())
                    }
                })
                .or_else(|| {
                    if translation.summary_hi.is_empty() {
                        None
                    } else {
                        Some(translation.summary_hi.clone())
                    }
                })
                .unwrap_or_default();
            for chapter in &mut revision.chapters {
                for section in &mut chapter.sections {
                    let hi = specific
                        .and_then(|r| r.sections.get(&section.number))
                        .or_else(|| translation.sections.get(&section.number));
                    if let Some(hi) = hi {
                        section.heading_hi = hi.heading_hi.clone();
                        section.body_hi = hi.body_md_hi.clone();
                    }
                }
            }
        }
    }
}
