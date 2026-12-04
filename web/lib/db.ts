import { Pool } from "pg";
import { diffWords } from "diff";
import type {
  Act,
  ActDetailResponse,
  ActsResponse,
  AmendmentsResponse,
  CrosswalkPair,
  CrosswalkResponse,
  DiffResponse,
  DiffSection,
  Revision,
  RevisionResponse,
  SearchHit,
  SearchResponse,
  Section,
  SectionHistoryEntry,
  SectionHistoryResponse,
  TocItem,
  WordChange,
} from "./types";
import crosswalkJson from "./data/crosswalks/ipc-bns.json";
import redirectsJson from "./data/act-redirects.json";
import { parseDatabaseTarget, warnOnCrossEnvironmentUse } from "./db-guard";

const ACT_COLS =
  "act_id, path, title, short_title, enacted, enforced, status, branch, latest_commit, gazette_ref, source_url, amending_act";
const REV_COLS =
  "commit_sha, act_id, branch, enforced_date, amending_act, gazette_ref, bill_url, message, parent_sha, commit_date";

const globalForPg = globalThis as unknown as { __bharatlawPool?: Pool };

function resolveConnectionString(): string {
  const connectionString =
    process.env.DATABASE_URL ||
    process.env.POSTGRES_URL ||
    process.env.POSTGRES_PRISMA_URL;
  if (!connectionString) {
    throw new Error(
      "No Postgres connection string configured (set DATABASE_URL or POSTGRES_URL)",
    );
  }
  return connectionString;
}

function getPool(): Pool {
  if (!globalForPg.__bharatlawPool) {
    const connectionString = resolveConnectionString();
    const target = parseDatabaseTarget(connectionString);
    warnOnCrossEnvironmentUse(target);
    globalForPg.__bharatlawPool = new Pool({
      connectionString,
      ssl: target.isLocal ? false : { rejectUnauthorized: false },
      max: 10,
    });
  }
  return globalForPg.__bharatlawPool;
}

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

export function isHi(lang?: string | null): boolean {
  return (lang ?? "").toLowerCase() === "hi";
}

function nonEmpty(val: unknown): string | undefined {
  return typeof val === "string" && val.length > 0 ? val : undefined;
}

export function wordDiff(from: string, to: string): WordChange[] {
  return diffWords(from, to).map((part) => ({
    op: part.added ? "insert" : part.removed ? "delete" : "equal",
    value: part.value,
  }));
}

function rowToAct(r: Record<string, unknown>, aliases: string[] = []): Act {
  return {
    act_id: String(r.act_id ?? ""),
    path: String(r.path ?? ""),
    title: String(r.title ?? ""),
    short_title: String(r.short_title ?? ""),
    enacted: String(r.enacted ?? ""),
    enforced: String(r.enforced ?? ""),
    status: String(r.status ?? ""),
    branch: String(r.branch ?? ""),
    latest_commit: String(r.latest_commit ?? ""),
    gazette_ref: String(r.gazette_ref ?? ""),
    source_url: String(r.source_url ?? ""),
    amending_act: String(r.amending_act ?? ""),
    aliases,
  };
}

function rowToRevision(r: Record<string, unknown>): Revision {
  return {
    commit_sha: String(r.commit_sha ?? ""),
    act_id: String(r.act_id ?? ""),
    branch: String(r.branch ?? ""),
    enforced_date: String(r.enforced_date ?? ""),
    amending_act: String(r.amending_act ?? ""),
    gazette_ref: String(r.gazette_ref ?? ""),
    bill_url: String(r.bill_url ?? ""),
    message: String(r.message ?? ""),
    parent_sha: String(r.parent_sha ?? ""),
    commit_date: String(r.commit_date ?? ""),
  };
}

function rowToSection(r: Record<string, unknown>): Section {
  return {
    id: String(r.id ?? ""),
    act_id: String(r.act_id ?? ""),
    commit_sha: String(r.commit_sha ?? ""),
    section_num: String(r.section_num ?? ""),
    heading: String(r.heading ?? ""),
    body_md: String(r.body_md ?? ""),
    order_index: Number(r.order_index ?? 0),
  };
}

export function buildToc(sections: Section[]): TocItem[] {
  return sections.map((s) => ({
    id: s.id,
    section_num: s.section_num,
    heading: s.heading,
    order_index: s.order_index,
  }));
}

async function loadAliasesMap(actIds: string[]): Promise<Map<string, string[]>> {
  const map = new Map<string, string[]>();
  if (actIds.length === 0) return map;
  const pool = getPool();
  const res = await pool.query(
    "SELECT act_id, alias FROM aliases WHERE act_id = ANY($1) ORDER BY alias",
    [actIds],
  );
  for (const row of res.rows) {
    const id = String(row.act_id);
    const list = map.get(id) ?? [];
    list.push(String(row.alias));
    map.set(id, list);
  }
  return map;
}

export async function loadAct(actId: string): Promise<Act | null> {
  const pool = getPool();
  const res = await pool.query(
    `SELECT ${ACT_COLS} FROM acts WHERE act_id = $1`,
    [actId],
  );
  if (res.rows.length === 0) return null;
  const aliases = await loadAliasesMap([actId]);
  return rowToAct(res.rows[0], aliases.get(actId) ?? []);
}

