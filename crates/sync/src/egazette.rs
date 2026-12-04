//! eGazette listing monitor for new Acts/Ordinances and commencement notifications.

use anyhow::Result;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::OnceLock;

use crate::{
    load_state, local_date, strip_tags, update_state, write_json,
    Context as SyncContext, SyncReport, Warning, EGAZETTE_RECENT_URL, EGAZETTE_SECTION_1_URL,
    EGAZETTE_SECTION_3_URL, EGAZETTE_SESSION_URL,
};

const EGAZETTE_BASE: &str = "https://egazette.gov.in";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    PartIiSection1,
    PartIiSection3,
}

impl Section {
    fn url(self) -> &'static str {
        match self {
            Self::PartIiSection1 => EGAZETTE_SECTION_1_URL,
            Self::PartIiSection3 => EGAZETTE_SECTION_3_URL,
        }
    }
    fn fixture(self) -> &'static str {
        match self {
            Self::PartIiSection1 => "egazette-section-1.html",
            Self::PartIiSection3 => "egazette-section-3.html",
        }
    }
    fn path(self) -> &'static str {
        match self {
            Self::PartIiSection1 => "WriteReadData/Recent_Gazette/rpt75r.aspx",
            Self::PartIiSection3 => "WriteReadData/Recent_Gazette/rpt80r.aspx",
        }
    }
}

/// eGazette redirects into an ASP.NET session path such as `/(S(abc123))/`.
pub fn session_path(final_url: &str) -> Option<String> {
    use std::sync::OnceLock;
    static SESSION: OnceLock<Regex> = OnceLock::new();
    let regex = SESSION.get_or_init(|| {
        Regex::new(r"/\(S\([^)]*\)\)/").expect("session path regex")
    });
    regex.find(final_url).map(|matched| matched.as_str().to_string())
}

/// Hidden ASP.NET view state, when the listing requires a form POST.
pub fn viewstate(html: &str) -> Option<String> {
    use std::sync::OnceLock;
    static FIELD: OnceLock<Regex> = OnceLock::new();
    let regex = FIELD.get_or_init(|| {
        Regex::new(r#"(?is)<input[^>]*name\s*=\s*["']__VIEWSTATE["'][^>]*value\s*=\s*["']([^"']*)["']"#)
            .expect("viewstate regex")
    });
    regex
        .captures(html)
        .map(|captures| captures[1].to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Category {
    #[serde(rename = "part_ii_section_1")]
    PartIiSection1,
    #[serde(rename = "commencement_notification")]
    Commencement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GazetteEntry {
    pub gazette_id: String,
    pub title: String,
    pub category: Category,
    pub publish_date: String,
    pub pdf_url: String,
    pub matched_act_id: Option<String>,
    pub source_page: String,
}

static ROW: OnceLock<Regex> = OnceLock::new();
static ID: OnceLock<Regex> = OnceLock::new();
static ANCHOR_TEXT: OnceLock<Regex> = OnceLock::new();
static LINK: OnceLock<Regex> = OnceLock::new();
static DATE: OnceLock<Regex> = OnceLock::new();
static NAMED_DATE: OnceLock<Regex> = OnceLock::new();
static SUBJECT_SPAN: OnceLock<Regex> = OnceLock::new();
static PART_SECTION_SPAN: OnceLock<Regex> = OnceLock::new();
static PUBLISH_DATE_SPAN: OnceLock<Regex> = OnceLock::new();
static COMMENCEMENT: OnceLock<Regex> = OnceLock::new();
static NON_ALNUM: OnceLock<Regex> = OnceLock::new();

fn row() -> &'static Regex {
    ROW.get_or_init(|| Regex::new(r"(?is)<tr\b[^>]*>(.*?)</tr>").expect("row regex"))
}
fn id() -> &'static Regex {
    ID.get_or_init(|| Regex::new(r"CG-DL-E-[0-9]{4,}-[0-9]+").expect("gazette id regex"))
}
fn anchor_text() -> &'static Regex {
    ANCHOR_TEXT.get_or_init(|| Regex::new(r"(?is)<a\b[^>]*>(.*?)</a>").expect("anchor regex"))
}
fn link() -> &'static Regex {
    LINK.get_or_init(|| {
        Regex::new(r#"(?is)href\s*=\s*["']([^"']+)["']"#).expect("link regex")
    })
}
fn date() -> &'static Regex {
    DATE.get_or_init(|| Regex::new(r"\b([0-9]{1,2})[-/]([0-9]{1,2})[-/]([0-9]{4})\b").expect("date regex"))
}
fn named_date() -> &'static Regex {
    NAMED_DATE.get_or_init(|| {
        Regex::new(r"(?i)\b([0-9]{1,2})[-/]([A-Za-z]{3})[-/]([0-9]{4})\b").expect("named date regex")
    })
}
fn subject_span() -> &'static Regex {
    SUBJECT_SPAN.get_or_init(|| {
        Regex::new(r#"(?is)<span[^>]*id\s*=\s*["']gvGazetteList_lbl_Subject_\d+["'][^>]*>(.*?)</span>"#)
            .expect("subject span regex")
    })
}
fn part_section_span() -> &'static Regex {
    PART_SECTION_SPAN.get_or_init(|| {
        Regex::new(r#"(?is)<span[^>]*id\s*=\s*["']gvGazetteList_lbl_PartSection_\d+["'][^>]*>(.*?)</span>"#)
            .expect("part section span regex")
    })
}
fn publish_date_span() -> &'static Regex {
    PUBLISH_DATE_SPAN.get_or_init(|| {
        Regex::new(r#"(?is)<span[^>]*id\s*=\s*["']gvGazetteList_lbl_PublishDate_\d+["'][^>]*>(.*?)</span>"#)
            .expect("publish date span regex")
    })
}
fn commencement() -> &'static Regex {
    COMMENCEMENT.get_or_init(|| {
        Regex::new(
            r"(?i)\bappoint\w*\b|\bcom\w*\s+into\s+force\b|in\s+exercise\s+of\s+the\s+powers\s+conferred\s+by\s+sub-?\s*section",
        )
        .expect("commencement regex")
    })
}
fn non_alnum() -> &'static Regex {
    NON_ALNUM.get_or_init(|| Regex::new(r"[^a-z0-9]+").expect("normalising regex"))
}

