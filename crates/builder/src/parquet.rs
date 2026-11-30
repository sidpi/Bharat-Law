//! Real Central Acts ingestion from vaquill/open-india-law Parquet.
//! Column names are taken from the file schema, never guessed.

use anyhow::{Context, Result};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::record::RowAccessor;
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::fs::File;
use std::path::Path;

use crate::types::{Chapter, RevisionSeed, SectionSeed, Seed};

#[derive(Debug, Serialize)]
pub struct IngestReport {
    pub source: String,
    pub jurisdiction: String,
    pub schema_columns: Vec<String>,
    pub total_rows: usize,
    pub total_acts_ingested: usize,
    pub total_sections: usize,
    pub malformed_rows: Vec<serde_json::Value>,
    pub skipped_overlay_acts: Vec<String>,
}

pub const SOURCE: &str = "vaquill/open-india-law (CC BY 4.0) via India Code";

/// Committed path registry: once an Act has a path, later runs never rename it.
#[derive(Debug, Default)]
pub struct Registry {
    pub entries: BTreeMap<String, serde_json::Value>,
    pub locked: usize,
}

pub fn source_key(raw_id: &str, source_url: &str) -> String {
    if let Some(pos) = source_url.find("/handle/") {
        let tail = &source_url[pos + "/handle/".len()..];
        // India Code handles are /handle/123456789/<act-id>?view_type=browse
        let clean = tail
            .split(['?', '#'])
            .next()
            .unwrap_or(tail)
            .trim_end_matches('/');
        let handle = clean
            .split('/')
            .filter(|part| !part.is_empty())
            .last()
            .unwrap_or("");
        if !handle.is_empty() && handle != "123456789" {
            return format!("indiacode:{handle}");
        }
    }
    format!("source:{}", raw_id.to_lowercase())
}

impl Registry {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let value: serde_json::Value = serde_json::from_str(&fs::read_to_string(path)?)?;
        let mut entries = BTreeMap::new();
        if let Some(map) = value.get("acts").and_then(|v| v.as_object()) {
            for (key, entry) in map {
                entries.insert(key.clone(), entry.clone());
            }
        }
        Ok(Self { entries, locked: 0 })
    }

    pub fn path_for(&mut self, key: &str, computed: &str) -> String {
        if let Some(path) = self
            .entries
            .get(key)
            .and_then(|entry| entry.get("path"))
            .and_then(|v| v.as_str())
        {
            self.locked += 1;
            return path.to_string();
        }
        computed.to_string()
    }

    pub fn insert(
        &mut self,
        key: &str,
        raw_id: &str,
        act_id: &str,
        path: &str,
        year: i64,
        number: &str,
    ) {
        self.entries.insert(
            key.to_string(),
            json!({
                "raw_id": raw_id,
                "act_id": act_id,
                "path": path,
                "year": year,
                "act_number": number,
            }),
        );
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = json!({
            "version": 1,
            "source": SOURCE,
            "acts": self.entries,
        });
        fs::write(path, format!("{}\n", serde_json::to_string_pretty(&body)?))?;
        Ok(())
    }
}

pub fn canonical_id(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("IND_state_") {
        format!("ind-bihar-{}", rest.to_lowercase())
    } else {
        raw.to_lowercase().replace('_', "-")
    }
}

fn jurisdiction_label(jurisdiction: &str) -> &'static str {
    if jurisdiction == "br" {
        "Bihar"
    } else {
        "Central"
    }
}

fn state_handle(raw_id: &str) -> String {
    raw_id
        .strip_prefix("IND_state_")
        .unwrap_or(raw_id)
        .to_lowercase()
}

/// Prints the discovered Arrow schema and four sample rows. Called by `builder --inspect`.
pub fn inspect(path: &Path) -> Result<()> {
    let arrow = ParquetRecordBatchReaderBuilder::try_new(File::open(path)?)
        .with_context(|| format!("opening {}", path.display()))?;
    println!("Discovered Arrow schema:");
    for field in arrow.schema().fields() {
        println!("  {}: {:?}", field.name(), field.data_type());
    }
    let reader = SerializedFileReader::new(File::open(path)?)?;
    println!("Rows: {}", reader.metadata().file_metadata().num_rows());
    for (i, row) in reader.get_row_iter(None)?.take(4).enumerate() {
        println!("SAMPLE {i}: {:?}", row?);
    }
    Ok(())
}

fn normalize_title(title: &str) -> Vec<String> {
    title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .filter(|word| *word != "the" && word.len() > 1)
        .map(str::to_string)
        .collect()
}

