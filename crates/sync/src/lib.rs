//! Source watchers for BharatLaw. A failing source is reported, never fatal.

pub mod egazette;
pub mod hf;
pub mod indiacode;
mod summary;

use anyhow::{anyhow, Context as _, Result};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const USER_AGENT: &str = "BharatLaw-Sync/0.1 (+https://github.com/bharatlaw/bharatlaw)";
pub const HF_TREE_URL: &str =
    "https://huggingface.co/api/datasets/vaquill/open-india-law/tree/main?recursive=false";
pub const INDIA_CODE_CENTRAL_URL: &str =
    "https://indiacode.gov.in/server/api/discover/browses/dateissued/items?scope=69a0c1fb-7b22-4481-b16a-1dc59b5d02e6&sort=dateissued,DESC&size=20";
pub const INDIA_CODE_BIHAR_URL: &str =
    "https://indiacode.gov.in/server/api/discover/browses/dateissued/items?scope=393e3d1f-99f7-4561-b80e-5230aac18403&sort=dateissued,DESC&size=20";
pub const EGAZETTE_SESSION_URL: &str = "https://egazette.gov.in/default.aspx";
pub const EGAZETTE_RECENT_URL: &str = "https://egazette.gov.in/RecentUploads.aspx";
pub const EGAZETTE_SECTION_1_URL: &str =
    "https://egazette.gov.in/WriteReadData/Recent_Gazette/rpt75r.aspx";
pub const EGAZETTE_SECTION_3_URL: &str =
    "https://egazette.gov.in/WriteReadData/Recent_Gazette/rpt80r.aspx";
pub const HF_FILES: [&str; 2] = [
    "in_central_legislation.parquet",
    "in_bihar_legislation.parquet",
];

pub fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().and_then(Path::parent).unwrap().to_path_buf()
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    pub data: PathBuf,
    pub inbox: PathBuf,
    pub raw: PathBuf,
    pub repo: PathBuf,
    pub state: PathBuf,
    pub report: PathBuf,
    pub registry: PathBuf,
    pub aliases: PathBuf,
    pub ingestion_report: PathBuf,
}

