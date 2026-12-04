//! Hugging Face dataset watcher. Rebuilds only when a watched blob changes.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{
    fetch_bytes, fetch_text, load_state, now, update_state, write_json, Context as SyncContext,
    HF_FILES, HF_TREE_URL,
};

#[derive(Debug, Deserialize)]
struct TreeEntry {
    path: String,
    oid: Option<String>,
    size: Option<u64>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HfDiff {
    pub generated_at: String,
    pub changed_blobs: Vec<BlobChange>,
    pub report_totals: ReportTotalsDiff,
    pub added_acts: Vec<ActDelta>,
    pub removed_acts: Vec<ActDelta>,
    pub modified_section_counts: Vec<SectionCountChange>,
    pub new_slug_fallbacks: Vec<SlugFallback>,
}

#[derive(Debug, Serialize)]
pub struct BlobChange {
    pub name: String,
    pub old_oid: String,
    pub new_oid: String,
    pub old_size: Option<u64>,
    pub new_size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReportTotals {
    pub total_acts_ingested: u64,
    pub total_rows: u64,
    pub total_sections: u64,
    pub slug_fallback_acts: u64,
}

#[derive(Debug, Serialize)]
pub struct ReportTotalsDiff {
    pub before: ReportTotals,
    pub after: ReportTotals,
}

#[derive(Debug, Serialize)]
pub struct ActDelta {
    pub act_id: String,
    pub sections: usize,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct SectionCountChange {
    pub act_id: String,
    pub before: usize,
    pub after: usize,
    pub delta: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SlugFallback {
    pub act_id: String,
    pub title: String,
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
struct ActSnapshot {
    sections: usize,
    path: String,
}

pub fn check(ctx: &SyncContext) -> Result<String> {
    let body = fetch_text(ctx, HF_TREE_URL, "hf-tree.json")?;
    let entries: Vec<TreeEntry> =
        serde_json::from_str(&body).context("parsing Hugging Face tree response")?;
    let state = load_state(&ctx.paths.state)?;

    let mut changed = Vec::new();
    for name in HF_FILES {
        let Some(entry) = entries
            .iter()
            .find(|e| e.path == name && e.kind.as_deref().unwrap_or("file") == "file")
        else {
            continue;
        };
        let oid = entry.oid.clone().unwrap_or_default();
        let size = entry.size.unwrap_or(0);
        let previous = state.hf_blobs.get(name);
        let is_new = previous.map_or(true, |p| p.oid != oid || p.size != size);
        if is_new {
            changed.push(BlobChange {
                name: name.to_string(),
                old_oid: previous.map(|p| p.oid.clone()).unwrap_or_default(),
                new_oid: oid,
                old_size: previous.map(|p| p.size),
                new_size: size,
            });
        }
    }

    if changed.is_empty() {
        return Ok("HF blobs unchanged".to_string());
    }
    if ctx.dry_run {
        return Ok(format!(
            "HF change detected (dry run, no download/build): {}",
            changed
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    let token = std::env::var("HF_TOKEN").ok().filter(|t| !t.is_empty());
    let mut downloaded = BTreeMap::new();
    for blob in &changed {
        let url = format!(
            "https://huggingface.co/datasets/vaquill/open-india-law/resolve/main/{}?download=true",
            blob.name
        );
        let bytes = fetch_bytes(
            ctx,
            &url,
            &blob.name,
            token.as_deref(),
            ctx.download_timeout,
        )?;
        let destination = ctx.paths.raw.join(&blob.name);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&destination, &bytes)
            .with_context(|| format!("writing {}", destination.display()))?;
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let digest: String = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        downloaded.insert(
            blob.name.clone(),
            crate::HfBlobState {
                oid: blob.new_oid.clone(),
                size: blob.new_size,
                sha256: digest,
                observed_at: now(),
            },
        );
    }

    let parquet: Vec<PathBuf> = HF_FILES
        .iter()
        .map(|name| ctx.paths.raw.join(name))
        .filter(|path| path.exists())
        .collect();
    if parquet.is_empty() {
        return Err(anyhow!("no local parquet file to build from"));
    }

    let before_report = crate::read_json(&ctx.paths.ingestion_report);
    let before_repo = snapshot_repo(&ctx.paths.repo);
    run_builder(&ctx.paths.root, &parquet)?;
    let after_report = crate::read_json(&ctx.paths.ingestion_report);
    let after_repo = snapshot_repo(&ctx.paths.repo);
    let diff = build_diff(changed, before_report.as_ref(), after_report.as_ref(), before_repo, after_repo);

    let path = ctx.paths.inbox.join("hf-DIFF.json");
    write_json(&path, &diff)?;

    // Only mark blobs as seen after the rebuild succeeded, so a failed build is retried.
    update_state(ctx, |state| {
        for (name, blob) in downloaded {
            state.hf_blobs.insert(name, blob);
        }
    })?;
    Ok(format!(
        "rebuilt from {} parquet file(s); diff at {}",
        parquet.len(),
        path.display()
    ))
}

fn run_builder(root: &Path, parquet: &[PathBuf]) -> Result<()> {
    let mut command = Command::new("cargo");
    command
        .args(["run", "-q", "-p", "builder", "--"])
        .current_dir(root);
    for file in parquet {
        command.arg("--parquet").arg(file);
    }
    command.arg("--merge-overlays");
    let output = command.output().context("starting builder")?;
    if !output.status.success() {
        return Err(anyhow!(
            "builder failed: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}

fn build_diff(
    changed_blobs: Vec<BlobChange>,
    before_report: Option<&serde_json::Value>,
    after_report: Option<&serde_json::Value>,
    before_repo: BTreeMap<String, ActSnapshot>,
    after_repo: BTreeMap<String, ActSnapshot>,
) -> HfDiff {
    let before_slugs = slug_fallbacks(before_report);
    let after_slugs = slug_fallbacks(after_report);
    let new_slug_fallbacks = after_slugs
        .into_iter()
        .filter(|(id, _)| !before_slugs.contains_key(id))
        .map(|(_, value)| value)
        .collect();
    let mut modified_section_counts = Vec::new();
    for (act_id, after) in &after_repo {
        if let Some(before) = before_repo.get(act_id) {
            if before.sections != after.sections {
                modified_section_counts.push(SectionCountChange {
                    act_id: act_id.clone(),
                    before: before.sections,
                    after: after.sections,
                    delta: after.sections as i64 - before.sections as i64,
                });
            }
        }
    }
    HfDiff {
        generated_at: now(),
        changed_blobs,
        report_totals: ReportTotalsDiff {
            before: totals(before_report),
            after: totals(after_report),
        },
        added_acts: after_repo
            .iter()
            .filter(|(id, _)| !before_repo.contains_key(*id))
            .map(|(id, act)| ActDelta {
                act_id: id.clone(),
                sections: act.sections,
                path: act.path.clone(),
            })
            .collect(),
        removed_acts: before_repo
            .iter()
            .filter(|(id, _)| !after_repo.contains_key(*id))
            .map(|(id, act)| ActDelta {
                act_id: id.clone(),
                sections: act.sections,
                path: act.path.clone(),
            })
            .collect(),
        modified_section_counts,
        new_slug_fallbacks,
    }
}

fn totals(value: Option<&serde_json::Value>) -> ReportTotals {
    let field = |name: &str| -> u64 {
        value
            .and_then(|v| v.get(name))
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    };
    ReportTotals {
        total_acts_ingested: field("total_acts_ingested"),
        total_rows: field("total_rows"),
        total_sections: field("total_sections"),
        slug_fallback_acts: field("slug_fallback_acts"),
    }
}

fn slug_fallbacks(value: Option<&serde_json::Value>) -> BTreeMap<String, SlugFallback> {
    let mut out = BTreeMap::new();
    let Some(rows) = value.and_then(|v| v.get("malformed_rows")).and_then(|v| v.as_array())
    else {
        return out;
    };
    for row in rows {
        let field = |name: &str| -> String {
            row.get(name)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let act_id = field("act_id");
        if act_id.is_empty() {
            continue;
        }
        out.insert(
            act_id.clone(),
            SlugFallback {
                act_id,
                title: field("title"),
                path: field("path"),
                reason: field("reason"),
            },
        );
    }
    out
}

fn snapshot_repo(repo: &Path) -> BTreeMap<String, ActSnapshot> {
    let mut out = BTreeMap::new();
    let laws = repo.join("laws");
    if laws.exists() {
        visit(&laws, &laws, &mut out);
    }
    out
}

fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<String, ActSnapshot>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit(root, &path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let Some(act_id) = frontmatter_act_id(&text) else {
                continue;
            };
            let sections = text
                .lines()
                .filter(|line| line.starts_with("### "))
                .filter(|line| {
                    let heading = &line[4..];
                    heading.starts_with("Section ") || heading.starts_with("Article ")
                })
                .count();
            out.insert(
                act_id,
                ActSnapshot {
                    sections,
                    path: path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/"),
                },
            );
        }
    }
}

fn frontmatter_act_id(text: &str) -> Option<String> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        if let Some(value) = line.strip_prefix("act_id:") {
            let id = value.trim().trim_matches('"').trim_matches('\'');
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}