export async function loadActs(
  status?: string | null,
  branch?: string | null,
  limit = 200,
  offset = 0,
  lang = "en",
): Promise<ActsResponse> {
  const pool = getPool();
  const clauses: string[] = ["1=1"];
  const params: unknown[] = [];

  if (status) {
    params.push(status);
    clauses.push(`status = $${params.length}`);
  }
  if (branch) {
    params.push(branch);
    clauses.push(`branch = $${params.length}`);
  }

  const whereSql = clauses.join(" AND ");
  const countRes = await pool.query(
    `SELECT COUNT(*)::int AS total FROM acts WHERE ${whereSql}`,
    params,
  );
  const total = Number(countRes.rows[0]?.total ?? 0);

  const listParams = [...params, limit, offset];
  const res = await pool.query(
    `SELECT ${ACT_COLS} FROM acts WHERE ${whereSql} ORDER BY title, act_id LIMIT $${listParams.length - 1} OFFSET $${listParams.length}`,
    listParams,
  );

  const actIds = res.rows.map((r) => String(r.act_id));
  const aliasesMap = await loadAliasesMap(actIds);
  const acts = res.rows.map((r) =>
    rowToAct(r, aliasesMap.get(String(r.act_id)) ?? []),
  );

  let fallback_to_en = false;
  if (isHi(lang)) {
    fallback_to_en = !(await localizeActs(acts));
  }

  return {
    acts,
    limit,
    offset,
    total,
    lang,
    fallback_to_en,
  };
}

export async function loadRevisions(actId: string): Promise<Revision[]> {
  const pool = getPool();
  const res = await pool.query(
    `SELECT ${REV_COLS} FROM revisions WHERE act_id = $1 ORDER BY commit_date DESC, commit_sha DESC`,
    [actId],
  );
  return res.rows.map(rowToRevision);
}

export async function loadRevision(
  actId: string,
  sha: string,
): Promise<Revision | null> {
  const pool = getPool();
  const res = await pool.query(
    `SELECT ${REV_COLS} FROM revisions WHERE act_id = $1 AND commit_sha = $2`,
    [actId, sha],
  );
  if (res.rows.length === 0) return null;
  return rowToRevision(res.rows[0]);
}

export async function latestCommitSha(actId: string): Promise<string | null> {
  const pool = getPool();
  const res = await pool.query(
    "SELECT commit_sha FROM revisions WHERE act_id = $1 ORDER BY (branch = 'main') DESC, commit_date DESC, commit_sha DESC LIMIT 1",
    [actId],
  );
  return res.rows[0]?.commit_sha ? String(res.rows[0].commit_sha) : null;
}

export async function loadSections(
  actId: string,
  sha: string,
): Promise<Section[]> {
  const pool = getPool();
  const res = await pool.query(
    "SELECT id, act_id, commit_sha, section_num, heading, body_md, order_index FROM sections WHERE act_id = $1 AND commit_sha = $2 ORDER BY order_index, id",
    [actId, sha],
  );
  return res.rows.map(rowToSection);
}

export async function getActDetail(
  actId: string,
  lang = "en",
): Promise<ActDetailResponse> {
  const act = await loadAct(actId);
  if (!act) {
    throw new ApiError(404, `Act '${actId}' not found`);
  }
  const sha = (await latestCommitSha(actId)) ?? act.latest_commit;
  const sections = await loadSections(actId, sha);
  const revisions = await loadRevisions(actId);

  let fallback_to_en = false;
  if (isHi(lang)) {
    const okAct = await localizeActs([act]);
    const okSec = await localizeSections(actId, sections);
    const okRev = await localizeRevisions(revisions);
    fallback_to_en = !(okAct && okSec && okRev);
  }

  return {
    act,
    toc: buildToc(sections),
    sections,
    revisions,
    lang,
    fallback_to_en,
  };
}

export async function getRevisionDetail(
  actId: string,
  sha: string,
  lang = "en",
): Promise<RevisionResponse> {
  const act = await loadAct(actId);
  if (!act) {
    throw new ApiError(404, `Act '${actId}' not found`);
  }
  const revision = await loadRevision(actId, sha);
  if (!revision) {
    throw new ApiError(404, `Revision '${sha}' not found for act '${actId}'`);
  }
  const sections = await loadSections(actId, sha);

  let fallback_to_en = false;
  if (isHi(lang)) {
    const okAct = await localizeActs([act]);
    const okRev = await localizeRevisions([revision]);
    const okSec = await localizeSections(actId, sections);
    fallback_to_en = !(okAct && okRev && okSec);
  }

  return {
    act,
    revision,
    toc: buildToc(sections),
    sections,
    lang,
    fallback_to_en,
  };
}

// ---------------------------------------------------------------------------
// Diff & Section History

function naturalCmp(a: string, b: string): number {
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    const ca = a[i];
    const cb = b[j];
    const da = ca >= "0" && ca <= "9";
    const db = cb >= "0" && cb <= "9";
    if (da && db) {
      let ei = i;
      while (ei < a.length && a[ei] >= "0" && a[ei] <= "9") ei++;
      let ej = j;
      while (ej < b.length && b[ej] >= "0" && b[ej] <= "9") ej++;
      const na = BigInt(a.slice(i, ei));
      const nb = BigInt(b.slice(j, ej));
      if (na < nb) return -1;
      if (na > nb) return 1;
      i = ei;
      j = ej;
    } else {
      if (ca < cb) return -1;
      if (ca > cb) return 1;
      i++;
      j++;
    }
  }
  return a.length - b.length;
}

