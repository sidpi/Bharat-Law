import { NextResponse } from "next/server";
import { ApiError } from "./db";

export function errorResponse(err: unknown): NextResponse {
  if (err instanceof ApiError) {
    return NextResponse.json({ error: err.message }, { status: err.status });
  }
  const message =
    err instanceof Error ? err.message : "Internal server error";
  return NextResponse.json({ error: message }, { status: 500 });
}

export function parseIntParam(
  raw: string | null,
  fallback: number,
  min: number,
  max?: number,
): number {
  if (raw === null || raw === "") return fallback;
  const parsed = Number.parseInt(raw, 10);
  if (Number.isNaN(parsed)) return fallback;
  const clampedMin = Math.max(min, parsed);
  return max !== undefined ? Math.min(max, clampedMin) : clampedMin;
}
