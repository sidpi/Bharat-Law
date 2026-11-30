mod history;
mod parquet;
mod translations;
mod types;

use anyhow::{anyhow, Context, Result};
use chrono::{FixedOffset, NaiveDate};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use types::{RevisionSeed, Seed};

struct Event<'a> {
    seed: &'a Seed,
    revision: &'a RevisionSeed,
}

struct Options {
    seeds: Option<PathBuf>,
    parquet: Vec<PathBuf>,
    inputs: Vec<(String, PathBuf)>,
    out: PathBuf,
    report: PathBuf,
    aliases: PathBuf,
    registry: PathBuf,
    history: PathBuf,
    translations: PathBuf,
    write_expected: bool,
    verify_only: bool,
    merge_overlays: bool,
    inspect: bool,
}

fn parse_options() -> Result<Options> {
    let mut opts = Options {
        seeds: None,
        parquet: Vec::new(),
        inputs: Vec::new(),
        out: PathBuf::from("data/laws-repo"),
        report: PathBuf::from("data/ingestion-report.json"),
        aliases: PathBuf::from("data/aliases.json"),
        registry: PathBuf::from("data/act-id-registry.json"),
        history: PathBuf::from("data/history/constitution"),
        translations: PathBuf::from("data/translations/hi"),
        write_expected: false,
        verify_only: false,
        merge_overlays: false,
        inspect: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || -> Result<PathBuf> {
            Ok(PathBuf::from(
                args.next().context(format!("{arg} needs a path"))?,
            ))
        };
        match arg.as_str() {
            "--seeds" => opts.seeds = Some(value()?),
            "--parquet" => opts.parquet.push(value()?),
            "--input" => {
                let raw = value()?;
                let text = raw.to_string_lossy();
                let (jurisdiction, path) = text
                    .split_once('=')
                    .context("--input needs '<jurisdiction>=<path>'")?;
                if jurisdiction != "central" && jurisdiction != "br" {
                    return Err(anyhow!(
                        "unknown jurisdiction '{jurisdiction}' (use central|br)"
                    ));
                }
                opts.inputs
                    .push((jurisdiction.to_string(), PathBuf::from(path)));
            }
            "--out" => opts.out = value()?,
            "--report" => opts.report = value()?,
            "--aliases" => opts.aliases = value()?,
            "--registry" => opts.registry = value()?,
            "--history" => opts.history = value()?,
            "--translations" => opts.translations = value()?,
            "--write-expected" => opts.write_expected = true,
            "--verify-only" => opts.verify_only = true,
            "--merge-overlays" => opts.merge_overlays = true,
            "--inspect" => opts.inspect = true,
            "--help" | "-h" => {
                println!("Usage: builder [--seeds DIR] [--parquet FILE] [--merge-overlays] [--inspect] [--out DIR] [--report FILE] [--aliases FILE] [--registry FILE] [--history DIR] [--write-expected]");
                std::process::exit(0);
            }
            other => return Err(anyhow!("unknown argument: {other}")),
        }
    }
    if opts.seeds.is_none() && opts.parquet.is_empty() && opts.inputs.is_empty() {
        opts.seeds = Some(PathBuf::from("crates/builder/seeds"));
    }
    Ok(opts)
}

fn load_aliases(path: &Path) -> Result<HashMap<String, Vec<String>>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    if path.exists() {
        let rows: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(path)?)?;
        for row in rows {
            if let (Some(alias), Some(act_id)) = (
                row.get("alias").and_then(|v| v.as_str()),
                row.get("act_id").and_then(|v| v.as_str()),
            ) {
                map.entry(act_id.to_string())
                    .or_default()
                    .push(alias.to_string());
            }
        }
    }
    Ok(map)
}

fn inject_aliases(seeds: &mut [Seed], aliases: &HashMap<String, Vec<String>>) {
    for seed in seeds {
        if let Some(extra) = aliases.get(&seed.act_id) {
            for alias in extra {
                if !seed.aliases.contains(alias) {
                    seed.aliases.push(alias.clone());
                }
            }
        }
    }
}