/// Section 3 items must match one of the three statutory commencement phrases.
pub fn is_commencement(text: &str) -> bool {
    commencement().is_match(text)
}

pub fn parse_listing(html: &str, section: Section) -> Vec<GazetteEntry> {
    let mut out = Vec::new();
    for caps in row().captures_iter(html) {
        let markup = &caps[1];
        let plain = strip_tags(markup);
        let Some(gazette_id) = id().find(&plain).map(|m| m.as_str().to_string()) else {
            continue;
        };
        let title = extract_title(markup, &plain, &gazette_id);
        if title.is_empty() {
            continue;
        }
        let category = match section {
            Section::PartIiSection1 => Category::PartIiSection1,
            Section::PartIiSection3 if is_commencement(&title) => Category::Commencement,
            Section::PartIiSection3 => continue,
        };
        out.push(GazetteEntry {
            gazette_id,
            title,
            category,
            publish_date: iso_date(&plain),
            pdf_url: pdf_url(markup),
            matched_act_id: None,
            source_page: section.url().to_string(),
        });
    }
    out
}

fn extract_title(markup: &str, plain: &str, gazette_id: &str) -> String {
    let mut best = String::new();
    for caps in anchor_text().captures_iter(markup) {
        let text = strip_tags(&caps[1]);
        if text.is_empty() || text.contains(gazette_id) || text.eq_ignore_ascii_case("pdf") {
            continue;
        }
        if text.len() > best.len() {
            best = text;
        }
    }
    if !best.is_empty() {
        return best;
    }
    let words: Vec<&str> = plain
        .split_whitespace()
        .filter(|word| !word.contains(gazette_id) && date().find(word).is_none())
        .collect();
    words.join(" ")
}

fn iso_date(plain: &str) -> String {
    if let Some(caps) = named_date().captures(plain) {
        let day: u32 = caps[1].parse().unwrap_or(0);
        let month = match caps[2].to_ascii_lowercase().as_str() {
            "jan" => 1,
            "feb" => 2,
            "mar" => 3,
            "apr" => 4,
            "may" => 5,
            "jun" => 6,
            "jul" => 7,
            "aug" => 8,
            "sep" => 9,
            "oct" => 10,
            "nov" => 11,
            "dec" => 12,
            _ => 0,
        };
        if month > 0 && day > 0 {
            return format!("{}-{month:02}-{day:02}", &caps[3]);
        }
    }
    let Some(caps) = date().captures(plain) else {
        return String::new();
    };
    let day: u32 = caps[1].parse().unwrap_or(0);
    let month: u32 = caps[2].parse().unwrap_or(0);
    format!("{}-{month:02}-{day:02}", &caps[3])
}

