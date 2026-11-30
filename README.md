# BharatLaw

Open-source Indian legislation tracker. Statutes live in a Git repository, one commit per
enactment / amendment / repeal, and a read-only SQLite database serves a fast reading-first
web UI, a REST API and an MCP server.

**Phase 1 only.** Ten seeded Acts (the six foundational cards plus the IT Act, IPC, CrPC and
BNSS) with 19 commits including five constitutional amendments, two IT/RTI amendments, a
repeal pair and an unnotified `upcoming` branch. Full India Code / Parquet ingestion is
Phase 2 and is deliberately not implemented yet.

## Layout

| Path | Purpose |
|---|---|
| `crates/builder` | Seeds → deterministic Markdown → `data/laws-repo` via `git fast-import` |
| `crates/indexer` | `data/laws-repo` → `data/laws.db` via `git2` + bundled SQLite FTS5 |
| `crates/api` | `data/laws.db` → REST + MCP (axum, port 8181) |
| `web` | Next.js App Router frontend (port 3000) |
| `docs/ARCHITECTURE.md` | Authoritative data/API contract |

## Quick start

All commands go through the cross-platform `xtask` runner (no make, bash or PowerShell
setup; the same command works in a PowerShell terminal and in Linux CI):

```sh
cargo xtask fetch   # download Central + Bihar Parquet (needs HF_TOKEN if missing)
cargo xtask build   # Central + Bihar Parquet + overlays -> data/laws-repo, then data/laws.db
cargo xtask dev     # API on :8181 and Next.js on :3000, concurrently
cargo xtask test    # cargo test --workspace + production Playwright smoke suite
```

`xtask` loads the Visual Studio Build Tools environment on Windows itself when the C-backed
crates need it. Then open <http://127.0.0.1:3000>. API docs: <http://127.0.0.1:3000/api-docs>.

Before the first build, fetch the gated dataset (set `HF_TOKEN`):

```sh
cargo xtask fetch
```

Bihar State Acts are ingested under `laws/states/br/<year>/<act_number>.md` with IDs like
`br-2016-20`; PDF-only Acts (no extracted sections) remain present with `has_text: false`.
`data/act-redirects.json` permanently maps locked slug IDs to canonical IDs so citations
survive later upgrades.

Fast seed-only CI path, without the corpus:

```sh
cargo run -p builder
cargo run -p indexer
```

`data/ingestion-report.json` records counts, schema columns, deterministic slug fallbacks,
path collisions, DB size and measured FTS5 latency. The smoke suite writes screenshots to
`tmp/screenshots/`.

The Constitution is reconstructed declaratively from
`data/history/constitution/base-1950.json` plus 12 typed patch files in
`data/history/constitution/amendments/`. `cargo xtask build` replays them in enforcement
order into 13 commits (base + 12 amendments); `expected-modern.json` pins the verified head
text and fails the build on any drift. Add `--write-expected` to `cargo run -p builder --`
only when intentionally updating that baseline.

## Phase 3B — sync, verification and publishing

```sh
cargo xtask sync --source all --dry-run   # inspect upstreams without writing state or rebuilding
cargo xtask sync --source hf              # apply changed Parquet blobs and rebuild
cargo xtask verify-corpus                 # registry, redirects, patch replay, DB sanity
cargo xtask publish-check                 # alias for verify-corpus
```

`crates/sync` keeps its cursor in `data/sync-state.json`, writes reviewable findings to
`data/sync-inbox/`, and records partial-source warnings in `data/sync-report.json`. It uses a
cookie-backed browser-like HTTP session with 10-hop redirect following, and bootstraps the
eGazette `/(S(...))/` session from `default.aspx` before reading Part II §1/§3 listings.

For NIC WAF / 403 environments, use the Playwright fallback:

```sh
cargo xtask sync --via-playwright --source all --dry-run
```

`web/scripts/fetch-gov-listings.mjs` renders the four listing pages in headless Chromium and
saves snapshots to `tmp/sync-cache/`; `--indiacode-html <path>` and `--egazette-html <path>`
feed those snapshots directly to the parsers. Set `SYNC_FIXTURE_DIR` to exercise them
entirely offline with unit-test fixtures. Two workflows live in `.github/workflows/`:
`sync-check.yml` opens/updates a legislation-update PR, and `publish-artifacts.yml` publishes
the rolling `latest-data` release.

Required GitHub repository secrets: **`HF_TOKEN`** (read access to the gated
`vaquill/open-india-law` dataset). Optional: **`LAWS_REPO_URL`** and **`LAWS_REPO_TOKEN`**
for pushing the generated `laws-repo` branches to a separate repository; when either is
unset the publishing job skips that step and stays green.

## Sources and disclaimer

The full Central Acts corpus comes from
[vaquill/open-india-law](https://huggingface.co/datasets/vaquill/open-india-law), licensed
**CC BY 4.0**; its rows attribute the Legislative Department, Ministry of Law and Justice
(India Code). Curated seed fixtures and historical overlays remain illustrative. Primary
sources are [India Code](https://www.indiacode.nic.in/) and
[The Gazette of India](https://egazette.gov.in/). The Gazette of India is the authoritative
text. This project is not legal advice.

Licensed MIT.
