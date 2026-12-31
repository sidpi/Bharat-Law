//! Render the PR summary from this run's outcomes and findings, not dated inbox files.

use crate::{egazette::{Category, GazetteEntry}, indiacode::IndiaCodeFinding, Context, SyncReport};
use anyhow::Result;
use std::fs;
use std::fmt::Write as _;

fn source_summary(md: &mut String, report: &SyncReport, key: &str, title: &str) {
    let _ = writeln!(md, "\n## {title}\n");
    match report.sources.get(key) {
        None => md.push_str("Not checked.\n"),
        Some(outcome) if outcome.status == "error" => {
            let _ = writeln!(md, "**Failed:** {}", outcome.detail);
        }
        Some(outcome) => {
            if report.warnings.iter().any(|warning| warning.source == key) {
                md.push_str("**Partial check** — see warnings below.\n\n");
            }
            let _ = writeln!(md, "{}", outcome.detail);
        }
    }
}

pub(crate) fn write(
    ctx: &Context,
    report: &SyncReport,
    india_findings: &[IndiaCodeFinding],
    gazette_findings: &[GazetteEntry],
) -> Result<()> {
    let mut md = format!(
        "# BharatLaw source sync — {}\n\nRun: {}\n",
        crate::local_date(), report.generated_at
    );

    source_summary(&mut md, report, "egazette", "eGazette");
    for entry in gazette_findings {
        let category = match entry.category {
            Category::PartIiSection1 => "Act/Ordinance/Regulation",
            Category::Commencement => "Commencement notification",
        };
        let act = entry.matched_act_id.as_deref()
            .map(|id| format!("`{id}`"))
            .unwrap_or_else(|| "unresolved".to_string());
        let pdf = if entry.pdf_url.is_empty() {
            "PDF unavailable".to_string()
        } else {
            format!("[PDF]({})", entry.pdf_url)
        };
        let _ = writeln!(
            md,
            "- **{category}** — {} — {pdf} — `{}` — published {} — act: {act}",
            entry.title, entry.gazette_id,
            if entry.publish_date.is_empty() { "n/a" } else { &entry.publish_date }
        );
    }

    source_summary(&mut md, report, "indiacode", "India Code");
    for finding in india_findings {
        let _ = writeln!(
            md,
            "- **{}** — [{}]({}) — handle `{}` — jurisdiction: {} — ID: `{}` ({})",
            finding.status, finding.title, finding.url, finding.handle,
            finding.jurisdiction, finding.act_id, finding.id_source
        );
    }
    if !india_findings.is_empty() {
        md.push_str("\nIndia Code findings are inbox records for review; they do not add act text to the corpus.\n");
    }

    source_summary(&mut md, report, "hf", "Hugging Face");
    if report.warnings.is_empty() {
        md.push_str("\nNo source warnings.\n");
    } else {
        md.push_str("\n## Warnings\n\n");
        for warning in &report.warnings {
            let _ = writeln!(md, "- `{}`: {}", warning.source, warning.message);
        }
    }

    fs::create_dir_all(&ctx.paths.inbox)?;
    fs::write(ctx.paths.inbox.join("LATEST_SUMMARY.md"), md)?;
    Ok(())
}