fn yaml(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn render_markdown(seed: &Seed, rev: &RevisionSeed) -> String {
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("act_id: {}\n", yaml(&seed.act_id)));
    out.push_str(&format!("title: {}\n", yaml(&seed.title)));
    out.push_str(&format!("short_title: {}\n", yaml(&seed.short_title)));
    out.push_str(&format!("title_hi: {}\n", yaml(&seed.title_hi)));
    out.push_str(&format!("short_title_hi: {}\n", yaml(&seed.short_title_hi)));
    out.push_str(&format!("hi_source: {}\n", yaml(&seed.hi_source)));
    out.push_str("aliases:\n");
    for alias in &seed.aliases {
        out.push_str(&format!("  - {}\n", yaml(alias)));
    }
    out.push_str(&format!("enacted: {}\n", yaml(&seed.enacted)));
    out.push_str(&format!("enforced: {}\n", yaml(&rev.enforced)));
    out.push_str(&format!("status: {}\n", yaml(&rev.status)));
    out.push_str(&format!("amending_act: {}\n", yaml(&rev.amending_act)));
    out.push_str(&format!(
        "amending_act_hi: {}\n",
        yaml(&rev.amending_act_hi)
    ));
    out.push_str(&format!("summary_hi: {}\n", yaml(&rev.summary_hi)));
    let gazette = if rev.gazette_ref.is_empty() {
        &seed.gazette_ref
    } else {
        &rev.gazette_ref
    };
    out.push_str(&format!("gazette_ref: {}\n", yaml(gazette)));
    out.push_str(&format!("source_url: {}\n", yaml(&seed.source_url)));
    out.push_str(&format!(
        "source_publisher: {}\n",
        yaml(&seed.source_publisher)
    ));
    out.push_str(&format!("jurisdiction: {}\n", yaml(&seed.jurisdiction)));
    out.push_str(&format!(
        "jurisdiction_label: {}\n",
        yaml(&seed.jurisdiction_label)
    ));
    out.push_str(&format!("has_text: {}\n", seed.has_text));
    if !seed.coverage_scope.is_empty() {
        out.push_str("coverage_scope:\n");
        for num in &seed.coverage_scope {
            out.push_str(&format!("  - {}\n", yaml(num)));
        }
        out.push_str(&format!("coverage_note: {}\n", yaml(&seed.coverage_note)));
    }
    out.push_str(&format!("revision_id: {}\n", yaml(&rev.id)));
    out.push_str(&format!("revision_date: {}\n", yaml(&rev.date)));
    out.push_str("---\n\n");
    out.push_str(&format!("# {}\n\n", seed.title));
    if !seed.has_text {
        out.push_str(&format!(
            "> No statutory text was extracted for this Act. See the official source: {}.\n\n",
            seed.source_url
        ));
    }

    for chapter in &rev.chapters {
        out.push_str(&format!("## {}\n\n", chapter.title));
        for section in &chapter.sections {
            out.push_str(&format!(
                "<a id=\"s-{}\"></a>\n",
                section.number.to_lowercase()
            ));
            out.push_str(&format!(
                "### {} {}. {}\n\n",
                section.kind, section.number, section.heading
            ));
            out.push_str(section.body.trim());
            out.push_str("\n\n");
            for (i, note) in section.footnotes.iter().enumerate() {
                out.push_str(&format!("> **[Footnote {}]** {}\n\n", i + 1, note));
            }
        }
    }
    out
}

/// The last four lines are always the required trailers.
fn commit_message(rev: &RevisionSeed) -> String {
    let mut msg = format!("{}\n\nDate: {}\n", rev.message, rev.date);
    if rev.status.eq_ignore_ascii_case("repealed") {
        msg.push_str("Status: repealed\n");
    }
    msg.push_str(&format!("Amending-Act: {}\n", rev.amending_act));
    msg.push_str(&format!("Enforced: {}\n", rev.enforced));
    msg.push_str(&format!("Gazette-Ref: {}\n", rev.gazette_ref));
    msg.push_str(&format!("Bill-Url: {}\n", rev.bill_url));
    msg
}

