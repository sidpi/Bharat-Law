# BharatLaw Phase 1 — implementation contract

Every crate/app in this repo implements this contract. Do not invent a different shape.

## 1. Layout

```
crates/builder/   Rust — seeds -> deterministic Markdown -> data/laws-repo (git fast-import)
crates/indexer/   Rust — data/laws-repo -> data/laws.db (git2 + rusqlite FTS5)
crates/api/       Rust — data/laws.db -> REST + MCP on :8181
web/              Next.js App Router -> consumes REST API on :8181
data/             generated, git-ignored
```

`cargo xtask dev` order: `builder` -> `indexer` -> start `api` and `web` concurrently.

## 2. Seed fixture format (`crates/builder/seeds/*.json`)

One JSON file per Act. Exact shape:

```json
{
  "act_id": "constitution-of-india",
  "path": "laws/constitution/1950.md",
  "title": "Constitution of India",
  "short_title": "Constitution",
  "aliases": ["COI", "Indian Constitution"],
  "enacted": "1949-11-26",
  "gazette_ref": "...",
  "source_url": "https://www.indiacode.nic.in/...",
  "revisions": [
    {
      "id": "1950-01-26",
      "date": "1950-01-26",
      "message": "Commencement of the Constitution of India",
      "amending_act": "",
      "enforced": "1950-01-26",
      "gazette_ref": "...",
      "bill_url": "",
      "branch": "main",
      "status": "in_force",
      "chapters": [
        {
          "title": "CHAPTER III — FUNDAMENTAL RIGHTS",
          "sections": [
            {
              "number": "19",
              "kind": "Article",
              "heading": "Protection of certain rights regarding freedom of speech, etc.",
              "body": "(1) All citizens shall have the right ...",
              "footnotes": ["Inserted by the Constitution (First Amendment) Act, 1951."]
            }
          ]
        }
      ]
    }
  ]
}
```

- `branch` is `main` or `upcoming`.
- `status` is `in_force`, `upcoming`, or `repealed`.
- `kind` is `Article` (Constitution) or `Section` (everything else).
- `footnotes` may be omitted/empty. `chapters` may contain raw HTML `<table>` inside `body`.
- Each `revisions[]` entry is a **full snapshot** of the Act at that point. The builder emits one git commit per entry.

## 3. Generated Markdown format

```
---
act_id: constitution-of-india
title: Constitution of India
short_title: Constitution
aliases:
  - COI
  - Indian Constitution
enacted: 1949-11-26
enforced: 1950-01-26
status: in_force
amending_act: ""
gazette_ref: "..."
source_url: "..."
---

# Constitution of India

## CHAPTER III — FUNDAMENTAL RIGHTS

<a id="s-19"></a>
### Article 19. Protection of certain rights regarding freedom of speech, etc.

(1) All citizens shall have the right ...

> **[Footnote 1]** Inserted by the Constitution (First Amendment) Act, 1951.
```

Parser rules used by the indexer:
- frontmatter = text between the first two `---` lines; parse `key: value` and `- item` alias lines.
- chapter: line starts with `## `.
- section: line starts with `### ` matching `^(Section|Article)\s+(\S+)\.\s*(.*)$`.
- section anchor is the preceding `<a id="s-N"></a>` line; if absent, derive `s-<number lowercased>`.
- footnotes: lines starting with `> **[Footnote ` belong to the preceding section body.

## 4. Git repository rules (`data/laws-repo`)

- One commit per `revisions[]` entry. Commit message = `message` + a blank line + trailers:
  `Amending-Act:`, `Enforced:`, `Gazette-Ref:`, `Bill-Url:` (always, in that order). Repeals add `Status: repealed`.