/// Parse the `gvGazetteList` table on `RecentUploads.aspx`.
pub fn parse_recent_uploads(html: &str) -> Vec<GazetteEntry> {
    let mut out = Vec::new();
    for caps in row().captures_iter(html) {
        let markup = &caps[1];
        let plain = strip_tags(markup);
        let Some(gazette_id) = id().find(&plain).map(|m| m.as_str().to_string()) else {
            continue;
        };
        let part_section = part_section_span()
            .captures(markup)
            .map(|c| strip_tags(&c[1]).to_ascii_lowercase())
            .unwrap_or_default();
        let title = subject_span()
            .captures(markup)
            .map(|c| strip_tags(&c[1]))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| extract_title(markup, &plain, &gazette_id));
        if title.is_empty() {
            continue;
        }
        let category = if part_section.contains("part ii") && part_section.contains("section 1") {
            Category::PartIiSection1
        } else if part_section.contains("part ii")
            && part_section.contains("section 3")
            && is_commencement(&title)
        {
            Category::Commencement
        } else {
            continue;
        };
        let publish_date = publish_date_span()
            .captures(markup)
            .map(|c| iso_date(&strip_tags(&c[1])))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| iso_date(&plain));
        out.push(GazetteEntry {
            gazette_id,
            title,
            category,
            publish_date,
            pdf_url: pdf_url(markup),
            matched_act_id: None,
            source_page: EGAZETTE_RECENT_URL.to_string(),
        });
    }
    out
}

fn pdf_url(markup: &str) -> String {
    let found = link().captures_iter(markup).find_map(|caps| {
        let href = caps[1].trim();
        if href.to_ascii_lowercase().contains(".pdf")
            || href.to_ascii_lowercase().contains("/writereaddata/")
        {
            Some(href.to_string())
        } else {
            None
        }
    });
    match found {
        Some(href) if href.starts_with("http") => href,
        Some(href) if href.starts_with('/') => format!("{EGAZETTE_BASE}{href}"),
        Some(href) => format!("{EGAZETTE_BASE}/{href}"),
        None => String::new(),
    }
}

/// Drop IDs already recorded in state or in an earlier dated inbox file.
pub fn dedupe(entries: Vec<GazetteEntry>, seen: &BTreeSet<String>) -> Vec<GazetteEntry> {
    let mut seen = seen.clone();
    entries
        .into_iter()
        .filter(|entry| seen.insert(entry.gazette_id.clone()))
        .collect()
}