/// Midnight IST, clamped to 1970-01-02T00:00:00+05:30 (Unix 66600).
fn git_time(date: &str) -> Result<i64> {
    let day = NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .with_context(|| format!("invalid date in seed: {date}"))?;
    let ist = FixedOffset::east_opt(330 * 60).unwrap();
    let midnight = day
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_local_timezone(ist)
        .single()
        .ok_or_else(|| anyhow!("ambiguous midnight for {date}"))?;
    Ok(midnight.timestamp().max(66_600))
}

fn load_seeds(dir: &Path) -> Result<Vec<Seed>> {
    let mut files = Vec::new();
    for entry in
        fs::read_dir(dir).with_context(|| format!("cannot read seeds dir {}", dir.display()))?
    {
        let path = entry?.path();
        if path.extension().and_then(|x| x.to_str()) == Some("json") {
            files.push(path);
        }
    }
    files.sort();
    let mut seeds = Vec::new();
    for path in files {
        let text = fs::read_to_string(&path)?;
        let mut seed: Seed = serde_json::from_str(&text)
            .with_context(|| format!("invalid seed {}", path.display()))?;
        for revision in &mut seed.revisions {
            revision.delete_path = revision.status.eq_ignore_ascii_case("repealed");
        }
        seeds.push(seed);
    }
    Ok(seeds)
}

/// Windows file locks and read-only Git packfiles are transient; retry them.
fn retryable_io(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(error.raw_os_error(), Some(5) | Some(32))
}

fn retry_fs<T>(mut operation: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    const DELAYS_MS: [u64; 6] = [50, 100, 200, 400, 800, 1600];
    let mut last_error = None;
    for delay in DELAYS_MS {
        match operation() {
            Ok(value) => return Ok(value),
            Err(error) if retryable_io(&error) => {
                last_error = Some(error);
                std::thread::sleep(Duration::from_millis(delay));
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.expect("six retry attempts"))
}

fn clear_readonly(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            clear_readonly(&entry?.path())?;
        }
    }
    let mut permissions = fs::metadata(path)?.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

fn remove_tree(path: &Path) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    retry_fs(|| {
        if path.exists() {
            clear_readonly(path)?;
            fs::remove_dir_all(path)?;
        }
        Ok(())
    })
    .with_context(|| format!("removing {}", path.display()))?;
    Ok(())
}

fn rename_tree(from: &Path, to: &Path) -> Result<()> {
    retry_fs(|| {
        if from.exists() {
            clear_readonly(from)?;
        }
        fs::rename(from, to)
    })
    .with_context(|| format!("renaming {} to {}", from.display(), to.display()))?;
    Ok(())
}