/// An overlay (curated seed act) replaces the baseline row of the same Act.
pub fn matches_overlay(seed_title: &str, seed_enacted: &str, title: &str, year: i64) -> bool {
    let seed_year = seed_enacted
        .chars()
        .take(4)
        .collect::<String>()
        .parse::<i64>()
        .unwrap_or(0);
    if seed_year != year {
        return false;
    }
    let seed_words = normalize_title(seed_title);
    let row_words = normalize_title(title);
    seed_words.iter().all(|word| row_words.contains(word))
}

fn natural_key(num: &str) -> (u64, String) {
    let digits: String = num.chars().take_while(|c| c.is_ascii_digit()).collect();
    (
        digits.parse().unwrap_or(u64::MAX),
        format!("{:010}{}", digits.len(), num.to_lowercase()),
    )
}

fn clean_body(text: &str, num: &str) -> String {
    let mut lines = text.lines().peekable();
    if lines.peek().is_some_and(|line| line.starts_with("Act: ")) {
        lines.next(); // provenance preamble injected by the dataset
    }
    let rest: Vec<&str> = lines.collect();
    let marker = format!("{num}.");
    let start = rest.iter().position(|line| {
        let trimmed = line.trim_start();
        (trimmed.starts_with("> ") && trimmed[2..].starts_with(&marker))
            || (trimmed.starts_with("**") && trimmed[2..].starts_with(&marker))
            || (trimmed.starts_with(&marker) && !trimmed.starts_with("Section "))
    });
    let chosen = match start {
        Some(i) => &rest[i..],
        None => &rest[..],
    };
    chosen
        .iter()
        .filter(|line| {
            let trimmed = line.trim_start();
            !(trimmed.starts_with("Section ") || trimmed.starts_with("Chapter "))
        })
        .copied()
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

fn heading_from_text(text: &str, num: &str, section_title: &str, act_title: &str) -> String {
    let key = format!("Section {num}:");
    let found = text
        .lines()
        .find(|line| line.trim_start().starts_with(&key))
        .and_then(|line| line.split_once(&key).map(|(_, tail)| tail))
        .map(|tail| tail.trim().trim_end_matches('*').trim().to_string())
        .unwrap_or_default();
    let candidate = if found.is_empty() || found == act_title {
        if section_title.is_empty() || section_title == act_title {
            String::new()
        } else {
            section_title.to_string()
        }
    } else {
        found
    };
    if candidate.is_empty() {
        format!("Section {num}")
    } else {
        candidate.trim_end_matches('.').to_string()
    }
}

/// Locates `Act No. N of YYYY` / `N of YYYY` in the dataset header or title.
/// Returns the header's canonical year and number; the caller falls back to a
/// slug only when no plausible pair exists.
fn act_number(text: &str, title: &str, metadata_year: i64) -> Option<(i64, String)> {
    let haystack = format!(
        "{} {}",
        text.lines().take(2).collect::<Vec<_>>().join(" "),
        title
    );
    let tokens: Vec<String> = haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect();
    let mut candidates = Vec::new();
    for i in 0..tokens.len().saturating_sub(2) {
        if tokens[i].chars().all(|c| c.is_ascii_digit())
            && tokens[i + 1].eq_ignore_ascii_case("of")
            && tokens[i + 2].chars().all(|c| c.is_ascii_digit())
        {
            let token_year = tokens[i + 2].parse::<i64>().unwrap_or(0);
            if (1000..=2100).contains(&token_year) {
                candidates.push((token_year, tokens[i].clone()));
            }
        }
    }
    candidates
        .iter()
        .find(|(year, _)| *year == metadata_year)
        .cloned()
        .or_else(|| candidates.first().cloned())
}

struct RawAct {
    raw_id: String,
    title: String,
    header: String,
    year: i64,
    status: String,
    source_url: String,
    source_publisher: String,
    sections: BTreeMap<String, (String, String, String)>, // section number -> (num, heading, body)
}

pub fn load(
    path: &Path,
    aliases_path: Option<&Path>,
    overlay_keys: &[(String, String)],
    registry: &mut Registry,
    jurisdiction: &str,
    used_ids: &mut std::collections::HashSet<String>,
) -> Result<(Vec<Seed>, IngestReport)> {
    let arrow = ParquetRecordBatchReaderBuilder::try_new(File::open(path)?)
        .with_context(|| format!("opening {}", path.display()))?;
    let schema_columns: Vec<String> = arrow
        .schema()
        .fields()
        .iter()
        .map(|f| f.name().clone())
        .collect();

    let reader = SerializedFileReader::new(File::open(path)?)?;
    let columns = reader.metadata().file_metadata().schema_descr().columns();
    let idx = |name: &str| {
        columns
            .iter()
            .position(|c| c.path().string() == name)
            .unwrap_or_else(|| panic!("missing column {name}"))
    };
    let (id_i, title_i, section_i, section_title_i, text_i) = (
        idx("act_id"),
        idx("title"),
        idx("section_number"),
        idx("section_title"),
        idx("text"),
    );
    let (status_i, in_force_i, year_i, source_i, publisher_i) = (
        idx("act_status"),
        idx("in_force"),
        idx("year"),
        idx("source_url"),
        idx("source_publisher"),
    );

    let mut aliases: HashMap<String, Vec<String>> = HashMap::new();
    if let Some(path) = aliases_path {
        if path.exists() {
            let text = std::fs::read_to_string(path)?;
            let rows: Vec<serde_json::Value> = serde_json::from_str(&text)?;
            for row in rows {
                if let (Some(alias), Some(act_id)) = (
                    row.get("alias").and_then(|v| v.as_str()),
                    row.get("act_id").and_then(|v| v.as_str()),
                ) {
                    aliases
                        .entry(act_id.to_string())
                        .or_default()
                        .push(alias.to_string());
                }
            }
        }
    }

    let mut acts: BTreeMap<String, RawAct> = BTreeMap::new();
    let mut total_rows = 0usize;
    for row in reader.get_row_iter(None)? {
        let row = row?;
        total_rows += 1;
        let raw_id = row.get_string(id_i)?.clone();
        let title = row.get_string(title_i)?.clone();
        let section_num = row.get_string(section_i)?.trim().to_string();
        let year = row.get_double(year_i).unwrap_or(0.0) as i64;
        let year = if (1000..=2100).contains(&year) {
            year
        } else {
            2000
        };
        let entry = acts.entry(raw_id.clone()).or_insert_with(|| RawAct {
            raw_id: raw_id.clone(),
            title: title.clone(),
            header: String::new(),
            year,
            status: {
                let declared = row.get_string(status_i).unwrap_or(&String::new()).clone();
                let repealed = raw_id.starts_with("IND_REP_")
                    || declared.to_lowercase().contains("rep")
                    || row.get_bool(in_force_i).unwrap_or(true) == false;
                if repealed { "repealed" } else { "in_force" }.to_string()
            },
            source_url: row.get_string(source_i).cloned().unwrap_or_default(),
            source_publisher: row.get_string(publisher_i).cloned().unwrap_or_default(),
            sections: BTreeMap::new(),
        });
        if section_num.is_empty() {
            continue;
        }
        let section_title = row.get_string(section_title_i).cloned().unwrap_or_default();
        let text = row.get_string(text_i)?.clone();
        if entry.header.is_empty() {
            entry.header = text.lines().take(2).collect::<Vec<_>>().join(" ");
        }
        let body = clean_body(&text, &section_num);
        let heading = heading_from_text(&text, &section_num, &section_title, &entry.title);
        let section = (section_num.clone(), heading, body);
        // The dataset may repeat a section across chunks; keep the longest text
        // so section anchors stay unique within an Act.
        if entry
            .sections
            .get(&section_num)
            .is_none_or(|(_, _, previous)| previous.len() < section.2.len())
        {
            entry.sections.insert(section_num, section);
        }
    }

    let mut seeds = Vec::new();
    let mut malformed = Vec::new();
    let mut skipped = Vec::new();
    let mut used_paths: HashSet<String> = HashSet::new();
    let mut total_sections = 0usize;

    for (_, act) in acts {
        if overlay_keys
            .iter()
            .any(|(title, enacted)| matches_overlay(title, enacted, &act.title, act.year))
        {
            skipped.push(act.raw_id.clone());
            continue;
        }
        let canonical = act_number(&act.header, &act.title, act.year);
        let (year, number) = match canonical {
            Some((year, number)) => (year, number),
            None => (act.year, String::new()),
        };
        let normalised = number
            .trim_start_matches('0')
            .parse::<u64>()
            .map(|n| n.to_string())
            .unwrap_or_else(|_| number.clone());
        let (act_id, mut path) = if jurisdiction == "br" {
            let handle = state_handle(&act.raw_id);
            if normalised.is_empty() {
                let id = format!("br-{year}-{handle}");
                malformed.push(json!({
                    "act_id": act.raw_id,
                    "title": act.title,
                    "header": act.header.chars().take(300).collect::<String>(),
                    "source_url": act.source_url,
                    "reason": "missing or malformed act number; deterministic slug used",
                    "path": format!("laws/states/br/slug/{id}.md"),
                }));
                used_ids.insert(id.clone());
                (id.clone(), format!("laws/states/br/slug/{id}.md"))
            } else {
                let base = format!("br-{year}-{normalised}");
                let id = if used_ids.insert(base.clone()) {
                    base
                } else {
                    format!("{base}-{handle}")
                };
                used_ids.insert(id.clone());
                (id, format!("laws/states/br/{year}/{normalised}.md"))
            }
        } else if normalised.is_empty() {
            let id = canonical_id(&act.raw_id);
            malformed.push(json!({
                "act_id": act.raw_id,
                "title": act.title,
                "header": act.header.chars().take(300).collect::<String>(),
                "source_url": act.source_url,
                "reason": "missing or malformed act number; deterministic slug used",
                "path": format!("laws/central/{year}/{id}.md"),
            }));
            used_ids.insert(id.clone());
            (id.clone(), format!("laws/central/{year}/{id}.md"))
        } else {
            let id = canonical_id(&act.raw_id);
            used_ids.insert(id.clone());
            (id, format!("laws/central/{year}/{normalised}.md"))
        };
        if !used_paths.insert(path.clone()) {
            malformed.push(json!({
                "act_id": act.raw_id,
                "title": act.title,
                "header": act.header.chars().take(300).collect::<String>(),
                "source_url": act.source_url,
                "reason": "act number collides with another Act; deterministic slug used",
                "path": if jurisdiction == "br" {
                    format!("laws/states/br/slug/{act_id}.md")
                } else {
                    format!("laws/central/{year}/{act_id}.md")
                },
            }));
            path = if jurisdiction == "br" {
                format!("laws/states/br/slug/{act_id}.md")
            } else {
                format!("laws/central/{year}/{act_id}.md")
            };
            used_paths.insert(path.clone());
        }
        let key = source_key(&act.raw_id, &act.source_url);
        let locked = registry.path_for(&key, &path);
        if locked != path {
            path = locked;
            used_paths.insert(path.clone());
        }
        registry.insert(
            &key,
            &act.raw_id,
            &act_id,
            &path,
            year,
            if number.is_empty() { "" } else { &number },
        );
        let mut chapters: BTreeMap<String, Vec<SectionSeed>> = BTreeMap::new();
        for (num, heading, body) in act.sections.into_values() {
            // The dataset's chapter column is unstable; group by the section's
            // natural number band to keep the Markdown deterministic and readable.
            let band = natural_key(&num).0 / 10;
            let chapter = if band == 0 {
                "PRELIMINARY".to_string()
            } else {
                format!("PART {band}")
            };
            chapters.entry(chapter).or_default().push(SectionSeed {
                number: num,
                kind: "Section".to_string(),
                heading,
                body,
                footnotes: Vec::new(),
                heading_hi: String::new(),
                body_hi: String::new(),
            });
        }
        let chapter_list: Vec<Chapter> = chapters
            .into_iter()
            .map(|(title, mut sections)| {
                sections.sort_by(|a, b| natural_key(&a.number).cmp(&natural_key(&b.number)));
                total_sections += sections.len();
                Chapter { title, sections }
            })
            .collect();
        let mut act_aliases = aliases.get(&act_id).cloned().unwrap_or_default();
        act_aliases.sort();
        act_aliases.dedup();

        seeds.push(Seed {
            act_id,
            path,
            title: act.title.clone(),
            short_title: act.title.clone(),
            aliases: act_aliases,
            enacted: format!("{}-01-01", year),
            gazette_ref: String::new(),
            source_url: act.source_url,
            source_publisher: act.source_publisher,
            coverage_scope: Vec::new(),
            coverage_note: String::new(),
            jurisdiction: jurisdiction.to_string(),
            jurisdiction_label: jurisdiction_label(jurisdiction).to_string(),
            has_text: !chapter_list.is_empty(),
            title_hi: String::new(),
            short_title_hi: String::new(),
            hi_source: "none".to_string(),
            revisions: vec![RevisionSeed {
                id: format!("import-{}", act.raw_id),
                date: format!("{}-01-02", year),
                message: format!("Imported {} from vaquill/open-india-law", act.title),
                amending_act: String::new(),
                enforced: String::new(),
                gazette_ref: String::new(),
                bill_url: String::new(),
                branch: "main".to_string(),
                status: act.status.clone(),
                delete_path: false,
                amending_act_hi: String::new(),
                summary_hi: String::new(),
                chapters: chapter_list,
            }],
        });
    }
    seeds.sort_by(|a, b| a.path.cmp(&b.path));

    let report = IngestReport {
        source: SOURCE.to_string(),
        jurisdiction: jurisdiction.to_string(),
        schema_columns,
        total_rows,
        total_acts_ingested: seeds.len(),
        total_sections,
        malformed_rows: malformed,
        skipped_overlay_acts: skipped,
    };
    Ok((seeds, report))
}
