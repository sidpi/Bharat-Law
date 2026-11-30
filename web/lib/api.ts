import type { ActDetailResponse } from "./types";
import { browserLocale, withLang } from "./i18n";

export const API_BASE = process.env.API_BASE_URL ?? "http://127.0.0.1:8181";
export const PUBLIC_API_BASE =
  process.env.NEXT_PUBLIC_API_BASE_URL ?? "http://127.0.0.1:8181";

export async function getJson<T>(
  base: string,
  path: string,
  signal?: AbortSignal,
): Promise<T> {
  const res = await fetch(`${base}${path}`, { cache: "no-store", signal });
  if (!res.ok) throw new Error(`API responded ${res.status} for ${path}`);
  return (await res.json()) as T;
}

export function serverGet<T>(path: string): Promise<T> {
  return getJson<T>(API_BASE, path);
}

export function clientGet<T>(path: string, signal?: AbortSignal): Promise<T> {
  return getJson<T>(PUBLIC_API_BASE, withLang(path, browserLocale()), signal);
}

export function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : "Something went wrong";
}

// Used for SEO metadata; a dead API must never break a page render.
export async function tryGetAct(actId: string): Promise<ActDetailResponse | null> {
  try {
    return await serverGet<ActDetailResponse>(`/api/acts/${encodeURIComponent(actId)}`);
  } catch {
    return null;
  }
}