export async function diffAct(
  actId: string,
  fromSha: string,
  toSha: string,
  lang = "en",
): Promise<DiffResponse> {
  const [fromRev, toRev, fromSecs, toSecs] = await Promise.all([
    loadRevision(actId, fromSha),
    loadRevision(actId, toSha),
    loadSections(actId, fromSha),
    loadSections(actId, toSha),
  ]);

  const fromMap = new Map<string, { heading: string; body: string }>();
  for (const s of fromSecs) {
    fromMap.set(s.section_num, { heading: s.heading, body: s.body_md });
  }
  const toMap = new Map<string, { heading: string; body: string }>();
  for (const s of toSecs) {
    toMap.set(s.section_num, { heading: s.heading, body: s.body_md });
  }

  const numSet = new Set<string>([...fromMap.keys(), ...toMap.keys()]);
  const numbers = Array.from(numSet).sort(naturalCmp);

  const sections: DiffSection[] = numbers.map((num) => {
    const f = fromMap.get(num);
    const t = toMap.get(num);
    if (f && t) {
      const status = f.body === t.body ? "same" : "changed";
      const words = status === "changed" ? wordDiff(f.body, t.body) : [];
      return {
        section_num: num,
        heading: t.heading,
        status,
        from_body: f.body,
        to_body: t.body,
        words,
      };
    }
    if (!f && t) {
      return {
        section_num: num,
        heading: t.heading,
        status: "added",
        from_body: "",
        to_body: t.body,
        words: [],
      };
    }
    return {
      section_num: num,
      heading: f!.heading,
      status: "removed",
      from_body: f!.body,
      to_body: "",
      words: [],
    };
  });

  const response: DiffResponse = {
    act_id: actId,
    from: fromRev,
    to: toRev,
    sections,
    lang,
    fallback_to_en: false,
  };

  if (isHi(lang)) {
    response.fallback_to_en = !(await localizeDiff(response, fromSha, toSha));
  }

  return response;
}

export async function sectionHistory(
  actId: string,
  sectionNum: string,
  lang = "en",
): Promise<SectionHistoryResponse> {
  const pool = getPool();
  const res = await pool.query(
    `SELECT sr.commit_sha, sr.prev_commit_sha, sr.change_type, sr.content_hash,
            COALESCE(r.enforced_date, '') AS enforced_date,
            COALESCE(r.amending_act, '') AS amending_act,
            COALESCE(r.gazette_ref, '') AS gazette_ref,
            COALESCE(r.message, '') AS message,
            COALESCE(r.commit_date, '') AS commit_date
     FROM section_revisions sr
     LEFT JOIN revisions r ON r.commit_sha = sr.commit_sha
     WHERE sr.act_id = $1 AND sr.section_num = $2
     ORDER BY COALESCE(r.commit_date, '') DESC, sr.commit_sha DESC`,
    [actId, sectionNum],
  );

  const shas = new Set<string>();
  for (const row of res.rows) {
    if (row.commit_sha) shas.add(String(row.commit_sha));
    if (row.prev_commit_sha) shas.add(String(row.prev_commit_sha));
  }

  const textMap = new Map<
    string,
    { heading: string; body_md: string; body_md_hi: string | null }
  >();
  if (shas.size > 0) {
    const secRes = await pool.query(
      "SELECT commit_sha, heading, body_md, body_md_hi FROM sections WHERE act_id = $1 AND section_num = $2 AND commit_sha = ANY($3)",
      [actId, sectionNum, Array.from(shas)],
    );
    for (const r of secRes.rows) {
      textMap.set(String(r.commit_sha), {
        heading: String(r.heading ?? ""),
        body_md: String(r.body_md ?? ""),
        body_md_hi: nonEmpty(r.body_md_hi) ?? null,
      });
    }
  }

  let fallback_to_en = false;
  const hi = isHi(lang);

  const revisions: SectionHistoryEntry[] = res.rows.map((row) => {
    const sha = String(row.commit_sha ?? "");
    const prevSha = String(row.prev_commit_sha ?? "");
    const cur = textMap.get(sha);
    const prev = prevSha ? textMap.get(prevSha) : undefined;
    const heading = cur?.heading ?? "";
    let toBody = cur?.body_md ?? "";
    const fromBody = prev?.body_md ?? "";

    const entry: SectionHistoryEntry = {
      commit_sha: sha,
      prev_commit_sha: prevSha,
      change_type: String(row.change_type ?? ""),
      content_hash: String(row.content_hash ?? ""),
      enforced_date: String(row.enforced_date ?? ""),
      amending_act: String(row.amending_act ?? ""),
      gazette_ref: String(row.gazette_ref ?? ""),
      message: String(row.message ?? ""),
      commit_date: String(row.commit_date ?? ""),
      heading,
      from_body: fromBody,
      to_body: toBody,
      words: wordDiff(fromBody, toBody),
    };

    if (hi) {
      if (cur?.body_md_hi) {
        entry.to_body_hi = cur.body_md_hi;
        entry.to_body = cur.body_md_hi;
        entry.words = wordDiff(entry.from_body, entry.to_body);
      } else {
        fallback_to_en = true;
      }
    }

    return entry;
  });

  return {
    act_id: actId,
    section_num: sectionNum,
    revisions,
    lang,
    fallback_to_en,
  };
}

