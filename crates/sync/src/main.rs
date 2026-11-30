//! `cargo run -p sync -- [--source all|hf|indiacode|egazette] [--dry-run]`

use anyhow::{bail, Result};
use std::path::PathBuf;

fn main() {
    match parse_args() {
        Ok(Some((
            sources,
            dry_run,
            indiacode_html,
            egazette_html,
        ))) => {
            let root = sync::workspace_root();
            let fixture_dir = std::env::var_os("SYNC_FIXTURE_DIR").map(PathBuf::from).map(|dir| {
                if dir.is_absolute() {
                    dir
                } else {
                    root.join(dir)
                }
            });
            if fixture_dir.is_some() {
                println!("sync: fixture mode (no live network requests)");
            }
            let mut ctx = sync::Context::new(sync::Paths::from_root(root), fixture_dir, dry_run);
            ctx.indiacode_html = indiacode_html.map(|p| if p.is_absolute() { p } else { ctx.paths.root.join(p) });
            ctx.egazette_html = egazette_html.map(|p| if p.is_absolute() { p } else { ctx.paths.root.join(p) });
            let report = sync::run(&ctx, sources);
            for (name, outcome) in &report.sources {
                println!("sync: {name} [{}] {}", outcome.status, outcome.detail);
            }
            if report.partial {
                println!(
                    "sync: completed with {} partial-source warning(s); see {}",
                    report.warnings.len(),
                    ctx.paths.report.display()
                );
            } else {
                println!("sync: all selected sources completed");
            }
            // Per-source failures are warnings; the pipeline still exits 0.
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("sync: {error:#}");
            std::process::exit(2);
        }
    }
}

fn parse_args() -> Result<Option<(sync::Sources, bool, Option<PathBuf>, Option<PathBuf>)>> {
    let mut sources = sync::Sources::all();
    let mut dry_run = false;
    let mut indiacode_html = None;
    let mut egazette_html = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--source" => {
                let name = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--source needs a value"))?;
                match sync::Sources::one(&name) {
                    Some(selected) => sources = selected,
                    None => bail!("unknown source '{name}' (use all|hf|indiacode|egazette)"),
                }
            }
            "--dry-run" => dry_run = true,
            "--indiacode-html" => {
                indiacode_html = Some(PathBuf::from(
                    args.next().ok_or_else(|| anyhow::anyhow!("--indiacode-html needs a path"))?,
                ));
            }
            "--egazette-html" => {
                egazette_html = Some(PathBuf::from(
                    args.next().ok_or_else(|| anyhow::anyhow!("--egazette-html needs a path"))?,
                ));
            }
            "--help" | "-h" => {
                println!("Usage: sync [--source all|hf|indiacode|egazette] [--dry-run] [--indiacode-html PATH] [--egazette-html PATH]");
                println!("Env: HF_TOKEN for gated blobs, SYNC_FIXTURE_DIR for offline fixtures");
                return Ok(None);
            }
            other => bail!("unknown argument: {other}"),
        }
    }
    Ok(Some((sources, dry_run, indiacode_html, egazette_html)))
}