- Stream via `git fast-import` stdin with `M 100644 inline <path>` / `D <path>`.
- Author/committer: `BharatLaw Builder <builder@bharatlaw.in>`.
- **Pre-1970 clamp**: any commit timestamp before `1970-01-02T00:00:00+05:30` is written as Unix epoch `66600 +0530`. The true date stays in frontmatter and in the `Date:` trailer (add `Date: <true date>` to every commit message).
- Headers (branches): `main` and `upcoming`. `upcoming` forks from the current `main` tip.
- Generate deterministically: wipe `data/laws-repo` at the start, fixed author/committer time = the event date (clamped), stable sort of seeds by path and revisions by date.
- Repeal = `D <path>` in the repealing commit so `git log -- <path>` keeps history.

## 5. SQLite schema (`data/laws.db`, read-only at query time)

```sql
CREATE TABLE acts (
  act_id TEXT PRIMARY KEY, path TEXT NOT NULL, title TEXT NOT NULL,
  short_title TEXT NOT NULL, enacted TEXT NOT NULL, enforced TEXT NOT NULL,
  status TEXT NOT NULL, branch TEXT NOT NULL, latest_commit TEXT NOT NULL,
  gazette_ref TEXT NOT NULL DEFAULT '', source_url TEXT NOT NULL DEFAULT '',
  amending_act TEXT NOT NULL DEFAULT ''
);
CREATE TABLE aliases (alias TEXT NOT NULL, act_id TEXT NOT NULL, PRIMARY KEY (alias, act_id));
CREATE TABLE revisions (
  commit_sha TEXT PRIMARY KEY, act_id TEXT NOT NULL, branch TEXT NOT NULL,
  enforced_date TEXT NOT NULL DEFAULT '', amending_act TEXT NOT NULL DEFAULT '',
  gazette_ref TEXT NOT NULL DEFAULT '', bill_url TEXT NOT NULL DEFAULT '',
  message TEXT NOT NULL, parent_sha TEXT NOT NULL DEFAULT '',
  commit_date TEXT NOT NULL DEFAULT ''
);
CREATE TABLE sections (
  id TEXT NOT NULL, act_id TEXT NOT NULL, commit_sha TEXT NOT NULL,
  section_num TEXT NOT NULL, heading TEXT NOT NULL, body_md TEXT NOT NULL,
  order_index INTEGER NOT NULL, PRIMARY KEY (commit_sha, id)
);
CREATE TABLE section_revisions (
  act_id TEXT NOT NULL, section_num TEXT NOT NULL, commit_sha TEXT NOT NULL,
  prev_commit_sha TEXT NOT NULL DEFAULT '', change_type TEXT NOT NULL,
  content_hash TEXT NOT NULL
);
CREATE INDEX idx_section_revisions_lookup ON section_revisions(act_id, section_num);
CREATE VIRTUAL TABLE sections_fts USING fts5(
  title, aliases, section_num, heading, body_md, tokenize='porter unicode61'
);
CREATE INDEX idx_revisions_act ON revisions(act_id, commit_date);
CREATE INDEX idx_sections_act_commit ON sections(act_id, commit_sha, order_index);
CREATE INDEX idx_aliases_alias ON aliases(alias);
```

FTS rows: one per section at its latest commit per branch, with `title` = act title, `aliases` = space-joined aliases, and the four section fields.

## 6. REST API shapes

Base URL `http://127.0.0.1:8181`, CORS `*`. All responses JSON.

Reusable objects:

```ts
type Act = {
  act_id: string; path: string; title: string; short_title: string;
  enacted: string; enforced: string; status: string; branch: string;
  latest_commit: string; gazette_ref: string; source_url: string;
  amending_act: string; aliases: string[];
};
type TocItem = { id: string; section_num: string; heading: string; order_index: number };
type Section = { id: string; act_id: string; commit_sha: string; section_num: string;
  heading: string; body_md: string; order_index: number };
type Revision = { commit_sha: string; act_id: string; branch: string;
  enforced_date: string; amending_act: string; gazette_ref: string; bill_url: string;
  message: string; parent_sha: string; commit_date: string };
type WordChange = { op: "equal" | "insert" | "delete"; value: string };
type DiffSection = { section_num: string; heading: string;
  status: "same" | "added" | "removed" | "changed";
  from_body: string; to_body: string; words: WordChange[] };
```