export async function loadAmendments(
  branch = "main",
  limit = 200,
  offset = 0,
  lang = "en",
): Promise<AmendmentsResponse> {
  const pool = getPool();
  const countRes = await pool.query(
    "SELECT COUNT(*)::int AS total FROM revisions WHERE branch = $1",
    [branch],
  );
  const total = Number(countRes.rows[0]?.total ?? 0);

  const res = await pool.query(
    `SELECT ${REV_COLS} FROM revisions WHERE branch = $1 ORDER BY commit_date DESC, commit_sha DESC LIMIT $2 OFFSET $3`,
    [branch, limit, offset],
  );
  const amendments = res.rows.map(rowToRevision);

  let fallback_to_en = false;
  if (isHi(lang)) {
    fallback_to_en = !(await localizeRevisions(amendments));
  }

  return {
    branch,
    amendments,
    limit,
    offset,
    total,
    lang,
    fallback_to_en,
  };
}

// ---------------------------------------------------------------------------
// Crosswalks

type CrosswalkSourceItem = {
  ipc_section: string;
  bns_section: string;
  topic: string;
  notes: string;
};

function normalizeSectionNum(value: string): string {
  let v = value.trim();
  if (v.slice(0, 8).toLowerCase() === "section ") {
    v = v.slice(8);
  }
  return v.trim().replace(/\.+$/, "").trim();
}

function sourceLabel(actId: string): "parquet" | "seed" {
  return actId.startsWith("ind-") ? "parquet" : "seed";
}

async function crosswalkActId(
  code: string,
  titlePart: string,
): Promise<string> {
  const pool = getPool();
  const aliasRes = await pool.query(
    "SELECT act_id FROM aliases WHERE UPPER(alias) = UPPER($1) ORDER BY act_id LIMIT 1",
    [code],
  );
  if (aliasRes.rows[0]?.act_id) return String(aliasRes.rows[0].act_id);

  const idRes = await pool.query(
    "SELECT act_id FROM acts WHERE LOWER(act_id) = LOWER($1) LIMIT 1",
    [code],
  );
  if (idRes.rows[0]?.act_id) return String(idRes.rows[0].act_id);

  const titleRes = await pool.query(
    `SELECT a.act_id FROM acts a LEFT JOIN sections s ON s.act_id = a.act_id
     WHERE a.title ILIKE $1 GROUP BY a.act_id ORDER BY COUNT(s.id) DESC, a.act_id LIMIT 1`,
    [`%${titlePart}%`],
  );
  return titleRes.rows[0]?.act_id ? String(titleRes.rows[0].act_id) : "";
}

async function loadActSectionTextMap(
  actId: string,
): Promise<Map<string, { body: string; bodyHi?: string }>> {
  const map = new Map<string, { body: string; bodyHi?: string }>();
  if (!actId) return map;
  const pool = getPool();
  const res = await pool.query(
    "SELECT section_num, body_md, body_md_hi FROM sections WHERE act_id = $1",
    [actId],
  );
  for (const r of res.rows) {
    const key = normalizeSectionNum(String(r.section_num ?? ""));
    const existing = map.get(key);
    const body = String(r.body_md ?? "");
    const bodyHi = nonEmpty(r.body_md_hi);
    if (!existing || (!existing.bodyHi && bodyHi)) {
      map.set(key, { body: existing?.body || body, bodyHi: bodyHi ?? existing?.bodyHi });
    }
  }
  return map;
}

export async function loadCrosswalk(lang = "en"): Promise<CrosswalkResponse> {
  const source = crosswalkJson as CrosswalkSourceItem[];
  const [ipcActId, bnsActId] = await Promise.all([
    crosswalkActId("IPC", "Indian Penal Code"),
    crosswalkActId("BNS", "Bharatiya Nyaya Sanhita"),
  ]);

  const [ipcMap, bnsMap] = await Promise.all([
    loadActSectionTextMap(ipcActId),
    loadActSectionTextMap(bnsActId),
  ]);

  const hi = isHi(lang);
  let fallback_to_en = false;

  const mappings: CrosswalkPair[] = source.map((m) => {
    const ipcEntry = ipcMap.get(normalizeSectionNum(m.ipc_section));
    const bnsEntry = bnsMap.get(normalizeSectionNum(m.bns_section));

    let ipcText = ipcEntry?.body ?? "";
    let bnsText = bnsEntry?.body ?? "";

    if (hi) {
      if (ipcEntry?.bodyHi) {
        ipcText = ipcEntry.bodyHi;
      } else {
        fallback_to_en = true;
      }
      if (bnsEntry?.bodyHi) {
        bnsText = bnsEntry.bodyHi;
      } else {
        fallback_to_en = true;
      }
    }

    return {
      ipc_section: m.ipc_section,
      bns_section: m.bns_section,
      topic: m.topic,
      notes: m.notes,
      ipc_text: ipcText,
      bns_text: bnsText,
      ipc_act_id: ipcActId,
      bns_act_id: bnsActId,
      ipc_source: sourceLabel(ipcActId),
      bns_source: sourceLabel(bnsActId),
    };
  });

  return {
    mappings,
    total: mappings.length,
    lang,
    fallback_to_en,
  };
}

// ---------------------------------------------------------------------------
// Aliases & Redirects

export async function resolveAliasDb(alias: string): Promise<string | null> {
  const pool = getPool();
  const res = await pool.query(
    "SELECT act_id FROM aliases WHERE LOWER(alias) = LOWER($1) ORDER BY act_id LIMIT 1",
    [alias],
  );
  return res.rows[0]?.act_id ? String(res.rows[0].act_id) : null;
}

