//! Declarative, patch-based replay of the Constitution of India.
//! Base text + typed amendments -> deterministic snapshots for git fast-import.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::types::{Chapter, RevisionSeed, SectionSeed, Seed};

#[derive(Debug, Clone, Deserialize)]
pub struct Article {
    pub number: String,
    pub heading: String,
    pub body_md: String,
    #[serde(default)]
    pub heading_hi: String,
    #[serde(default)]
    pub body_md_hi: String,
}

#[derive(Debug, Deserialize)]
pub struct BaseDocument {
    pub act_id: String,
    pub path: String,
    pub title: String,
    pub short_title: String,
    pub enacted: String,
    pub enforced: String,
    pub gazette_ref: String,
    pub source_url: String,
    #[serde(default)]
    pub coverage_scope: Vec<String>,
    #[serde(default)]
    pub coverage_note: String,
    #[serde(default)]
    pub base_date: String,
    #[serde(default)]
    pub title_hi: String,
    #[serde(default)]
    pub short_title_hi: String,
    pub articles: Vec<Article>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    ReplaceText {
        target_article: String,
        find: String,
        replace: String,
    },
    InsertArticle {
        after_article: String,
        article_num: String,
        heading: String,
        body_md: String,
    },
    ReplaceArticle {
        article_num: String,
        heading: String,
        body_md: String,
    },
    OmitArticle {
        article_num: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct Commencement {
    pub enforced: String,
    #[serde(default)]
    pub gazette_ref: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub summary_hi: String,
    #[serde(default)]
    pub operations: Vec<Operation>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Amendment {
    pub amendment_number: u32,
    pub amending_act: String,
    #[serde(default)]
    pub amending_act_hi: String,
    #[serde(default)]
    pub summary_hi: String,
    pub enacted: String,
    pub enforced: String,
    #[serde(default)]
    pub gazette_ref: String,
    #[serde(default)]
    pub bill_url: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub operations: Vec<Operation>,
    #[serde(default)]
    pub commencements: Vec<Commencement>,
}

#[derive(Debug, Deserialize, Serialize)]
struct ExpectedArticle {
    heading: String,
    body_sha256: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct ExpectedDocument {
    commit_count: usize,
    articles: BTreeMap<String, ExpectedArticle>,
    #[serde(default)]
    omitted: Vec<String>,
}

fn article_key(number: &str) -> (u64, String) {
    let digits: String = number.chars().take_while(|c| c.is_ascii_digit()).collect();
    (
        digits.parse().unwrap_or(u64::MAX),
        format!("{:010}{}", digits.len(), number.to_lowercase()),
    )
}

fn find_article(articles: &[Article], number: &str) -> Option<usize> {
    articles
        .iter()
        .position(|article| article.number.eq_ignore_ascii_case(number))
}

/// Apply typed operations strictly; any mismatch fails the whole build.
pub fn apply_operations(
    articles: &mut Vec<Article>,
    operations: &[Operation],
) -> Result<BTreeSet<String>> {
    let mut touched = BTreeSet::new();
    for operation in operations {
        match operation {
            Operation::ReplaceText {
                target_article,
                find,
                replace,
            } => {
                let index = find_article(articles, target_article)
                    .with_context(|| format!("replace_text target '{target_article}' not found"))?;
                let occurrences = articles[index].body_md.matches(find).count();
                if occurrences != 1 {
                    bail!(
                        "replace_text in '{target_article}' expected exactly one match, found {occurrences}: {find:?}"
                    );
                }
                articles[index].body_md = articles[index].body_md.replacen(find, replace, 1);
                touched.insert(articles[index].number.clone());
            }
            Operation::InsertArticle {
                after_article,
                article_num,
                heading,
                body_md,
            } => {
                if find_article(articles, article_num).is_some() {
                    bail!("insert_article: '{article_num}' already exists");
                }
                let index = find_article(articles, after_article).with_context(|| {
                    format!("insert_article anchor '{after_article}' not found")
                })?;
                articles.insert(
                    index + 1,
                    Article {
                        number: article_num.clone(),
                        heading: heading.clone(),
                        body_md: body_md.clone(),
                        heading_hi: String::new(),
                        body_md_hi: String::new(),
                    },
                );
                touched.insert(article_num.clone());
            }
            Operation::ReplaceArticle {
                article_num,
                heading,
                body_md,
            } => {
                let index = find_article(articles, article_num)
                    .with_context(|| format!("replace_article '{article_num}' not found"))?;
                articles[index].heading = heading.clone();
                articles[index].body_md = body_md.clone();
                articles[index].heading_hi.clear();
                articles[index].body_md_hi.clear();
                touched.insert(article_num.clone());
            }
            Operation::OmitArticle { article_num } => {
                let index = find_article(articles, article_num)
                    .with_context(|| format!("omit_article '{article_num}' not found"))?;
                articles.remove(index);
                touched.insert(article_num.clone());
            }
        }
    }
    Ok(touched)
}

pub fn chronological(mut amendments: Vec<Amendment>) -> Vec<Amendment> {
    amendments
        .sort_by(|a, b| (&a.enforced, a.amendment_number).cmp(&(&b.enforced, b.amendment_number)));
    amendments
}

fn snapshot(
    articles: &[Article],
    id: String,
    date: String,
    message: String,
    amending_act: String,
    enforced: String,
    gazette_ref: String,
    bill_url: String,
    branch: String,
    amending_act_hi: String,
    summary_hi: String,
) -> RevisionSeed {
    let mut sorted: Vec<Article> = articles.to_vec();
    sorted.sort_by(|a, b| article_key(&a.number).cmp(&article_key(&b.number)));
    let sections = sorted
        .into_iter()
        .map(|article| SectionSeed {
            number: article.number,
            kind: "Article".to_string(),
            heading: article.heading,
            body: article.body_md,
            footnotes: Vec::new(),
            heading_hi: article.heading_hi,
            body_hi: article.body_md_hi,
        })
        .collect();
    RevisionSeed {
        id,
        date,
        message,
        amending_act,
        enforced,
        gazette_ref,
        bill_url,
        branch,
        status: "in_force".to_string(),
        delete_path: false,
        amending_act_hi,
        summary_hi,
        chapters: vec![Chapter {
            title: "RECONSTRUCTED CONSTITUTIONAL TEXT — COVERED ARTICLES".to_string(),
            sections,
        }],
    }
}

fn hashed(article: &Article) -> ExpectedArticle {
    let normalized = format!("{}\n{}", article.heading.trim(), article.body_md.trim());
    ExpectedArticle {
        heading: article.heading.clone(),
        body_sha256: format!("{:x}", Sha256::digest(normalized.as_bytes())),
    }
}

/// Replay base + patches into one Seed whose revisions are the commit sequence.
pub fn replay(
    base_path: &Path,
    amendments_dir: &Path,
    expected_path: &Path,
    write_expected: bool,
) -> Result<Seed> {
    let text = fs::read_to_string(base_path)
        .with_context(|| format!("reading {}", base_path.display()))?;
    let base: BaseDocument =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", base_path.display()))?;

    let mut amendments = Vec::new();
    for entry in fs::read_dir(amendments_dir)
        .with_context(|| format!("reading {}", amendments_dir.display()))?
    {
        let path = entry?.path();
        if path.extension().and_then(|v| v.to_str()) != Some("json") {
            continue;
        }
        let value: Amendment = serde_json::from_str(&fs::read_to_string(&path)?)
            .with_context(|| format!("parsing {}", path.display()))?;
        amendments.push(value);
    }
    let amendments = chronological(amendments);
    for pair in amendments.windows(2) {
        if pair[0].enforced > pair[1].enforced {
            bail!("amendment patches are not in chronological order");
        }
    }

    let mut articles = base.articles.clone();
    let mut revisions = vec![snapshot(
        &articles,
        "base-1950".to_string(),
        base.base_date.clone(),
        "Enactment of the Constitution of India — original text as on 26 January 1950".to_string(),
        String::new(),
        base.enforced.clone(),
        base.gazette_ref.clone(),
        String::new(),
        "main".to_string(),
        String::new(),
        String::new(),
    )];
    let mut touched_articles = apply_operations(&mut articles, &[])?;
    let mut omitted_articles: BTreeSet<String> = BTreeSet::new();

    for amendment in &amendments {
        let branch = if amendment.branch.is_empty() {
            "main".to_string()
        } else {
            amendment.branch.clone()
        };
        let mut groups: Vec<(&str, &str, &str, &str, &[Operation])> = vec![(
            &amendment.enforced,
            &amendment.gazette_ref,
            &amendment.summary,
            &amendment.summary_hi,
            &amendment.operations,
        )];
        for commencement in &amendment.commencements {
            groups.push((
                &commencement.enforced,
                &commencement.gazette_ref,
                &commencement.summary,
                &commencement.summary_hi,
                &commencement.operations,
            ));
        }
        groups.sort_by(|a, b| a.0.cmp(b.0));
        for (index, (enforced, gazette, summary, summary_hi, operations)) in
            groups.into_iter().enumerate()
        {
            for operation in operations {
                if let Operation::OmitArticle { article_num } = operation {
                    omitted_articles.insert(article_num.clone());
                }
            }
            let changed = apply_operations(&mut articles, operations).with_context(|| {
                format!(
                    "amendment {} ({})",
                    amendment.amendment_number, amendment.amending_act
                )
            })?;
            touched_articles.extend(changed);
            let id = if index == 0 {
                format!("amendment-{:03}-{}", amendment.amendment_number, enforced)
            } else {
                format!(
                    "amendment-{:03}-{}-{}",
                    amendment.amendment_number, enforced, index
                )
            };
            let message = if summary.is_empty() {
                amendment.amending_act.clone()
            } else {
                format!(
                    "{} (assented {}) — {}",
                    amendment.amending_act, amendment.enacted, summary
                )
            };
            revisions.push(snapshot(
                &articles,
                id,
                enforced.to_string(),
                message,
                amendment.amending_act.clone(),
                enforced.to_string(),
                gazette.to_string(),
                amendment.bill_url.clone(),
                branch.clone(),
                amendment.amending_act_hi.clone(),
                summary_hi.to_string(),
            ));
        }
    }

    // Head-text verification: every patched article must match an exact
    // heading + SHA-256 of its normalized body. No silent drift is allowed.
    let mut expected_articles = BTreeMap::new();
    for article in &articles {
        expected_articles.insert(article.number.clone(), hashed(article));
    }
    for number in &omitted_articles {
        touched_articles.remove(number);
    }
    let expected = ExpectedDocument {
        commit_count: revisions.len(),
        articles: expected_articles,
        omitted: omitted_articles.iter().cloned().collect(),
    };
    if write_expected {
        if let Some(parent) = expected_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(
            expected_path,
            format!("{}\n", serde_json::to_string_pretty(&expected)?),
        )?;
        println!("Wrote expected head text to {}", expected_path.display());
    } else if expected_path.exists() {
        let recorded: ExpectedDocument = serde_json::from_str(&fs::read_to_string(expected_path)?)
            .with_context(|| format!("parsing {}", expected_path.display()))?;
        if recorded.commit_count != revisions.len() {
            bail!(
                "head-text verification: expected {} commits, replay produced {}",
                recorded.commit_count,
                revisions.len()
            );
        }
        for number in &recorded.omitted {
            if find_article(&articles, number).is_some() {
                bail!("head-text verification: omitted Article {number} is still present");
            }
        }
        for number in &touched_articles {
            let actual = articles
                .iter()
                .find(|article| article.number == *number)
                .with_context(|| format!("patched article '{number}' missing from head text"))?;
            let expected_article = recorded.articles.get(number).with_context(|| {
                format!("head-text baseline has no entry for patched article '{number}'")
            })?;
            let actual_hash = hashed(actual);
            if actual_hash.heading != expected_article.heading
                || actual_hash.body_sha256 != expected_article.body_sha256
            {
                bail!("head-text verification failed for Article {number}");
            }
        }
    } else {
        bail!(
            "missing {} — run builder with --write-expected once to record the verified head text",
            expected_path.display()
        );
    }

    Ok(Seed {
        act_id: base.act_id.clone(),
        path: base.path.clone(),
        title: base.title.clone(),
        short_title: base.short_title.clone(),
        title_hi: base.title_hi.clone(),
        short_title_hi: base.short_title_hi.clone(),
        hi_source: if base.title_hi.is_empty() {
            "none".to_string()
        } else {
            "official".to_string()
        },
        aliases: vec![
            "Constitution of India".to_string(),
            "Constitution".to_string(),
            "COI".to_string(),
            "constitution-1950".to_string(),
            "constitution-of-india".to_string(),
        ],
        enacted: base.enacted.clone(),
        gazette_ref: base.gazette_ref.clone(),
        source_url: base.source_url.clone(),
        source_publisher: "Legislative Department, Ministry of Law and Justice (India Code)"
            .to_string(),
        coverage_scope: base.coverage_scope.clone(),
        coverage_note: base.coverage_note.clone(),
        jurisdiction: "constitution".to_string(),
        jurisdiction_label: "Constitution".to_string(),
        has_text: true,
        revisions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article(number: &str, body: &str) -> Article {
        Article {
            number: number.to_string(),
            heading: format!("Heading {number}"),
            body_md: body.to_string(),
            heading_hi: String::new(),
            body_md_hi: String::new(),
        }
    }

    #[test]
    fn replace_text_fails_on_zero_or_multiple_matches() {
        let mut articles = vec![article("19", "one alpha two")];
        let op = Operation::ReplaceText {
            target_article: "19".to_string(),
            find: "alpha".to_string(),
            replace: "beta".to_string(),
        };
        apply_operations(&mut articles, &[op.clone()]).unwrap();
        assert_eq!(articles[0].body_md, "one beta two");

        let missing = Operation::ReplaceText {
            target_article: "19".to_string(),
            find: "gamma".to_string(),
            replace: "beta".to_string(),
        };
        assert!(apply_operations(&mut articles, &[missing]).is_err());

        let mut repeated = vec![article("19", "alpha alpha")];
        let many = Operation::ReplaceText {
            target_article: "19".to_string(),
            find: "alpha".to_string(),
            replace: "beta".to_string(),
        };
        assert!(apply_operations(&mut repeated, &[many]).is_err());
    }

    #[test]
    fn amendments_are_sorted_by_enforcement_date() {
        let raw = vec![
            Amendment {
                amendment_number: 44,
                amending_act: "44".into(),
                enacted: "1978".into(),
                enforced: "1979-06-20".into(),
                gazette_ref: String::new(),
                bill_url: String::new(),
                branch: "main".into(),
                summary: String::new(),
                summary_hi: String::new(),
                amending_act_hi: String::new(),
                operations: Vec::new(),
                commencements: Vec::new(),
            },
            Amendment {
                amendment_number: 1,
                amending_act: "1".into(),
                enacted: "1951".into(),
                enforced: "1951-06-18".into(),
                gazette_ref: String::new(),
                bill_url: String::new(),
                branch: "main".into(),
                summary: String::new(),
                summary_hi: String::new(),
                amending_act_hi: String::new(),
                operations: Vec::new(),
                commencements: Vec::new(),
            },
        ];
        let sorted = chronological(raw);
        assert_eq!(sorted[0].amendment_number, 1);
        assert_eq!(sorted[1].amendment_number, 44);
    }
}