fn normalised(text: &str) -> String {
    non_alnum()
        .replace_all(&text.to_lowercase(), " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug)]
struct Candidate {
    alias: String,
    act_id: String,
}

fn candidates(ctx: &SyncContext) -> Vec<Candidate> {
    let mut out = Vec::new();
    let aliases = crate::read_json(&ctx.paths.aliases).unwrap_or_else(|| serde_json::json!([]));
    if let Some(rows) = aliases.as_array() {
        for row in rows {
            if let (Some(alias), Some(act_id)) = (
                row.get("alias").and_then(|v| v.as_str()),
                row.get("act_id").and_then(|v| v.as_str()),
            ) {
                out.push(Candidate {
                    alias: alias.to_string(),
                    act_id: act_id.to_string(),
                });
            }
        }
    }

    let registry = crate::read_json(&ctx.paths.registry).unwrap_or_else(|| serde_json::json!({}));
    let mut raw_to_canonical = BTreeMap::new();
    if let Some(acts) = registry.get("acts").and_then(|v| v.as_object()) {
        for (key, entry) in acts {
            let Some(act_id) = entry.get("act_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if let Some(raw) = entry.get("raw_id").and_then(|v| v.as_str()) {
                raw_to_canonical.insert(raw.to_lowercase(), act_id.to_string());
            }
            if let Some(title) = entry.get("title").and_then(|v| v.as_str()) {
                out.push(Candidate {
                    alias: title.to_string(),
                    act_id: act_id.to_string(),
                });
            }
            let _ = key;
        }
    }

    if let Some(report) = crate::read_json(&ctx.paths.ingestion_report) {
        if let Some(rows) = report.get("malformed_rows").and_then(|v| v.as_array()) {
            for row in rows {
                let (Some(title), Some(raw_id)) = (
                    row.get("title").and_then(|v| v.as_str()),
                    row.get("act_id").and_then(|v| v.as_str()),
                ) else {
                    continue;
                };
                let act_id = raw_to_canonical
                    .get(&raw_id.to_lowercase())
                    .cloned()
                    .unwrap_or_else(|| raw_id.to_lowercase().replace('_', "-"));
                out.push(Candidate {
                    alias: title.to_string(),
                    act_id,
                });
            }
        }
    }
    out
}

pub fn resolve_act_id(title: &str, ctx: &SyncContext) -> Option<String> {
    let needle = normalised(title);
    let mut options = candidates(ctx);
    options.sort_by_key(|candidate| std::cmp::Reverse(candidate.alias.len()));
    options.into_iter().find_map(|candidate| {
        let alias = normalised(&candidate.alias);
        if !alias.is_empty() && needle.contains(&alias) {
            Some(candidate.act_id)
        } else {
            None
        }
    })
}

fn existing_ids(ctx: &SyncContext) -> BTreeSet<String> {
    let mut seen: BTreeSet<String> = load_state(&ctx.paths.state)
        .map(|state| state.egazette_seen.into_iter().collect())
        .unwrap_or_default();
    if let Ok(entries) = fs::read_dir(&ctx.paths.inbox) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("egazette-") || !name.ends_with(".json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else {
                continue;
            };
            if let Ok(rows) = serde_json::from_str::<Vec<GazetteEntry>>(&text) {
                seen.extend(rows.into_iter().map(|row| row.gazette_id));
            }
        }
    }
    seen
}

pub fn check(ctx: &SyncContext, report: &mut SyncReport) -> Result<String> {
    let mut entries = Vec::new();
    let mut failures = 0;
    let mut statuses = Vec::new();
    let mut listings_ok = 0usize;

    if ctx.fixture_dir.is_some() || ctx.egazette_html.is_some() {
        let sections = [Section::PartIiSection1, Section::PartIiSection3];
        // Bootstrap the cookie/session path before requesting any listing.
        let bootstrap = crate::fetch_page(ctx, EGAZETTE_SESSION_URL, "egazette-default.html");
        let (base, viewstate) = match bootstrap {
            Ok(page) => {
                statuses.push(format!("session {}", page.status));
                let session = session_path(&page.final_url).unwrap_or_default();
                (format!("{EGAZETTE_BASE}{session}/"), viewstate(&page.text))
            }
            Err(error) => {
                failures += 1;
                report.warnings.push(Warning::new(
                    "egazette",
                    format!("session bootstrap failed: {error:#}"),
                    Some(EGAZETTE_SESSION_URL),
                ));
                (format!("{EGAZETTE_BASE}/"), None)
            }
        };

        for section in sections {
            let url = format!("{base}{}", section.path());
            let fetched = match &viewstate {
                Some(value) => crate::fetch_form(
                    ctx,
                    &url,
                    section.fixture(),
                    &[("__VIEWSTATE", value.as_str()), ("__EVENTTARGET", "")],
                )
                .or_else(|_| crate::fetch_page(ctx, &url, section.fixture())),
                None => crate::fetch_page(ctx, &url, section.fixture()),
            };
            match fetched {
                Ok(page) => {
                    listings_ok += 1;
                    statuses.push(format!("{:?} {}", section, page.status));
                    let mut found = parse_listing(&page.text, section);
                    for entry in &mut found {
                        entry.source_page = url.clone();
                    }
                    entries.extend(found);
                }
                Err(error) => {
                    failures += 1;
                    report.warnings.push(Warning::new(
                        "egazette",
                        format!("listing failed: {error:#}"),
                        Some(&url),
                    ));
                }
            }
        }
    } else {
        // Live eGazette: share one HTTP client so ASP.NET_SessionId persists and send Referer.
        let http = crate::gov_client(ctx.timeout)?;
        match crate::fetch_page_with(ctx, &http, EGAZETTE_SESSION_URL, "egazette-default.html", None) {
            Ok(page) if !page.final_url.to_ascii_lowercase().contains("error.aspx") => {
                statuses.push(format!("session {}", page.status));
            }
            Ok(page) => {
                failures += 1;
                report.warnings.push(Warning::new(
                    "egazette",
                    format!("session bootstrap redirected to {}", page.final_url),
                    Some(EGAZETTE_SESSION_URL),
                ));
            }
            Err(error) => {
                failures += 1;
                report.warnings.push(Warning::new(
                    "egazette",
                    format!("session bootstrap failed: {error:#}"),
                    Some(EGAZETTE_SESSION_URL),
                ));
            }
        }

        match crate::fetch_page_with(
            ctx,
            &http,
            EGAZETTE_RECENT_URL,
            "egazette-recent.html",
            Some(EGAZETTE_SESSION_URL),
        ) {
            Ok(page) if !page.final_url.to_ascii_lowercase().contains("error.aspx") => {
                listings_ok += 1;
                statuses.push(format!("recent {}", page.status));
                entries.extend(parse_recent_uploads(&page.text));
            }
            Ok(page) => {
                failures += 1;
                report.warnings.push(Warning::new(
                    "egazette",
                    format!("listing redirected to {}", page.final_url),
                    Some(EGAZETTE_RECENT_URL),
                ));
            }
            Err(error) => {
                failures += 1;
                report.warnings.push(Warning::new(
                    "egazette",
                    format!("listing failed: {error:#}"),
                    Some(EGAZETTE_RECENT_URL),
                ));
            }
        }
    }
    if failures > 0 {
        report.partial = true;
    }
    for entry in &mut entries {
        entry.matched_act_id = resolve_act_id(&entry.title, ctx);
    }
    let fresh = dedupe(entries, &existing_ids(ctx));
    let date = local_date();
    if !ctx.dry_run && !fresh.is_empty() {
        write_entries(ctx, &fresh, &date)?;
        let ids: BTreeSet<String> = fresh.iter().map(|entry| entry.gazette_id.clone()).collect();
        update_state(ctx, |state| {
            state.egazette_seen.extend(ids);
            state.egazette_seen.sort();
            state.egazette_seen.dedup();
        })?;
    }
    if !ctx.dry_run {
        write_summary(ctx, &fresh, report, &date)?;
    }
    Ok(format!(
        "{} new gazette item(s) from {} listing(s) [{}]",
        fresh.len(),
        listings_ok,
        statuses.join(", ")
    ))
}