function resolveRedirect(alias: string): string | null {
  const doc = redirectsJson as {
    redirects?: Array<{ from_id?: string; to_id?: string }>;
  };
  const rows = doc.redirects ?? [];
  let current = alias;
  for (let i = 0; i < 10; i++) {
    const match = rows.find(
      (r) => r.from_id && r.from_id.toLowerCase() === current.toLowerCase(),
    );
    if (match?.to_id && match.to_id.toLowerCase() !== current.toLowerCase()) {
      current = match.to_id;
    } else {
      break;
    }
  }
  return current.toLowerCase() === alias.toLowerCase() ? null : current;
}

export async function resolveAliasFull(alias: string): Promise<string> {
  const fromDb = await resolveAliasDb(alias);
  if (fromDb) return fromDb;
  return resolveRedirect(alias) ?? "";
}

// ---------------------------------------------------------------------------
// Search

function likePattern(q: string): string {
  const escaped = q.replace(/\\/g, "\\\\").replace(/%/g, "\\%").replace(/_/g, "\\_");
  return `%${escaped}%`;
}

function actNumberPath(q: string): string | null {
  const trimmed = q.trim();
  const isDigits = (s: string) => s.length > 0 && /^\d+$/.test(s);
  let num = "";
  let year = "";
  const ofIdx = trimmed.indexOf(" of ");
  if (ofIdx !== -1) {
    num = trimmed.slice(0, ofIdx).trim();
    year = trimmed.slice(ofIdx + 4).trim();
  } else {
    const slashIdx = trimmed.indexOf("/");
    if (slashIdx !== -1) {
      year = trimmed.slice(0, slashIdx).trim();
      num = trimmed.slice(slashIdx + 1).trim();
    }
  }
  if (isDigits(num) && year.length === 4 && isDigits(year)) {
    return `%/${year}/${num}.md%`;
  }
  return null;
}

function ftsTokens(q: string): string[] {
  return q
    .split(/[^a-zA-Z0-9\u0900-\u097F]+/)
    .filter((t) => t.length > 0);
}

function actInJurisdiction(actId: string, jurisdiction: string): boolean {
  switch (jurisdiction) {
    case "central":
      return !actId.startsWith("constitution-") && !actId.startsWith("br-");
    case "constitution":
      return actId.startsWith("constitution-");
    case "br":
    case "bihar":
      return actId.startsWith("br-");
    default:
      return true;
  }
}

function jurisdictionFilterSql(jurisdiction: string): string | null {
  switch (jurisdiction) {
    case "central":
      return "a.act_id NOT LIKE 'constitution-%' AND a.act_id NOT LIKE 'br-%'";
    case "constitution":
      return "a.act_id LIKE 'constitution-%'";
    case "br":
    case "bihar":
      return "a.act_id LIKE 'br-%'";
    default:
      return null;
  }
}

function applyFilters(
  clauses: string[],
  params: unknown[],
  branch?: string | null,
  jurisdiction = "all",
) {
  if (branch) {
    params.push(branch);
    clauses.push(`a.branch = $${params.length}`);
  }
  const jFilter = jurisdictionFilterSql(jurisdiction);
  if (jFilter) {
    clauses.push(jFilter);
  }
}

function authorityFactor(
  actId: string,
  status: string,
  namedActs: Set<string>,
): number {
  const base = actId.startsWith("constitution-")
    ? 1.35
    : actId.startsWith("br-")
      ? 1.0
      : 1.1;
  if (status.toLowerCase() === "repealed" && !namedActs.has(actId)) {
    return base * 0.65;
  }
  return base;
}

function snippet(body: string): string {
  const flat = body.trim().split(/\s+/).join(" ");
  if (flat.length <= 280) return flat;
  return `${flat.slice(0, 279)}…`;
}

async function actPointer(
  q: string,
): Promise<{ actId: string; section: string | null } | null> {
  const pool = getPool();

  let direct = await resolveAliasDb(q);
  if (!direct) {
    const pathPat = actNumberPath(q);
    if (pathPat) {
      const res = await pool.query(
        "SELECT act_id FROM acts WHERE path LIKE $1 ESCAPE '\\' LIMIT 1",
        [pathPat],
      );
      direct = res.rows[0]?.act_id ? String(res.rows[0].act_id) : null;
    }
  }
  if (!direct) {
    const res = await pool.query(
      "SELECT act_id FROM acts WHERE LOWER(title) = LOWER($1) OR LOWER(short_title) = LOWER($1) LIMIT 1",
      [q],
    );
    direct = res.rows[0]?.act_id ? String(res.rows[0].act_id) : null;
  }
  if (direct) {
    return { actId: direct, section: null };
  }

  const words = q.trim().split(/\s+/);
  if (words.length < 2) return null;

  const section = words[words.length - 1].replace(/^[^a-zA-Z0-9]+|[^a-zA-Z0-9]+$/g, "");
  if (!/\d/.test(section)) return null;

  const prefix = words.slice(0, -1).join(" ");
  const lowerPrefix = prefix.toLowerCase();
  let actId: string | null = null;

  if (lowerPrefix === "article" || lowerPrefix === "art") {
    actId = "constitution-1950";
  } else {
    actId = await resolveAliasDb(prefix);
    if (!actId) {
      const res = await pool.query(
        "SELECT act_id FROM acts WHERE LOWER(title) = LOWER($1) OR LOWER(short_title) = LOWER($1) LIMIT 1",
        [prefix],
      );
      actId = res.rows[0]?.act_id ? String(res.rows[0].act_id) : null;
    }
  }

  return actId ? { actId, section } : null;
}

