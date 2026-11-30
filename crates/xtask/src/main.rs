//! Cross-platform task runner. No make, shell scripts or manual env setup.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

const USER_AGENT: &str = "BharatLaw-Xtask/0.1 (+https://github.com/bharatlaw/bharatlaw)";

const INPUTS: [(&str, &str); 2] = [
    (
        "central",
        "data/raw/in_central_legislation.parquet",
    ),
    ("br", "data/raw/in_bihar_legislation.parquet"),
];
const FETCH_URLS: [(&str, &str); 2] = [
    (
        "data/raw/in_central_legislation.parquet",
        "https://huggingface.co/datasets/vaquill/open-india-law/resolve/main/in_central_legislation.parquet?download=true",
    ),
    (
        "data/raw/in_bihar_legislation.parquet",
        "https://huggingface.co/datasets/vaquill/open-india-law/resolve/main/in_bihar_legislation.parquet?download=true",
    ),
];

#[cfg(windows)]
fn vcvars64() -> Option<PathBuf> {
    let roots = [
        PathBuf::from(r"C:\Program Files\Microsoft Visual Studio"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft Visual Studio"),
    ];
    for root in roots {
        let Ok(editions) = std::fs::read_dir(&root) else { continue };
        for edition in editions.flatten() {
            let candidate = edition.path().join(r"VC\Auxiliary\Build\vcvars64.bat");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn prepare(command: &mut Command) {
    // C-dependent crates (git2, rusqlite) need cl.exe/cmake on Windows. Load
    // the Build Tools environment once here so callers need no extra setup.
    #[cfg(windows)]
    {
        if std::env::var_os("INCLUDE").is_none() {
            if let Some(batch) = vcvars64() {
                let script = format!("\"{}\" >nul 2>&1 && set", batch.display());
                if let Ok(output) = Command::new("cmd").args(["/c", &script]).output() {
                    for line in String::from_utf8_lossy(&output.stdout).lines() {
                        let line = line.trim_end_matches('\r');
                        if let Some((key, value)) = line.split_once('=') {
                            if !key.is_empty() {
                                command.env(key, value);
                            }
                        }
                    }
                }
            }
        }
    }
    let _ = command; // no-op on non-Windows
}

fn cargo(args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command.args(args);
    prepare(&mut command);
    command
}

fn npm(args: &[&str]) -> Command {
    let mut command = Command::new(if cfg!(windows) { "npm.cmd" } else { "npm" });
    command.args(args);
    prepare(&mut command);
    command
}

fn run(mut command: Command) -> Result<()> {
    let status = command.status()?;
    if !status.success() {
        bail!("command failed: {status}");
    }
    Ok(())
}

fn fetch() -> Result<()> {
    fs::create_dir_all("data/raw")?;
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(300))
        .build()?;
    let token = std::env::var("HF_TOKEN").unwrap_or_default();
    for (path, url) in FETCH_URLS {
        if Path::new(path).exists() {
            println!("xtask fetch: {path} already present");
            continue;
        }
        let mut request = client.get(url);
        if !token.is_empty() {
            request = request.bearer_auth(&token);
        }
        let response = request.send()?;
        let status = response.status();
        if !status.is_success() {
            bail!("download {path} failed: HTTP {status} (set HF_TOKEN for the gated dataset)");
        }
        let bytes = response.bytes()?;
        fs::write(path, &bytes)?;
        println!("xtask fetch: {path} ({} bytes, HTTP {status})", bytes.len());
    }
    Ok(())
}

fn build() -> Result<()> {
    let central = INPUTS[0].1;
    if !Path::new(central).exists() {
        bail!("missing {central}; run `cargo xtask fetch` first (needs HF_TOKEN)");
    }
    let mut args: Vec<String> = vec![
        "run".to_string(),
        "--quiet".to_string(),
        "-p".to_string(),
        "builder".to_string(),
        "--".to_string(),
    ];
    for (jurisdiction, path) in INPUTS {
        if Path::new(path).exists() {
            args.push("--input".to_string());
            args.push(format!("{jurisdiction}={path}"));
        }
    }
    args.push("--merge-overlays".to_string());
    run(cargo(&args.iter().map(String::as_str).collect::<Vec<_>>()))?;
    run(cargo(&["run", "--quiet", "-p", "indexer"]))?;
    println!("xtask build: repository and SQLite index are ready");
    Ok(())
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn dev() -> Result<()> {
    if !Path::new(INPUTS[0].1).exists() {
        bail!("missing {}; run `cargo xtask fetch` first", INPUTS[0].1);
    }
    if !Path::new("data/laws.db").exists() {
        build()?;
    }
    run(cargo(&["build", "--quiet", "-p", "api"]))?;
    if !Path::new("node_modules").exists() {
        run(npm(&["install", "--no-audit", "--no-fund"]))?;
    }

    let api_binary = format!("target/debug/api{}", std::env::consts::EXE_SUFFIX);
    let mut api = Command::new(&api_binary)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| format!("starting {api_binary}"))?;
    let mut web = npm(&["--workspace", "web", "run", "dev"])
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .context("starting the Next.js dev server")?;

    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = interrupted.clone();
    let _ = ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst));
    println!("xtask dev: API on :8181, web on :3000 (Ctrl+C to stop)");
    while !interrupted.load(Ordering::SeqCst) {
        if api.try_wait()?.is_some() || web.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    stop(&mut api);
    stop(&mut web);
    Ok(())
}

fn test() -> Result<()> {
    run(cargo(&["test", "--workspace"]))?;
    run(cargo(&["build", "--quiet", "-p", "api"]))?; // Playwright starts this binary
    if !Path::new("node_modules").exists() {
        run(npm(&["install", "--no-audit", "--no-fund"]))?;
    }
    // The Playwright config builds and starts Next.js in production mode.
    run(npm(&["--workspace", "web", "run", "test:smoke"]))?;
    println!("xtask test: Rust tests and production Playwright suite passed");
    Ok(())
}

fn sync(args: &[String]) -> Result<()> {
    let via_playwright = args.iter().any(|arg| arg == "--via-playwright");
    let mut forward: Vec<String> = args
        .iter()
        .filter(|arg| arg.as_str() != "--via-playwright")
        .cloned()
        .collect();
    if via_playwright {
        run(npm(&["--workspace", "web", "run", "sync:gov"]))?;
        let cache = "tmp/sync-cache";
        if !forward.iter().any(|arg| arg == "--indiacode-html") {
            forward.push("--indiacode-html".to_string());
            forward.push(cache.to_string());
        }
        if !forward.iter().any(|arg| arg == "--egazette-html") {
            forward.push("--egazette-html".to_string());
            forward.push(cache.to_string());
        }
    }
    let mut command = cargo(&["run", "--quiet", "-p", "sync", "--"]);
    command.args(&forward);
    run(command)
}

fn verify_corpus() -> Result<()> {
    let registry: serde_json::Value =
        serde_json::from_str(&fs::read_to_string("data/act-id-registry.json")?)?;
    let acts = registry
        .get("acts")
        .and_then(|value| value.as_object())
        .context("act-id-registry.json has no 'acts' object")?;

    let mut ids = std::collections::HashSet::new();
    let mut paths = std::collections::HashSet::new();
    for (key, entry) in acts {
        let id = entry
            .get("act_id")
            .and_then(|v| v.as_str())
            .with_context(|| format!("registry entry {key} has no act_id"))?;
        let path = entry
            .get("path")
            .and_then(|v| v.as_str())
            .with_context(|| format!("registry entry {key} has no path"))?;
        if !ids.insert(id.to_string()) {
            bail!("duplicate registry act_id: {id}");
        }
        if !paths.insert(path.to_string()) {
            bail!("duplicate registry path: {path}");
        }
    }
    println!("verify-corpus: {} registry entries, no duplicate IDs or paths", ids.len());

    let redirect_document: serde_json::Value =
        serde_json::from_str(&fs::read_to_string("data/act-redirects.json")?)?;
    let redirects = redirect_document
        .get("redirects")
        .and_then(|value| value.as_array())
        .context("act-redirects.json has no 'redirects' array")?;
    let mut edges = std::collections::HashMap::new();
    for redirect in redirects {
        let from = redirect
            .get("from_id")
            .and_then(|v| v.as_str())
            .context("redirect has no 'from_id'")?;
        let to = redirect
            .get("to_id")
            .and_then(|v| v.as_str())
            .context("redirect has no 'to_id'")?;
        let reason = redirect
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if from == to {
            bail!("self redirect: {from}");
        }
        // Sources may be legacy aliases/slugs that are no longer in the registry.
        let upgrade_pending = reason == "canonical_act_number_resolved"
            || reason == "slug_path_upgrade_pending";
        if !ids.contains(to) && !upgrade_pending {
            bail!("dead redirect target: {to}");
        }
        if edges.insert(from.to_string(), to.to_string()).is_some() {
            bail!("duplicate redirect source: {from}");
        }
    }
    for source in edges.keys() {
        let mut seen = std::collections::HashSet::new();
        let mut current = source.clone();
        while let Some(next) = edges.get(&current) {
            if !seen.insert(current.clone()) {
                bail!("redirect cycle through {current}");
            }
            current = next.clone();
        }
    }
    println!("verify-corpus: {} redirects, no cycles or dead targets", redirects.len());

    run(cargo(&["run", "--quiet", "-p", "builder", "--", "--verify-only"]))?;

    if !Path::new("data/laws.db").exists() {
        bail!("data/laws.db missing — run `cargo xtask build` first");
    }
    let conn = Connection::open_with_flags("data/laws.db", OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let count = |sql: &str| -> Result<i64> {
        Ok(conn.query_row(sql, [], |row| row.get::<_, i64>(0))?)
    };
    let central = count("SELECT COUNT(*) FROM acts WHERE path LIKE 'laws/central/%'")?;
    let bihar = count("SELECT COUNT(*) FROM acts WHERE path LIKE 'laws/states/br/%'")?;
    if central <= 800 {
        bail!("only {central} Central Acts indexed (expected > 800)");
    }
    if bihar <= 250 {
        bail!("only {bihar} Bihar Acts indexed (expected > 250)");
    }
    let fts = count("SELECT COUNT(*) FROM sections_fts WHERE sections_fts MATCH '\"contract\"'")?;
    if fts == 0 {
        bail!("FTS5 query for 'contract' returned no rows");
    }
    println!(
        "verify-corpus: {central} Central Acts, {bihar} Bihar Acts, {fts} FTS hits for 'contract'"
    );
    Ok(())
}

/// Offline-resumable batch translation to Hindi via an OpenAI-compatible API.
/// Existing `official` or cached translations are never overwritten.
fn translate_hi(args: &[String]) -> Result<()> {
    let mut jurisdiction = "all".to_string();
    let mut limit: usize = 20;
    let mut model = std::env::var("TRANSLATE_MODEL")
        .unwrap_or_else(|_| "gpt-4o-mini".to_string());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--jurisdiction" => {
                jurisdiction = args
                    .get(i + 1)
                    .with_context(|| "--jurisdiction needs a value")?
                    .clone();
                i += 2;
            }
            "--limit" => {
                limit = args
                    .get(i + 1)
                    .with_context(|| "--limit needs a value")?
                    .parse()?;
                i += 2;
            }
            "--model" => {
                model = args
                    .get(i + 1)
                    .with_context(|| "--model needs a value")?
                    .clone();
                i += 2;
            }
            other => bail!("unknown translate-hi argument: {other}"),
        }
    }
    if !matches!(jurisdiction.as_str(), "all" | "central" | "br") {
        bail!("--jurisdiction must be central, br or all");
    }
    let url = std::env::var("TRANSLATE_API_URL")?;
    let key = std::env::var("TRANSLATE_API_KEY")?;
    let dir = Path::new("data/translations/hi");
    fs::create_dir_all(dir)?;
    let conn = Connection::open_with_flags("data/laws.db", OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let sql = if jurisdiction == "all" {
        "SELECT act_id,title,short_title FROM acts ORDER BY act_id".to_string()
    } else {
        format!(
            "SELECT act_id,title,short_title FROM acts WHERE act_id LIKE '{}%' ORDER BY act_id",
            if jurisdiction == "br" { "br-" } else { "ind-" }
        )
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()?;
    let mut done = 0;
    for (act_id, title, short_title) in rows {
        if done >= limit {
            break;
        }
        let path = dir.join(format!("{act_id}.json"));
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if value.get("hi_source").and_then(|v| v.as_str()) == Some("official") {
                    continue;
                }
                if value.get("title_hi").and_then(|v| v.as_str()).is_some() {
                    continue;
                }
            }
        }
        let sections: Vec<(String, String, String)> = {
            let mut stmt = conn.prepare(
                "SELECT section_num,heading,body_md FROM sections WHERE act_id=?1 \
                 ORDER BY order_index LIMIT 200",
            )?;
            let found = stmt.query_map(rusqlite::params![act_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
            found.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let source = serde_json::json!({
            "title": title,
            "short_title": short_title,
            "sections": sections.iter().map(|(num, heading, body)| serde_json::json!({
                "number": num, "heading": heading, "body_md": body
            })).collect::<Vec<_>>()
        });
        let payload = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": "Translate Indian statutes into formal legal Hindi (Devanagari). Preserve section numbers, Markdown and HTML tables verbatim. Reply with JSON only: {\"title_hi\",\"short_title_hi\",\"sections\":{\"<number>\":{\"heading_hi\",\"body_md_hi\"}}}."},
                {"role": "user", "content": source.to_string()}
            ],
            "temperature": 0
        });
        let response = client
            .post(&url)
            .bearer_auth(&key)
            .json(&payload)
            .send()
            .with_context(|| format!("translation request failed for {act_id}"))?
            .error_for_status()?;
        let body: serde_json::Value = response.json()?;
        let content = body
            .get("choices")
            .and_then(|v| v.get(0))
            .and_then(|v| v.get("message"))
            .and_then(|v| v.get("content"))
            .and_then(|v| v.as_str())
            .context("translation response has no content")?;
        let cleaned = content
            .trim()
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        let mut translated: serde_json::Value = serde_json::from_str(cleaned)
            .with_context(|| format!("translation response is not JSON for {act_id}"))?;
        translated["act_id"] = serde_json::Value::String(act_id.clone());
        translated["hi_source"] = serde_json::Value::String("translated".to_string());
        fs::write(
            &path,
            format!("{}\n", serde_json::to_string_pretty(&translated)?),
        )?;
        println!("translate-hi: wrote {}", path.display());
        done += 1;
    }
    println!("translate-hi: {done} Act(s) written, {limit} limit");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("fetch") => fetch(),
        Some("build") => build(),
        Some("dev") => dev(),
        Some("test") => test(),
        Some("sync") => sync(&args[1..]),
        Some("translate-hi") => translate_hi(&args[1..]),
        Some("verify-corpus") | Some("publish-check") => verify_corpus(),
        _ => {
            eprintln!("Usage: cargo xtask <fetch|build|dev|test|sync|translate-hi|verify-corpus|publish-check>");
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("xtask: {error:#}");
        std::process::exit(1);
    }
}