Endpoints:

| Endpoint | Response |
|---|---|
| `GET /api/search?q=&branch=` | `{ query: string, branch: string, results: SearchHit[] }` where `SearchHit = { act_id, path, title, short_title, status, branch, section_num, heading, snippet, match_type: "title"\|"alias"\|"number"\|"fulltext" }` (`section_num`, `heading`, `snippet` may be `""`) |
| `GET /api/acts?status=&branch=&limit=&offset=` | `{ acts: Act[], total, limit, offset }` (limit 1..500, default 200) |
| `GET /api/acts/:actId` | `{ act: Act, toc: TocItem[], sections: Section[], revisions: Revision[] }` (current text) |
| `GET /api/acts/:actId/revisions/:sha` | `{ act: Act, revision: Revision, toc: TocItem[], sections: Section[] }` |
| `GET /api/acts/:actId/diff?from=&to=` | `{ act_id, from: Revision\|null, to: Revision\|null, sections: DiffSection[] }` |
| `GET /api/acts/:actId/sections/:sectionNum/history` | `{ act_id, section_num, revisions: SectionHistoryEntry[] }` — only commits that changed that section, newest first. `SectionHistoryEntry = { commit_sha, prev_commit_sha, change_type, content_hash, enforced_date, amending_act, gazette_ref, message, commit_date, heading, from_body, to_body, words: WordChange[] }` |
| `GET /api/crosswalks/ipc-bns` | `{ mappings: [{ ipc_section, bns_section, topic, notes, ipc_text, bns_text, ipc_act_id, bns_act_id }], total }`. IDs/notes come from `data/crosswalks/ipc-bns.json`; text is hydrated from `laws.db` when the section exists. |
| `GET /api/amendments?branch=&limit=&offset=` | `{ branch, amendments, total, limit, offset }` |
| `GET /healthz` | `{ "ok": true }` |

Current text = sections of the latest revision for that act, preferring `main` over `upcoming`.
Diff alignment: union of section numbers ordered numerically; word diff via `similar::TextDiff::from_words` on `body_md`.

## 7. MCP (`POST /mcp`)

JSON-RPC 2.0, Streamable HTTP (single JSON request -> single JSON response).
- `initialize` -> `{ protocolVersion: <client version or "2025-06-18">, capabilities: { tools: {} }, serverInfo: { name: "bharatlaw", version: "0.1.0" } }`
- `notifications/initialized` -> `202` with no body
- `tools/list` -> four tools with input schemas
- `tools/call` -> `{ content: [{ type: "text", text: "<pretty JSON string>" }], isError?: boolean }`

Tools:
1. `search_indian_laws({ query: string, branch?: "main"|"upcoming" })`
2. `get_act_section({ act_id: string, section_num: string, revision?: string })`
3. `get_amendment_history({ act_id: string, branch?: string })`
4. `diff_act_revisions({ act_id: string, from: string, to: string })`

## 8. Web routes

`/`, `/acts/[actId]`, `/amendments`, `/compare`, `/saved`, `/api-docs`.
Server Components fetch from the REST API with `cache: "no-store"`. Client components handle: instant search, revision selector, clean/diff toggle, per-section history drawer, compare controls, localStorage bookmarks.

Design tokens (CSS variables):
`--paper: #FAF9F6`, `--ink: #1A1A1A`, `--line: #E5E3DC`, `--accent: #8B1E1E`, `--good: #E7F4EA`, `--bad: #FBE9E7`, dark mode `#151514` / `#ECEAE3` / `#34332F`.
Fonts: Newsreader (statutory text), Inter (UI), JetBrains Mono (numbers/refs/SHAs). Reading width `max-width: 70ch`.