type RankedHit = { hit: SearchHit; score: number };

function priority(matchType: string): number {
  switch (matchType) {
    case "section":
    case "act":
      return 0;
    case "title":
      return 1;
    case "alias":
      return 2;
    case "number":
      return 3;
    default:
      return 4;
  }
}

export async function searchIn(
  query: string,
  branch?: string | null,
  jurisdiction = "all",
  lang = "en",
): Promise<SearchResponse> {
  const q = query.trim();
  if (!q) {
    return {
      query,
      branch: branch ?? "",
      results: [],
      lang,
      fallback_to_en: false,
    };
  }

  const pool = getPool();
  const hits: RankedHit[] = [];
  const seen = new Set<string>();

  const addRanked = (
    target: RankedHit[],
    seenSet: Set<string>,
    hit: SearchHit,
    score: number,
  ) => {
    const key = `${hit.act_id}|${hit.match_type}|${hit.section_num}`;
    if (!seenSet.has(key)) {
      seenSet.add(key);
      target.push({ hit, score });
    }
  };

  const pat = likePattern(q);

  const mapBasicHit = (
    r: Record<string, unknown>,
    match_type: SearchHit["match_type"],
  ): SearchHit => ({
    act_id: String(r.act_id ?? ""),
    path: String(r.path ?? ""),
    title: String(r.title ?? ""),
    short_title: String(r.short_title ?? ""),
    status: String(r.status ?? ""),
    branch: String(r.branch ?? ""),
    section_num: "",
    heading: "",
    snippet: "",
    match_type,
  });

  // 1. Instant: title / short_title
  {
    const clauses = ["(a.title ILIKE $1 ESCAPE '\\' OR a.short_title ILIKE $1 ESCAPE '\\')"];
    const params: unknown[] = [pat];
    applyFilters(clauses, params, branch, jurisdiction);
    const res = await pool.query(
      `SELECT a.act_id, a.path, a.title, a.short_title, a.status, a.branch
       FROM acts a WHERE ${clauses.join(" AND ")}`,
      params,
    );
    for (const r of res.rows) {
      addRanked(hits, seen, mapBasicHit(r, "title"), 0);
    }
  }

  // 2. Instant: alias
  {
    const clauses = ["al.alias ILIKE $1 ESCAPE '\\'"];
    const params: unknown[] = [pat];
    applyFilters(clauses, params, branch, jurisdiction);
    const res = await pool.query(
      `SELECT a.act_id, a.path, a.title, a.short_title, a.status, a.branch
       FROM acts a JOIN aliases al ON al.act_id = a.act_id WHERE ${clauses.join(" AND ")}`,
      params,
    );
    for (const r of res.rows) {
      addRanked(hits, seen, mapBasicHit(r, "alias"), 0);
    }
  }

  // 3. Instant: act_id / section_num
  {
    const clauses = ["(a.act_id ILIKE $1 ESCAPE '\\' OR s.section_num ILIKE $1 ESCAPE '\\')"];
    const params: unknown[] = [pat];
    applyFilters(clauses, params, branch, jurisdiction);
    const res = await pool.query(
      `SELECT DISTINCT a.act_id, a.path, a.title, a.short_title, a.status, a.branch
       FROM acts a LEFT JOIN sections s ON s.act_id = a.act_id WHERE ${clauses.join(" AND ")}`,
      params,
    );
    for (const r of res.rows) {
      addRanked(hits, seen, mapBasicHit(r, "number"), 0);
    }
  }

  // 4. "45 of 2023" / "2023/45"
  const pathPat = actNumberPath(q);
  if (pathPat) {
    const clauses = ["a.path LIKE $1 ESCAPE '\\'"];
    const params: unknown[] = [pathPat];
    applyFilters(clauses, params, branch, jurisdiction);
    const res = await pool.query(
      `SELECT a.act_id, a.path, a.title, a.short_title, a.status, a.branch
       FROM acts a WHERE ${clauses.join(" AND ")}`,
      params,
    );
    for (const r of res.rows) {
      addRanked(hits, seen, mapBasicHit(r, "number"), 0);
    }
  }

  const namedActs = new Set(hits.map((h) => h.hit.act_id));

  // 5. Structured citation pointer
  const pointer = await actPointer(q);
  if (pointer && actInJurisdiction(pointer.actId, jurisdiction)) {
    const act = await loadAct(pointer.actId);
    if (act) {
      if (pointer.section) {
        const secRes = await pool.query(
          "SELECT heading, body_md FROM sections WHERE act_id = $1 AND section_num = $2 ORDER BY commit_sha DESC LIMIT 1",
          [pointer.actId, pointer.section],
        );
        if (secRes.rows.length > 0) {
          const row = secRes.rows[0];
          addRanked(
            hits,
            seen,
            {
              act_id: act.act_id,
              path: act.path,
              title: act.title,
              short_title: act.short_title,
              status: act.status,
              branch: act.branch,
              section_num: pointer.section,
              heading: String(row.heading ?? ""),
              snippet: snippet(String(row.body_md ?? "")),
              match_type: "section" as SearchHit["match_type"],
            },
            -1000.0,
          );
        }
      } else {
        addRanked(
          hits,
          seen,
          {
            act_id: act.act_id,
            path: act.path,
            title: act.title,
            short_title: act.short_title,
            status: act.status,
            branch: act.branch,
            section_num: "",
            heading: "",
            snippet: "",
            match_type: "act" as SearchHit["match_type"],
          },
          -1000.0,
        );
      }
    }
  }

  // 6. Fulltext via tsvector + ts_rank + ts_headline (phrase first, AND fallback)
  const tokens = ftsTokens(q);
  if (tokens.length > 0) {
    const tokenString = tokens.join(" ");
    const tsQueries =
      tokens.length > 1
        ? [
            { fn: "phraseto_tsquery", q: tokenString },
            { fn: "plainto_tsquery", q: tokenString },
          ]
        : [{ fn: "plainto_tsquery", q: tokenString }];

    const full: RankedHit[] = [];
    const fullSeen = new Set<string>();

    for (const tsq of tsQueries) {
      const clauses = [`s.search_vec @@ ${tsq.fn}('english', $1)`];
      const params: unknown[] = [tsq.q];
      applyFilters(clauses, params, branch, jurisdiction);

      const sql = `
        SELECT a.title, s.section_num, s.heading, s.body_md,
               a.act_id, a.path, a.short_title, a.status, a.branch,
               ts_rank(s.search_vec, ${tsq.fn}('english', $1)) AS rank,
               ts_headline(
                 'english',
                 s.body_md,
                 ${tsq.fn}('english', $1),
                 'StartSel=<mark>, StopSel=</mark>, MaxFragments=1, FragmentDelimiter=…, MaxWords=20, MinWords=5'
               ) AS marked
        FROM sections s
        JOIN acts a ON a.act_id = s.act_id
        WHERE ${clauses.join(" AND ")}
        ORDER BY rank DESC
        LIMIT 400
      `;

      const res = await pool.query(sql, params);
      for (const r of res.rows) {
        const actId = String(r.act_id ?? "");
        const status = String(r.status ?? "");
        const rank = Number(r.rank ?? 0);
        const marked = String(r.marked ?? "");
        const body = String(r.body_md ?? "");
        const factor = authorityFactor(actId, status, namedActs);
        const hit: SearchHit = {
          act_id: actId,
          path: String(r.path ?? ""),
          title: String(r.title ?? ""),
          short_title: String(r.short_title ?? ""),
          status,
          branch: String(r.branch ?? ""),
          section_num: String(r.section_num ?? ""),
          heading: String(r.heading ?? ""),
          snippet: marked.trim() ? marked : snippet(body),
          match_type: "fulltext",
        };
        addRanked(full, fullSeen, hit, -rank * factor);
      }

      if (full.length > 0) break;
    }

    full.sort((a, b) => a.score - b.score);
    const perAct = new Map<string, number>();
    for (const ranked of full) {
      const count = perAct.get(ranked.hit.act_id) ?? 0;
      if (count >= 2) continue;
      perAct.set(ranked.hit.act_id, count + 1);
      addRanked(hits, seen, ranked.hit, ranked.score);
    }
  }

  hits.sort((a, b) => {
    const pDiff = priority(a.hit.match_type) - priority(b.hit.match_type);
    if (pDiff !== 0) return pDiff;
    return a.score - b.score;
  });

  const shown = new Map<string, number>();
  const results: SearchHit[] = [];
  for (const ranked of hits) {
    const count = shown.get(ranked.hit.act_id) ?? 0;
    if (count >= 3) continue;
    shown.set(ranked.hit.act_id, count + 1);
    results.push(ranked.hit);
  }

  const response: SearchResponse = {
    query,
    branch: branch ?? "",
    results,
    lang,
    fallback_to_en: false,
  };

  if (isHi(lang)) {
    response.fallback_to_en = !(await localizeSearch(response));
  }

  return response;
}

