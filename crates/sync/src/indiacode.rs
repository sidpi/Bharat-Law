//! India Code listing checker. Canonical IDs from the registry are never rewritten.

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::{
    load_state, local_date, now, strip_tags, update_state, write_json,
    Context as SyncContext, SyncReport, Warning, INDIA_CODE_BIHAR_URL, INDIA_CODE_CENTRAL_URL,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndiaCodeFinding {
    pub handle: String,
    pub act_id: String,
    pub title: String,
    pub jurisdiction: String,
    pub url: String,
    pub status: String,
    pub id_source: String,
    pub seen_at: String,
}

static ANCHOR: OnceLock<Regex> = OnceLock::new();
static HREF: OnceLock<Regex> = OnceLock::new();
static HANDLE: OnceLock<Regex> = OnceLock::new();
static TITLE_ATTR: OnceLock<Regex> = OnceLock::new();

fn anchor() -> &'static Regex {
    ANCHOR.get_or_init(|| {
        Regex::new(r"(?is)<a\b(?P<attrs>[^>]*)>(?P<text>.*?)</a>").expect("anchor regex")
    })
}
fn href() -> &'static Regex {
    HREF.get_or_init(|| Regex::new(r#"(?is)href\s*=\s*["']?([^"'\s>]+)"#).expect("href regex"))
}
fn handle() -> &'static Regex {
    HANDLE.get_or_init(|| Regex::new(r"/handle/123456789/(\d+)").expect("handle regex"))
}
fn title_attr() -> &'static Regex {
    TITLE_ATTR.get_or_init(|| Regex::new(r#"(?is)title\s*=\s*"([^"]+)""#).expect("title regex"))
}

/// Pull `(handle, title)` pairs out of a DSpace 9.1 HAL+JSON browse response.
pub fn parse_dspace_items(json: &str) -> Result<Vec<(String, String)>> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let Some(items) = value
        .get("_embedded")
        .and_then(|v| v.get("items"))
        .and_then(|v| v.as_array())
    else {
        return Ok(out);
    };
    for item in items {
        let Some(raw_handle) = item.get("handle").and_then(|v| v.as_str()) else {
            continue;
        };
        let id = raw_handle
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        if id.is_empty() {
            continue;
        }
        let title = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                item.get("metadata")
                    .and_then(|m| m.get("dc.title"))
                    .and_then(|arr| arr.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|entry| entry.get("value"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_default();
        if title.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        out.push((id, title));
    }
    Ok(out)
}

/// Pull `(handle, title)` pairs out of a listing page. One handle wins per page.
pub fn parse_handles(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for caps in anchor().captures_iter(html) {
        let attrs = &caps["attrs"];
        let Some(href) = href().captures(attrs) else {
            continue;
        };
        let Some(found) = handle().captures(&href[1]) else {
            continue;
        };
        let id = found[1].to_string();
        let mut title = strip_tags(&caps["text"]);
        if title.is_empty() {
            if let Some(attr) = title_attr().captures(attrs) {
                title = strip_tags(&attr[1]);
            }
        }
        if title.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        out.push((id, title));
    }
    out
}

fn registry_acts(path: &Path) -> Result<BTreeMap<String, String>> {
    let value = crate::read_json(path).unwrap_or_else(|| serde_json::json!({}));
    let mut out = BTreeMap::new();
    if let Some(acts) = value.get("acts").and_then(|v| v.as_object()) {
        for (key, entry) in acts {
            let handle = key.rsplit(':').next().unwrap_or_default();
            if let Some(act_id) = entry.get("act_id").and_then(|v| v.as_str()) {
                if !act_id.is_empty() {
                    out.insert(handle.to_string(), act_id.to_string());
                }
            }
        }
    }
    Ok(out)
}

fn collect_for(
    ctx: &SyncContext,
    url: &str,
    fixture: &str,
    jurisdiction: &str,
    registry: &BTreeMap<String, String>,
) -> Result<(Vec<IndiaCodeFinding>, u16)> {
    let page = crate::fetch_page(ctx, url, fixture)?;
    let body = page.text;
    let status = page.status;
    let state = load_state(&ctx.paths.state)?;
    let mut out = Vec::new();

    let pairs = if body.trim_start().starts_with('{') {
        parse_dspace_items(&body)?
    } else {
        parse_handles(&body)
    };

    for (handle, title) in pairs {
        let canonical = registry.get(&handle);
        let previous = state.indiacode_handles.get(&handle);
        let status = match previous {
            Some(known) if known.title == title => continue,
            Some(_) => "modified",
            // A registry handle we have never seen carries no new information.
            None if canonical.is_some() => continue,
            None => "new",
        };
        let (act_id, id_source) = if let Some(id) = canonical {
            (id.clone(), "registry")
        } else if let Some(known) = previous {
            (known.act_id.clone(), "state")
        } else {
            (format!("ind-{jurisdiction}-{handle}"), "provisional")
        };
        out.push(IndiaCodeFinding {
            handle: handle.clone(),
            act_id,
            title,
            jurisdiction: jurisdiction.to_string(),
            url: format!("https://indiacode.gov.in/handle/123456789/{handle}"),
            status: status.to_string(),
            id_source: id_source.to_string(),
            seen_at: now(),
        });
    }
    Ok((out, status))
}

pub fn check(ctx: &SyncContext, report: &mut SyncReport) -> Result<String> {
    check_with_findings(ctx, report).map(|(detail, _)| detail)
}

pub(crate) fn check_with_findings(
    ctx: &SyncContext,
    report: &mut SyncReport,
) -> Result<(String, Vec<IndiaCodeFinding>)> {
    let registry = registry_acts(&ctx.paths.registry)?;
    let listings = [
        ("central", INDIA_CODE_CENTRAL_URL, "indiacode-central.html", "central"),
        ("bihar", INDIA_CODE_BIHAR_URL, "indiacode-bihar.html", "bihar"),
    ];
    let mut findings = Vec::new();
    let mut failures = 0;
    let mut statuses = Vec::new();
    // Polite: one request at a time, with a 15s timeout and 3 backoff retries in fetch_page.
    for (label, url, fixture, jurisdiction) in listings {
        match collect_for(ctx, url, fixture, jurisdiction, &registry) {
            Ok((mut found, status)) => {
                findings.append(&mut found);
                statuses.push(format!("{label} {status}"));
            }
            Err(error) => {
                failures += 1;
                report.warnings.push(Warning::new(
                    "indiacode",
                    format!("{label} listing failed: {error:#}"),
                    Some(url),
                ));
            }
        }
    }
    if failures > 0 {
        report.partial = true;
    }
    let written = if ctx.dry_run {
        None
    } else {
        write_findings(ctx, &findings, &local_date())?
    };
    let detail = format!(
        "{} new/modified handle(s) across {} listing(s) [{}]{}",
        findings.len(),
        listings.len().saturating_sub(failures),
        statuses.join(", "),
        written
            .map(|p| format!("; wrote {}", p.strip_prefix(&ctx.paths.root).unwrap_or(&p).display()))
            .unwrap_or_default()
    );
    Ok((detail, findings))
}

/// Merge into the dated file instead of clobbering an earlier run's findings.
fn write_findings(
    ctx: &SyncContext,
    findings: &[IndiaCodeFinding],
    date: &str,
) -> Result<Option<PathBuf>> {
    if findings.is_empty() {
        return Ok(None);
    }
    let path = ctx.paths.inbox.join(format!("indiacode-{date}.json"));
    let mut merged: BTreeMap<String, IndiaCodeFinding> = if path.exists() {
        let previous: Vec<IndiaCodeFinding> = serde_json::from_str(&fs::read_to_string(&path)?)?;
        previous
            .into_iter()
            .map(|entry| (entry.handle.clone(), entry))
            .collect()
    } else {
        BTreeMap::new()
    };
    for finding in findings {
        merged.insert(finding.handle.clone(), finding.clone());
    }
    let rows: Vec<IndiaCodeFinding> = merged.into_values().collect();
    write_json(&path, &rows)?;
    update_state(ctx, |state| {
        for finding in findings {
            state.indiacode_handles.insert(
                finding.handle.clone(),
                crate::HandleState {
                    title: finding.title.clone(),
                    act_id: finding.act_id.clone(),
                    jurisdiction: finding.jurisdiction.clone(),
                    observed_at: finding.seen_at.clone(),
                },
            );
        }
    })?;
    Ok(Some(path))
}