impl Paths {
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let data = root.join("data");
        Self {
            root: root.clone(),
            inbox: data.join("sync-inbox"),
            raw: data.join("raw"),
            repo: data.join("laws-repo"),
            state: data.join("sync-state.json"),
            report: data.join("sync-report.json"),
            registry: data.join("act-id-registry.json"),
            aliases: data.join("aliases.json"),
            ingestion_report: data.join("ingestion-report.json"),
            data,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Context {
    pub paths: Paths,
    /// When set, source URLs are replaced by files of the same name in this directory.
    pub fixture_dir: Option<PathBuf>,
    /// Local HTML overrides: either a directory of named listing snapshots or
    /// a single file used for every listing of that source.
    pub indiacode_html: Option<PathBuf>,
    pub egazette_html: Option<PathBuf>,
    pub dry_run: bool,
    pub timeout: Duration,
    pub retries: usize,
    pub backoff: Duration,
    pub download_timeout: Duration,
}

impl Context {
    pub fn new(paths: Paths, fixture_dir: Option<PathBuf>, dry_run: bool) -> Self {
        Self {
            paths,
            fixture_dir,
            indiacode_html: None,
            egazette_html: None,
            dry_run,
            timeout: Duration::from_secs(15),
            retries: 3,
            backoff: Duration::from_millis(300),
            download_timeout: Duration::from_secs(300),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncState {
    pub version: u32,
    pub hf_blobs: BTreeMap<String, HfBlobState>,
    pub indiacode_handles: BTreeMap<String, HandleState>,
    pub egazette_seen: Vec<String>,
    pub last_run_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HfBlobState {
    pub oid: String,
    pub size: u64,
    pub sha256: String,
    pub observed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandleState {
    pub title: String,
    pub act_id: String,
    pub jurisdiction: String,
    pub observed_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncReport {
    pub generated_at: String,
    pub dry_run: bool,
    pub partial: bool,
    pub sources: BTreeMap<String, SourceOutcome>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceOutcome {
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Warning {
    pub source: String,
    pub level: String,
    pub message: String,
    pub url: Option<String>,
    pub timestamp: String,
}

impl Warning {
    pub fn new(source: &str, message: impl Into<String>, url: Option<&str>) -> Self {
        Self {
            source: source.to_string(),
            level: "warn".to_string(),
            message: message.into(),
            url: url.map(str::to_string),
            timestamp: now(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Sources {
    pub hf: bool,
    pub indiacode: bool,
    pub egazette: bool,
}

impl Sources {
    pub fn all() -> Self {
        Self {
            hf: true,
            indiacode: true,
            egazette: true,
        }
    }

    pub fn one(name: &str) -> Option<Self> {
        match name {
            "all" => Some(Self::all()),
            "hf" => Some(Self {
                hf: true,
                ..Self::none()
            }),
            "indiacode" => Some(Self {
                indiacode: true,
                ..Self::none()
            }),
            "egazette" => Some(Self {
                egazette: true,
                ..Self::none()
            }),
            _ => None,
        }
    }

    pub fn none() -> Self {
        Self {
            hf: false,
            indiacode: false,
            egazette: false,
        }
    }
}

pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn local_date() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn load_state(path: &Path) -> Result<SyncState> {
    if !path.exists() {
        return Ok(SyncState {
            version: 1,
            ..SyncState::default()
        });
    }
    let mut state: SyncState = serde_json::from_str(&fs::read_to_string(path)?)
        .with_context(|| format!("reading state {}", path.display()))?;
    if state.version == 0 {
        state.version = 1;
    }
    Ok(state)
}

/// Reload before mutating so state written by an earlier source is never clobbered.
pub fn update_state(ctx: &Context, change: impl FnOnce(&mut SyncState)) -> Result<()> {
    let mut state = load_state(&ctx.paths.state)?;
    change(&mut state);
    state.version = 1;
    state.last_run_at = Some(now());
    write_json(&ctx.paths.state, &state)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(value)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, format!("{text}\n"))?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Windows can refuse an in-place rename when the destination is still open.
            fs::remove_file(path)?;
            fs::rename(&tmp, path).with_context(|| format!("writing {}", path.display()))
        }
    }
}

pub fn read_json(path: &Path) -> Option<serde_json::Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

/// Listing pages are HTML; keep just the visible text so titles survive entity/italic noise.
pub fn strip_tags(fragment: &str) -> String {
    use std::sync::OnceLock;
    static TAGS: OnceLock<regex::Regex> = OnceLock::new();
    let tags = TAGS.get_or_init(|| regex::Regex::new(r"(?is)<[^>]*>").expect("tag regex"));
    let plain = tags.replace_all(fragment, " ").to_string();
    let decoded = plain
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A browser-like client: cookies survive the eGazette session redirect and
/// realistic headers avoid the simplest datacenter bot filters.
fn client_builder(timeout: Duration) -> reqwest::blocking::ClientBuilder {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::limited(10))
        .timeout(timeout)
        .default_headers({
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(
                reqwest::header::ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"
                    .parse()
                    .expect("Accept header"),
            );
            headers.insert(
                reqwest::header::ACCEPT_LANGUAGE,
                "en-US,en;q=0.9".parse().expect("Accept-Language header"),
            );
            headers.insert("Upgrade-Insecure-Requests", "1".parse().expect("upgrade header"));
            headers
        })
}

/// Hugging Face Hub keeps the default HTTP/2 negotiation.
pub fn client(timeout: Duration) -> Result<reqwest::blocking::Client> {
    client_builder(timeout).build().context("building HTTP client")
}

/// ISRG Root YR and Let's Encrypt YR1; eGazette's IIS server omits intermediates from its TLS handshake.
const ISRG_ROOT_YR_PEM: &[u8] = include_bytes!("isrg-root-yr.pem");
const LETS_ENCRYPT_YR1_PEM: &[u8] = include_bytes!("lets-encrypt-yr1.pem");

/// India Code and eGazette drop negotiated HTTP/2 streams; pin HTTP/1.1.
pub fn gov_client(timeout: Duration) -> Result<reqwest::blocking::Client> {
    let root_yr = reqwest::Certificate::from_pem(ISRG_ROOT_YR_PEM)
        .context("parsing ISRG Root YR certificate")?;
    let yr1 = reqwest::Certificate::from_pem(LETS_ENCRYPT_YR1_PEM)
        .context("parsing Let's Encrypt YR1 certificate")?;
    client_builder(timeout)
        .http1_only()
        .add_root_certificate(root_yr)
        .add_root_certificate(yr1)
        .build()
        .context("building HTTP client")
}

#[derive(Debug, Clone)]
pub struct FetchPage {
    pub text: String,
    pub final_url: String,
    pub status: u16,
}

fn local_html(ctx: &Context, fixture: &str) -> Option<PathBuf> {
    let override_dir = if fixture.starts_with("indiacode-") {
        ctx.indiacode_html.as_ref()
    } else if fixture.starts_with("egazette-") {
        ctx.egazette_html.as_ref()
    } else {
        None
    };
    if let Some(path) = override_dir {
        return Some(if path.is_dir() {
            path.join(fixture)
        } else {
            path.clone()
        });
    }
    ctx.fixture_dir.as_ref().map(|dir| dir.join(fixture))
}

/// Fetch a listing page with retries. Local HTML snapshots bypass the network.
pub fn fetch_page(ctx: &Context, url: &str, fixture: &str) -> Result<FetchPage> {
    if local_html(ctx, fixture).is_some() {
        return fetch_page_with(ctx, &gov_client(ctx.timeout)?, url, fixture, None);
    }
    let http = gov_client(ctx.timeout)?;
    fetch_page_with(ctx, &http, url, fixture, None)
}

/// Fetch a listing page using an existing HTTP client (preserving session cookies).
pub fn fetch_page_with(
    ctx: &Context,
    http: &reqwest::blocking::Client,
    url: &str,
    fixture: &str,
    referer: Option<&str>,
) -> Result<FetchPage> {
    if let Some(path) = local_html(ctx, fixture) {
        let text = fs::read_to_string(&path)
            .with_context(|| format!("local HTML '{}' unavailable for {url}", path.display()))?;
        return Ok(FetchPage {
            text,
            final_url: url.to_string(),
            status: 200,
        });
    }
    let mut last = None;
    for attempt in 1..=ctx.retries {
        let mut req = http.get(url);
        if let Some(ref_url) = referer {
            req = req.header(reqwest::header::REFERER, ref_url);
        }
        match req.send() {
            Ok(response) => {
                let status = response.status().as_u16();
                let final_url = response.url().to_string();
                if response.status().is_success() {
                    return response
                        .text()
                        .context("reading response body")
                        .map(|text| FetchPage {
                            text,
                            final_url,
                            status,
                        });
                }
                last = Some(anyhow!("HTTP {status} for {final_url}"));
            }
            Err(error) => last = Some(error.into()),
        }
        if attempt < ctx.retries {
            std::thread::sleep(ctx.backoff * 2u32.pow((attempt - 1) as u32));
        }
    }
    Err(last.map_or_else(|| anyhow!("no HTTP attempts for {url}"), |error: anyhow::Error| error))
        .with_context(|| format!("GET {url} failed after {} attempts", ctx.retries))
}

/// Optional ASP.NET form lookup (eGazette uses __VIEWSTATE on some listings).
pub fn fetch_form(
    ctx: &Context,
    url: &str,
    fixture: &str,
    fields: &[(&str, &str)],
) -> Result<FetchPage> {
    if local_html(ctx, fixture).is_some() {
        return fetch_page(ctx, url, fixture);
    }
    let mut last = None;
    for attempt in 1..=ctx.retries {
        match gov_client(ctx.timeout)?.post(url).form(fields).send() {
            Ok(response) => {
                let status = response.status().as_u16();
                let final_url = response.url().to_string();
                if response.status().is_success() {
                    return response
                        .text()
                        .context("reading response body")
                        .map(|text| FetchPage {
                            text,
                            final_url,
                            status,
                        });
                }
                last = Some(anyhow!("HTTP {status} for {final_url}"));
            }
            Err(error) => last = Some(error.into()),
        }
        if attempt < ctx.retries {
            std::thread::sleep(ctx.backoff * 2u32.pow((attempt - 1) as u32));
        }
    }
    Err(last.map_or_else(|| anyhow!("no POST attempts for {url}"), |error: anyhow::Error| error))
        .with_context(|| format!("POST {url} failed after {} attempts", ctx.retries))
}

/// Fixture reads bypass retries (a missing fixture is a configuration error).
pub fn fetch_text(ctx: &Context, url: &str, fixture: &str) -> Result<String> {
    fetch_page(ctx, url, fixture).map(|page| page.text)
}

pub fn fetch_bytes(
    ctx: &Context,
    url: &str,
    fixture: &str,
    token: Option<&str>,
    timeout: Duration,
) -> Result<Vec<u8>> {
    if let Some(dir) = &ctx.fixture_dir {
        return fs::read(dir.join(fixture))
            .with_context(|| format!("fixture '{fixture}' unavailable for {url}"));
    }
    let builder = client(timeout)?;
    let mut request = builder.get(url);
    if let Some(token) = token.filter(|t| !t.is_empty()) {
        request = request.bearer_auth(token);
    }
    let mut last = None;
    for attempt in 1..=ctx.retries {
        let sent = request
            .try_clone()
            .ok_or_else(|| anyhow!("unclonable request"))?
            .send();
        let outcome = sent.and_then(|response| response.error_for_status());
        match outcome {
            Ok(response) => {
                return response
                    .bytes()
                    .map(|b| b.to_vec())
                    .context("reading response body")
            }
            Err(error) => {
                last = Some(error);
                if attempt < ctx.retries {
                    std::thread::sleep(ctx.backoff * 2u32.pow((attempt - 1) as u32));
                }
            }
        }
    }
    Err(last.map_or_else(|| anyhow!("no HTTP attempts for {url}"), |e| e.into()))
        .with_context(|| format!("GET {url} failed after {} attempts", ctx.retries))
}

pub fn run(ctx: &Context, sources: Sources) -> SyncReport {
    let mut report = SyncReport {
        generated_at: now(),
        dry_run: ctx.dry_run,
        ..SyncReport::default()
    };

    if sources.hf {
        record(&mut report, ctx, "hf", hf::check(ctx));
    }
    let india_findings = if sources.indiacode {
        let result = indiacode::check_with_findings(ctx, &mut report);
        record_findings(&mut report, ctx, "indiacode", result)
    } else {
        Vec::new()
    };
    let gazette_findings = if sources.egazette {
        let result = egazette::check_with_findings(ctx, &mut report);
        record_findings(&mut report, ctx, "egazette", result)
    } else {
        Vec::new()
    };

    // Non-dry runs persist state even when every source failed.
    if !ctx.dry_run {
        if let Err(error) = update_state(ctx, |_| {}) {
            eprintln!("sync: could not write state: {error:#}");
        }
    }

    // The PR summary reflects this run, after all selected sources finish.
    // Dry runs continue to leave the persistent inbox untouched.
    if !ctx.dry_run {
        if let Err(error) = summary::write(ctx, &report, &india_findings, &gazette_findings) {
            report.partial = true;
            report.warnings.push(Warning::new("summary", format!("{error:#}"), None));
            eprintln!("sync: could not write summary: {error:#}");
        }
    }

    if let Err(error) = write_json(&ctx.paths.report, &report) {
        eprintln!("sync: could not write report: {error:#}");
    }
    report
}

fn record_findings<T>(
    report: &mut SyncReport,
    ctx: &Context,
    name: &str,
    result: Result<(String, Vec<T>)>,
) -> Vec<T> {
    match result {
        Ok((detail, findings)) => {
            record(report, ctx, name, Ok(detail));
            findings
        }
        Err(error) => {
            record(report, ctx, name, Err(error));
            Vec::new()
        }
    }
}

fn record(report: &mut SyncReport, ctx: &Context, name: &str, result: Result<String>) {
    match result {
        Ok(detail) => {
            report.sources.insert(
                name.to_string(),
                SourceOutcome {
                    status: if ctx.dry_run { "dry-run" } else { "ok" }.to_string(),
                    detail,
                },
            );
        }
        Err(error) => {
            report.warnings.push(Warning::new(
                name,
                format!("{error:#}"),
                None,
            ));
            report.sources.insert(
                name.to_string(),
                SourceOutcome {
                    status: "error".to_string(),
                    detail: format!("{error:#}"),
                },
            );
            report.partial = true;
        }
    }
}