// ---------------------------------------------------------------------------
// Hindi localization helpers

async function localizeActs(acts: Act[]): Promise<boolean> {
  if (acts.length === 0) return true;
  const pool = getPool();
  const ids = Array.from(new Set(acts.map((a) => a.act_id)));
  const res = await pool.query(
    "SELECT act_id, title_hi, short_title_hi, hi_source FROM acts WHERE act_id = ANY($1)",
    [ids],
  );
  const byId = new Map<
    string,
    { title_hi?: string; short_title_hi?: string; hi_source?: string }
  >();
  for (const r of res.rows) {
    byId.set(String(r.act_id), {
      title_hi: nonEmpty(r.title_hi),
      short_title_hi: nonEmpty(r.short_title_hi),
      hi_source: nonEmpty(r.hi_source),
    });
  }

  let complete = true;
  for (const act of acts) {
    const hi = byId.get(act.act_id);
    if (hi?.title_hi) {
      act.title_hi = hi.title_hi;
      act.title = hi.title_hi;
    } else {
      complete = false;
    }
    if (hi?.short_title_hi) {
      act.short_title_hi = hi.short_title_hi;
      act.short_title = hi.short_title_hi;
    }
    if (hi?.hi_source) {
      act.hi_source = hi.hi_source as Act["hi_source"];
    }
  }
  return complete;
}