fn write_entries(ctx: &SyncContext, fresh: &[GazetteEntry], date: &str) -> Result<()> {
    let path = ctx.paths.inbox.join(format!("egazette-{date}.json"));
    let mut merged: BTreeMap<String, GazetteEntry> = if path.exists() {
        let rows: Vec<GazetteEntry> = serde_json::from_str(&fs::read_to_string(&path)?)?;
        rows.into_iter()
            .map(|entry| (entry.gazette_id.clone(), entry))
            .collect()
    } else {
        BTreeMap::new()
    };
    for entry in fresh {
        merged.insert(entry.gazette_id.clone(), entry.clone());
    }
    let rows: Vec<GazetteEntry> = merged.into_values().collect();
    write_json(&path, &rows)
}

fn write_summary(ctx: &SyncContext, fresh: &[GazetteEntry], report: &SyncReport, date: &str) -> Result<()> {
    let mut md = format!("# BharatLaw source sync — {date}\n\n## eGazette\n\n");
    if fresh.is_empty() {
        md.push_str("No new gazette items.\n");
    } else {
        md.push_str(&format!("{} new item(s):\n\n", fresh.len()));
        for entry in fresh {
            let category = match entry.category {
                Category::PartIiSection1 => "Act/Ordinance/Regulation",
                Category::Commencement => "Commencement notification",
            };
            let act = entry
                .matched_act_id
                .as_deref()
                .map(|id| format!("`{id}`"))
                .unwrap_or_else(|| "unresolved".to_string());
            md.push_str(&format!(
                "- **{category}** — {} — [PDF]({}) — `{}` — published {} — act: {act}\n",
                entry.title, entry.pdf_url, entry.gazette_id,
                if entry.publish_date.is_empty() { "n/a" } else { &entry.publish_date }
            ));
        }
    }
    if report.warnings.is_empty() {
        md.push_str("\nNo source warnings.\n");
    } else {
        md.push_str("\n## Warnings\n\n");
        for warning in &report.warnings {
            md.push_str(&format!("- `{}`: {}\n", warning.source, warning.message));
        }
    }
    let path = ctx.paths.inbox.join("LATEST_SUMMARY.md");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, md)?;
    Ok(())
}
