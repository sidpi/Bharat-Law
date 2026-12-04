import type { ActDetailResponse } from "./types";
import { browserLocale, withLang } from "./i18n";
import { redactSecrets } from "./redact";

export const API_BASE = process.env.API_BASE_URL ?? "";
export const PUBLIC_API_BASE = process.env.NEXT_PUBLIC_API_BASE_URL ?? "";

export async function getJson<T>(
  base: string,
  path: string,
  signal?: AbortSignal,
): Promise<T> {
  const res = await fetch(`${base}${path}`, { cache: "no-store", signal });
  if (!res.ok) throw new Error(`API responded ${res.status} for ${path}`);
  return (await res.json()) as T;
}

async function serverDirect<T>(path: string): Promise<T> {
  const db = await import("./db");
  const url = new URL(path, "http://localhost");
  const pathname = url.pathname;
  const sp = url.searchParams;
  const lang = sp.get("lang") || "en";

  if (pathname === "/healthz" || pathname === "/api/healthz") {
    return { ok: true } as T;
  }

  if (pathname === "/api/search") {
    return (await db.searchIn(
      sp.get("q") ?? "",
      sp.get("branch") || undefined,
      sp.get("jurisdiction") || "all",
      lang,
    )) as T;
  }

  if (pathname === "/api/acts") {
    const rawLimit = Number.parseInt(sp.get("limit") ?? "200", 10);
    const limit = Number.isNaN(rawLimit)
      ? 200
      : Math.min(500, Math.max(1, rawLimit));
    const rawOffset = Number.parseInt(sp.get("offset") ?? "0", 10);
    const offset = Number.isNaN(rawOffset) ? 0 : Math.max(0, rawOffset);
    return (await db.loadActs(
      sp.get("status") || undefined,
      sp.get("branch") || undefined,
      limit,
      offset,
      lang,
    )) as T;
  }

  if (pathname === "/api/amendments") {
    const rawLimit = Number.parseInt(sp.get("limit") ?? "200", 10);
    const limit = Number.isNaN(rawLimit)
      ? 200
      : Math.min(500, Math.max(1, rawLimit));
    const rawOffset = Number.parseInt(sp.get("offset") ?? "0", 10);
    const offset = Number.isNaN(rawOffset) ? 0 : Math.max(0, rawOffset);
    return (await db.loadAmendments(
      sp.get("branch") || "main",
      limit,
      offset,
      lang,
    )) as T;
  }

  if (pathname === "/api/crosswalks/ipc-bns") {
    return (await db.loadCrosswalk(lang)) as T;
  }

  if (pathname === "/api/aliases/resolve") {
    const alias = sp.get("alias") ?? "";
    if (!alias.trim()) {
      throw new Error("'alias' is required");
    }
    const act_id = await db.resolveAliasFull(alias);
    return { alias, act_id } as T;
  }

  const revMatch = pathname.match(/^\/api\/acts\/([^/]+)\/revisions\/([^/]+)$/);
  if (revMatch) {
    return (await db.getRevisionDetail(
      decodeURIComponent(revMatch[1]),
      decodeURIComponent(revMatch[2]),
      lang,
    )) as T;
  }

  const diffMatch = pathname.match(/^\/api\/acts\/([^/]+)\/diff$/);
  if (diffMatch) {
    const from = sp.get("from") ?? "";
    const to = sp.get("to") ?? "";
    if (!from || !to) {
      throw new Error("Both 'from' and 'to' are required");
    }
    return (await db.diffAct(
      decodeURIComponent(diffMatch[1]),
      from,
      to,
      lang,
    )) as T;
  }

  const histMatch = pathname.match(
    /^\/api\/acts\/([^/]+)\/sections\/([^/]+)\/history$/,
  );
  if (histMatch) {
    return (await db.sectionHistory(
      decodeURIComponent(histMatch[1]),
      decodeURIComponent(histMatch[2]),
      lang,
    )) as T;
  }

  const actMatch = pathname.match(/^\/api\/acts\/([^/]+)$/);
  if (actMatch) {
    return (await db.getActDetail(decodeURIComponent(actMatch[1]), lang)) as T;
  }

  throw new Error(`Unsupported serverGet path: ${path}`);
}

export function serverGet<T>(path: string): Promise<T> {
  if (API_BASE) {
    return getJson<T>(API_BASE, path);
  }
  if (typeof window === "undefined") {
    return serverDirect<T>(path);
  }
  return getJson<T>(PUBLIC_API_BASE, path);
}

export function clientGet<T>(path: string, signal?: AbortSignal): Promise<T> {
  return getJson<T>(PUBLIC_API_BASE, withLang(path, browserLocale()), signal);
}

export function errorMessage(err: unknown): string {
  const message = err instanceof Error ? err.message : "Something went wrong";
  return redactSecrets(message);
}

// Used for SEO metadata; a dead API must never break a page render.
export async function tryGetAct(actId: string): Promise<ActDetailResponse | null> {
  try {
    return await serverGet<ActDetailResponse>(`/api/acts/${encodeURIComponent(actId)}`);
  } catch {
    return null;
  }
}