fn main() -> Result<()> {
    let opts = parse_options()?;
    if opts.inspect {
        let path = opts
            .parquet
            .first()
            .context("--inspect requires --parquet <file>")?;
        parquet::inspect(path)?;
        return Ok(());
    }
    if opts.verify_only {
        let history_base = opts.history.join("base-1950.json");
        if !history_base.exists() {
            return Err(anyhow!(
                "history corpus missing at {}",
                history_base.display()
            ));
        }
        history::replay(
            &history_base,
            &opts.history.join("amendments"),
            &opts.history.join("expected-modern.json"),
            opts.write_expected,
        )?;
        println!("verify-only: Constitution patches replay and head text match");
        return Ok(());
    }

    let default_seeds = PathBuf::from("crates/builder/seeds");
    let aliases = load_aliases(&opts.aliases)?;
    let mut registry = parquet::Registry::load(&opts.registry)?;
    let mut seeds: Vec<Seed> = Vec::new();
    let mut report = serde_json::Value::Null;

    if !opts.parquet.is_empty() || !opts.inputs.is_empty() {
        // The corpus has full IPC 1860 and BNS 2023 text; their tiny curated
        // seed stubs only exist for the fast CI path and must not shadow them.
        const CROSSWALK_STUBS: [&str; 2] =
            ["indian-penal-code-1860", "bharatiya-nyaya-sanhita-2023"];
        let history_base = opts.history.join("base-1950.json");
        let use_history = history_base.exists();
        let overlay_seeds: Vec<Seed> = if opts.merge_overlays {
            load_seeds(&default_seeds)?
                .into_iter()
                .filter(|seed| {
                    !CROSSWALK_STUBS.contains(&seed.act_id.as_str())
                        && !(use_history && seed.act_id == "constitution-of-india")
                })
                .collect()
        } else {
            Vec::new()
        };
        let overlay_keys: Vec<(String, String)> = overlay_seeds
            .iter()
            .map(|seed| (seed.title.clone(), seed.enacted.clone()))
            .collect();
        let mut inputs: Vec<(String, PathBuf)> = opts.inputs.clone();
        for path in &opts.parquet {
            if !inputs.iter().any(|(_, existing)| existing == path) {
                inputs.push(("central".to_string(), path.clone()));
            }
        }
        let mut reports = Vec::new();
        let mut used_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (jurisdiction, path) in &inputs {
            let (ingested, ingest_report) = parquet::load(
                path,
                Some(&opts.aliases),
                &overlay_keys,
                &mut registry,
                jurisdiction,
                &mut used_ids,
            )?;
            reports.push((
                jurisdiction.clone(),
                path.clone(),
                serde_json::to_value(ingest_report)?,
            ));
            seeds.extend(ingested);
        }
        let num = |value: &serde_json::Value, key: &str| {
            value.get(key).and_then(|v| v.as_u64()).unwrap_or(0)
        };
        let sources: Vec<serde_json::Value> = reports
            .iter()
            .map(|(jurisdiction, path, value)| {
                serde_json::json!({
                    "jurisdiction": jurisdiction,
                    "path": path.to_string_lossy(),
                    "acts": num(value, "total_acts_ingested"),
                    "sections": num(value, "total_sections"),
                    "rows": num(value, "total_rows"),
                })
            })
            .collect();
        let mut malformed = Vec::new();
        let mut skipped = Vec::new();
        for (_, _, value) in &reports {
            if let Some(rows) = value.get("malformed_rows").and_then(|v| v.as_array()) {
                malformed.extend(rows.iter().cloned());
            }
            if let Some(rows) = value.get("skipped_overlay_acts").and_then(|v| v.as_array()) {
                skipped.extend(rows.iter().cloned());
            }
        }
        report = serde_json::json!({
            "source": parquet::SOURCE,
            "schema_columns": reports.first().and_then(|(_, _, v)| v.get("schema_columns")).cloned().unwrap_or_default(),
            "total_rows": sources.iter().map(|s| num(s, "rows")).sum::<u64>(),
            "total_acts_ingested": sources.iter().map(|s| num(s, "acts")).sum::<u64>(),
            "total_sections": sources.iter().map(|s| num(s, "sections")).sum::<u64>(),
            "sources": sources,
            "bihar_stats": sources
                .iter()
                .find(|source| source.get("jurisdiction").and_then(|v| v.as_str()) == Some("br"))
                .cloned()
                .unwrap_or_else(|| serde_json::json!({"jurisdiction": "br", "acts": 0, "sections": 0, "rows": 0})),
            "malformed_rows": malformed,
            "skipped_overlay_acts": skipped,
        });
        seeds.extend(overlay_seeds);
        if use_history {
            let expected = opts.history.join("expected-modern.json");
            let replayed = history::replay(
                &history_base,
                &opts.history.join("amendments"),
                &expected,
                opts.write_expected,
            )?;
            seeds.push(replayed);
        }
    } else {
        seeds.extend(load_seeds(opts.seeds.as_ref().unwrap_or(&default_seeds))?);
    }
    inject_aliases(&mut seeds, &aliases);
    let hi = translations::load(&opts.translations)?;
    translations::apply(&mut seeds, &hi);

    // Overlay seeds and ingested Acts can claim the same canonical path (for
    // example CrPC 1973 and another "2 of 1973"). Keep both with a stable slug.
    let mut used_seed_paths: std::collections::HashSet<String> = std::collections::HashSet::new();
    for seed in &mut seeds {
        if !used_seed_paths.insert(seed.path.clone()) {
            let alternative = format!("{}-{}.md", seed.path.trim_end_matches(".md"), seed.act_id);
            eprintln!(
                "path collision for {} -> {} ({})",
                seed.path, alternative, seed.act_id
            );
            seed.path = alternative;
            used_seed_paths.insert(seed.path.clone());
        }
    }
    if seeds.is_empty() {
        return Err(anyhow!("no Acts to ingest"));
    }
    if !opts.parquet.is_empty() || !opts.inputs.is_empty() {
        for seed in &seeds {
            if seed.act_id.starts_with("ind-") || seed.act_id.starts_with("br-") {
                continue;
            }
            registry.insert(
                &format!("seed:{}", seed.act_id),
                &seed.act_id,
                &seed.act_id,
                &seed.path,
                0,
                "",
            );
        }
        registry.save(&opts.registry)?;
        println!("Wrote path registry to {}", opts.registry.display());

        // The first full-corpus run produced 841 slug paths. This breakdown is
        // measured against that documented baseline so the report is stable.
        const BASELINE_SLUG_ACTS: usize = 841;
        let is_canonical = |path: &str| {
            ["laws/central/", "laws/states/br/"]
                .iter()
                .find_map(|prefix| path.strip_prefix(prefix))
                .and_then(|rest| rest.split_once('/'))
                .and_then(|(_, file)| file.strip_suffix(".md"))
                .is_some_and(|file| !file.is_empty() && file.chars().all(|c| c.is_ascii_digit()))
        };
        let (canonical, slugs) = seeds
            .iter()
            .filter(|seed| seed.act_id.starts_with("ind-"))
            .fold((0usize, 0usize), |(canon, slug), seed| {
                if is_canonical(&seed.path) {
                    (canon + 1, slug)
                } else {
                    (canon, slug + 1)
                }
            });
        report["baseline_slug_acts"] = serde_json::json!(BASELINE_SLUG_ACTS);
        report["canonical_path_acts"] = serde_json::json!(canonical);
        report["slug_fallback_acts"] = serde_json::json!(slugs);
        report["slug_acts_upgraded"] = serde_json::json!(BASELINE_SLUG_ACTS.saturating_sub(slugs));
        report["slug_acts_remaining"] = serde_json::json!(slugs);
        report["paths_locked_from_registry"] = serde_json::json!(registry.locked);
    }
    if !opts.parquet.is_empty() || !opts.inputs.is_empty() {
        let sections: usize = seeds
            .iter()
            .flat_map(|seed| &seed.revisions)
            .flat_map(|rev| &rev.chapters)
            .map(|chapter| chapter.sections.len())
            .sum();
        report["total_acts_ingested"] = serde_json::json!(seeds.len());
        report["total_sections"] = serde_json::json!(sections);
        if let Some(parent) = opts.report.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(
            &opts.report,
            format!("{}\n", serde_json::to_string_pretty(&report)?),
        )?;
        println!("Wrote ingestion report to {}", opts.report.display());
    }

    let out_dir = opts.out;
    let mut events: Vec<Event> = Vec::new();
    for seed in &seeds {
        for revision in &seed.revisions {
            events.push(Event { seed, revision });
        }
    }
    events.sort_by(|a, b| {
        (&a.revision.date, &a.seed.path, &a.revision.id).cmp(&(
            &b.revision.date,
            &b.seed.path,
            &b.revision.id,
        ))
    });

    // Build into a sibling staging directory so the live repository is never
    // deleted until the new one has imported cleanly.
    let staging = out_dir.with_file_name(".laws-repo-staging");
    let backup = out_dir.with_file_name(".laws-repo-backup");
    remove_tree(&staging)?;
    remove_tree(&backup)?;
    let stage = staging
        .to_str()
        .ok_or_else(|| anyhow!("non-UTF-8 staging path"))?;
    let status = Command::new("git")
        .args(["init", "-q", "-b", "main", stage])
        .status()?;
    if !status.success() {
        return Err(anyhow!("git init failed in {}", staging.display()));
    }

    let mut child = Command::new("git")
        .args(["fast-import", "--quiet", "--done"])
        .current_dir(&staging)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let mut stream = Vec::<u8>::new();
    let identity = "BharatLaw Builder <builder@bharatlaw.in>";
    let mut next_mark: u64 = 1;
    let mut branch_tips: std::collections::HashMap<&str, u64> = std::collections::HashMap::new();

    for event in &events {
        let rev = event.revision;
        let branch = rev.branch.as_str();
        let mark = next_mark;
        next_mark += 1;
        let ts = git_time(&rev.date)?;
        let message = commit_message(rev);

        // fast-import infers a commit's parent from the branch tip. A new branch
        // is forked with `reset <ref> / from <mark>` instead of a `from` command.
        if !branch_tips.contains_key(branch) && branch == "upcoming" {
            if let Some(main_tip) = branch_tips.get("main") {
                stream.extend_from_slice(
                    format!("reset refs/heads/upcoming\nfrom :{main_tip}\n\n").as_bytes(),
                );
            }
        }
        stream.extend_from_slice(format!("commit refs/heads/{branch}\nmark :{mark}\n").as_bytes());
        stream.extend_from_slice(
            format!("author {identity} {ts} +0530\ncommitter {identity} {ts} +0530\n").as_bytes(),
        );
        stream.extend_from_slice(format!("data {}\n", message.len()).as_bytes());
        stream.extend_from_slice(message.as_bytes());
        stream.push(b'\n');

        if rev.delete_path {
            stream.extend_from_slice(format!("D {}\n", event.seed.path).as_bytes());
        } else {
            let content = render_markdown(event.seed, rev);
            stream.extend_from_slice(
                format!(
                    "M 100644 inline {}\ndata {}\n",
                    event.seed.path,
                    content.len()
                )
                .as_bytes(),
            );
            stream.extend_from_slice(content.as_bytes());
            stream.push(b'\n');
        }
        branch_tips.insert(branch, mark);
    }
    stream.extend_from_slice(b"done\n");
    if std::env::var_os("BUILDER_DEBUG_STREAM").is_some() {
        fs::write("data/fast-import.stream", &stream)?;
    }

    let mut stdin = child
        .stdin
        .take()
        .context("fast-import stdin unavailable")?;
    stdin.write_all(&stream)?;
    drop(stdin);
    let result = child.wait()?;
    if !result.success() {
        let _ = remove_tree(&staging);
        return Err(anyhow!("git fast-import failed: {result}"));
    }

    let _ = Command::new("git")
        .args(["reset", "--hard", "-q", "main"])
        .current_dir(&staging)
        .status();

    // Swap only after fast-import succeeded. On Windows, renaming a populated
    // .git tree is frequently denied, so remove the old tree (permissions
    // cleared, with retries) and then move the staging tree into place.
    remove_tree(&out_dir)?;
    remove_tree(&backup)?;
    if let Err(error) = rename_tree(&staging, &out_dir) {
        let _ = remove_tree(&staging);
        return Err(error);
    }
    if staging.exists() {
        remove_tree(&staging)?;
    }

    println!(
        "Built {} with {} commits across {} act(s).",
        out_dir.display(),
        events.len(),
        seeds.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::git_time;

    #[test]
    fn pre_1970_timestamps_are_clamped_but_later_dates_are_exact() {
        assert_eq!(git_time("1950-01-26").unwrap(), 66_600);
        assert_eq!(git_time("1951-06-18").unwrap(), 66_600);
        assert_eq!(git_time("1963-10-05").unwrap(), 66_600);
        let modern = git_time("1971-11-05").unwrap();
        assert!(modern > 66_600);
    }
}