async function localizeRevisions(revisions: Revision[]): Promise<boolean> {
  if (revisions.length === 0) return true;
  const pool = getPool();
  const shas = Array.from(new Set(revisions.map((r) => r.commit_sha)));
  const res = await pool.query(
    "SELECT commit_sha, amending_act_hi, summary_hi FROM revisions WHERE commit_sha = ANY($1)",
    [shas],
  );
  const bySha = new Map<
    string,
    { amending_act_hi?: string; summary_hi?: string }
  >();
  for (const r of res.rows) {
    bySha.set(String(r.commit_sha), {
      amending_act_hi: nonEmpty(r.amending_act_hi),
      summary_hi: nonEmpty(r.summary_hi),
    });
  }

  let complete = true;
  for (const rev of revisions) {
    const hi = bySha.get(rev.commit_sha);
    if (hi?.amending_act_hi) {
      rev.amending_act_hi = hi.amending_act_hi;
      rev.amending_act = hi.amending_act_hi;
    }
    if (hi?.summary_hi) {
      rev.summary_hi = hi.summary_hi;
      rev.message = hi.summary_hi;
    } else {
      complete = false;
    }
  }
  return complete;
}

async function localizeSections(
  actId: string,
  sections: Section[],
): Promise<boolean> {
  if (sections.length === 0) return true;
  const pool = getPool();
  const res = await pool.query(
    `SELECT section_num, heading_hi, body_md_hi
     FROM sections
     WHERE act_id = $1 AND (body_md_hi IS NOT NULL OR heading_hi IS NOT NULL)
     ORDER BY commit_sha DESC`,
    [actId],
  );
  const byNum = new Map<string, { heading_hi?: string; body_md_hi?: string }>();
  for (const r of res.rows) {
    const num = String(r.section_num ?? "");
    if (!byNum.has(num)) {
      const heading_hi = nonEmpty(r.heading_hi);
      const body_md_hi = nonEmpty(r.body_md_hi);
      if (heading_hi || body_md_hi) {
        byNum.set(num, { heading_hi, body_md_hi });
      }
    }
  }

  let complete = true;
  for (const sec of sections) {
    const hi = byNum.get(sec.section_num);
    if (hi && (hi.heading_hi || hi.body_md_hi)) {
      if (hi.heading_hi) {
        sec.heading_hi = hi.heading_hi;
        sec.heading = hi.heading_hi;
      }
      if (hi.body_md_hi) {
        sec.body_md_hi = hi.body_md_hi;
        sec.body_md = hi.body_md_hi;
      }
    } else {
      complete = false;
    }
  }
  return complete;
}

async function localizeDiff(
  diff: DiffResponse,
  fromSha: string,
  toSha: string,
): Promise<boolean> {
  if (diff.sections.length === 0) return true;
  const pool = getPool();
  const res = await pool.query(
    `SELECT commit_sha, section_num, body_md_hi
     FROM sections
     WHERE act_id = $1 AND commit_sha = ANY($2) AND body_md_hi IS NOT NULL AND body_md_hi != ''`,
    [diff.act_id, [fromSha, toSha]],
  );
  const fromMap = new Map<string, string>();
  const toMap = new Map<string, string>();
  for (const r of res.rows) {
    const sha = String(r.commit_sha);
    const num = String(r.section_num);
    const body = String(r.body_md_hi);
    if (sha === fromSha) fromMap.set(num, body);
    if (sha === toSha) toMap.set(num, body);
  }

  let complete = true;
  for (const sec of diff.sections) {
    const f = fromMap.get(sec.section_num);
    const t = toMap.get(sec.section_num);
    if (f && t) {
      sec.from_body_hi = f;
      sec.to_body_hi = t;
      sec.from_body = f;
      sec.to_body = t;
      sec.words = wordDiff(f, t);
    } else {
      complete = false;
    }
  }
  return complete;
}

async function localizeSearch(response: SearchResponse): Promise<boolean> {
  if (response.results.length === 0) return true;
  const pool = getPool();
  const actIds = Array.from(new Set(response.results.map((h) => h.act_id)));
  const titleRes = await pool.query(
    "SELECT act_id, title_hi FROM acts WHERE act_id = ANY($1) AND title_hi IS NOT NULL AND title_hi != ''",
    [actIds],
  );
  const titleMap = new Map<string, string>();
  for (const r of titleRes.rows) {
    titleMap.set(String(r.act_id), String(r.title_hi));
  }

  const secRes = await pool.query(
    `SELECT act_id, section_num, heading_hi, body_md_hi
     FROM sections
     WHERE act_id = ANY($1) AND (heading_hi IS NOT NULL OR body_md_hi IS NOT NULL)
     ORDER BY commit_sha DESC`,
    [actIds],
  );
  const secMap = new Map<string, { heading_hi?: string; body_md_hi?: string }>();
  for (const r of secRes.rows) {
    const key = `${r.act_id}|${r.section_num}`;
    if (!secMap.has(key)) {
      secMap.set(key, {
        heading_hi: nonEmpty(r.heading_hi),
        body_md_hi: nonEmpty(r.body_md_hi),
      });
    }
  }

  let complete = true;
  for (const hit of response.results) {
    const titleHi = titleMap.get(hit.act_id);
    if (titleHi) {
      hit.title = titleHi;
    } else {
      complete = false;
    }
    if (hit.section_num) {
      const sec = secMap.get(`${hit.act_id}|${hit.section_num}`);
      if (sec?.heading_hi) hit.heading = sec.heading_hi;
      if (sec?.body_md_hi) hit.snippet = sec.body_md_hi.slice(0, 240);
    }
  }
  return complete;
}
