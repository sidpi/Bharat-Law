# BharatLaw

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

Open-source, reading-first tracker for Indian legislation. Every statute is stored as Git
history — one commit per enactment, amendment or repeal — and a read-only SQLite index serves
the web UI, REST API and MCP server.

**Repository:** <https://github.com/sidpi/Bharat-Law>  
**Live Demo:** <https://law-ten-lilac.vercel.app>

## What you get

- **1,867 Acts / 1,883 commits** in the current snapshot: 1,569 Central Acts, 297 Bihar State
  Acts and a 13-commit reconstruction of the Constitution.
- **Reading-first UI** at <http://localhost:3000>: act text, table of contents, revision
  selector, per-section history, word-level diffs and instant search.
- **Search** that ranks by weighted BM25 and statutory authority (Constitution > Central >
  State), understands citations like `Article 21`, `BNS 103` and `45 of 2023`, and highlights
  the matched clause. Filter with `?jurisdiction=all|central|constitution|br`.
- **REST + MCP** on port 8181: `/api/search`, `/api/acts`, `/api/amendments`, `/api/crosswalks/ipc-bns`,
  `/api/aliases/resolve` and `POST /mcp` (`search_indian_laws`, `get_act_section`, …). See
  `/api-docs` on the web app.
- **Permanent redirects**: `data/act-redirects.json` keeps old slugs and act-number shortcuts
  (e.g. `bns`, `2023-45`, `constitution-of-india`) working forever.

## Quick start

All commands go through the cross-platform `xtask` runner — no Make, Bash or PowerShell setup;
the same command works in a terminal and in Linux CI.

```sh
cargo xtask fetch   # download Central + Bihar Parquet (needs HF_TOKEN if missing)
cargo xtask build   # Parquet + overlays -> data/laws-repo, then data/laws.db
cargo xtask dev     # API on :8181 and Next.js on :3000
cargo xtask test    # cargo test --workspace + production Playwright smoke suite
```

`xtask` loads the Visual Studio Build Tools environment on Windows when the C-backed crates
need it. Open <http://localhost:3000> and <http://localhost:8181/healthz>.

`fetch` needs a read token for the gated
[vaquill/open-india-law](https://huggingface.co/datasets/vaquill/open-india-law) dataset as
`HF_TOKEN`; it writes both Parquet files to `data/raw/`. For a fast seed-only build without the
corpus, run `cargo run -p builder` then `cargo run -p indexer`.

## Layout

| Path | Purpose |
|---|---|
| `crates/builder` | Parquet + seeds → deterministic Markdown → `data/laws-repo` via `git fast-import` |
| `crates/indexer` | `data/laws-repo` → `data/laws.db` via `git2` + bundled SQLite FTS5 |
| `crates/api` | `data/laws.db` → REST + MCP (axum, port 8181) |
| `crates/sync` | Upstream checks and partial updates (India Code, eGazette, Hugging Face) |
| `crates/xtask` | `fetch` / `build` / `dev` / `test` / `sync` / `verify-corpus` |
| `web` | Next.js App Router frontend (port 3000) |
| `data/` | Corpus, aliases, redirects, act registry, ingestion report |
| `docs/ARCHITECTURE.md` | Authoritative data/API contract |

Bihar Acts live at `laws/states/br/<year>/<act_number>.md` with IDs such as `br-2016-20`;
PDF-only Acts with no extracted sections are still emitted with `has_text: false`. Pre-1970
dates are clamped to keep Git history valid. `data/ingestion-report.json` records per-source
counts, collisions, DB size and measured FTS latency.

The Constitution is reconstructed declaratively from
`data/history/constitution/base-1950.json` plus 12 typed patches; `expected-modern.json` pins
the verified head text and fails the build on drift. Use `--write-expected` only when
intentionally updating that baseline.

## Verification and sync

```sh
cargo xtask verify-corpus                 # registry, redirects, patch replay, DB sanity
cargo xtask sync --source all --dry-run   # inspect upstreams without writing state
cargo xtask sync --source hf              # apply changed Parquet blobs and rebuild
```

`crates/sync` keeps its cursor in `data/sync-state.json`, writes findings to `data/sync-inbox/`
and partial-source warnings to `data/sync-report.json`. It uses a cookie-backed browser-like
HTTP session with eGazette `/(S(...))/` session bootstrapping, and falls back to Playwright
for WAF-blocked listings:

```sh
cargo xtask sync --via-playwright --dry-run
```

`web/scripts/fetch-gov-listings.mjs` writes snapshots to `tmp/sync-cache/`; set
`SYNC_FIXTURE_DIR` to exercise the parsers fully offline. CI workflows in `.github/workflows/`
run sync checks and publish the rolling `latest-data` release. Required repository secret:
**`HF_TOKEN`**. Optional: `LAWS_REPO_URL` / `LAWS_REPO_TOKEN` to push generated branches
elsewhere.

## Sources and disclaimer

The Central and Bihar corpora come from
[vaquill/open-india-law](https://huggingface.co/datasets/vaquill/open-india-law), licensed
**CC BY 4.0**; rows attribute the Legislative Department, Ministry of Law and Justice (India
Code). Curated seed fixtures and historical overlays are illustrative. Primary sources are
[India Code](https://www.indiacode.nic.in/) and [The Gazette of India](https://egazette.gov.in/);
the Gazette is the authoritative text. **This project is not legal advice.**

## License

MIT — see [LICENSE](LICENSE). The upstream dataset remains CC BY 4.0 and is not relicensed.
