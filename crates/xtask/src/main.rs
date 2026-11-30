//! Cross-platform task runner. No make, shell scripts or manual env setup.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

const PARQUET: &str = "data/raw/in_central_legislation.parquet";
const PARQUETS: [&str; 2] = [
    "data/raw/in_central_legislation.parquet",
    "data/raw/in_bihar_legislation.parquet",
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

fn build() -> Result<()> {
    if !Path::new(PARQUET).exists() {
        bail!(
            "missing {PARQUET}. Run scripts/fetch_central_parquet.sh first (gated dataset; needs HF_TOKEN)."
        );
    }
    let mut args: Vec<&str> = vec!["run", "--quiet", "-p", "builder", "--"];
    for parquet in PARQUETS {
        if Path::new(parquet).exists() {
            args.push("--parquet");
            args.push(parquet);
        }
    }
    args.push("--merge-overlays");
    run(cargo(&args))?;
    run(cargo(&["run", "--quiet", "-p", "indexer"]))?;
    println!("xtask build: repository and SQLite index are ready");
    Ok(())
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn dev() -> Result<()> {
    if !Path::new(PARQUET).exists() {
        bail!("missing {PARQUET}; run xtask build after fetching the dataset");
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

    let redirects: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string("data/act-redirects.json")?)?;
    let mut edges = std::collections::HashMap::new();
    for redirect in &redirects {
        let from = redirect
            .get("from")
            .and_then(|v| v.as_str())
            .context("redirect has no 'from'")?;
        let to = redirect
            .get("to")
            .and_then(|v| v.as_str())
            .context("redirect has no 'to'")?;
        let target = to
            .strip_prefix("/acts/")
            .with_context(|| format!("redirect target is not an Act path: {to}"))?;
        if !ids.contains(target) {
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
            current = next
                .strip_prefix("/acts/")
                .unwrap_or(next)
                .to_string();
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
    let bihar = count("SELECT COUNT(*) FROM acts WHERE path LIKE 'laws/bihar/%'")?;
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("build") => build(),
        Some("dev") => dev(),
        Some("test") => test(),
        Some("sync") => sync(&args[1..]),
        Some("verify-corpus") | Some("publish-check") => verify_corpus(),
        _ => {
            eprintln!("Usage: cargo xtask <build|dev|test|sync|verify-corpus|publish-check>");
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("xtask: {error:#}");
        std::process::exit(1);
    }
}
