import { NextResponse } from "next/server";
import { ApiError } from "./db";
import { redactSecrets } from "./redact";

const SECRET_ENV = [
  "DATABASE_URL",
  "DATABASE_URL_UNPOOLED",
  "POSTGRES_URL",
  "POSTGRES_URL_NON_POOLING",
  "POSTGRES_PRISMA_URL",
  "PGPASSWORD",
  "POSTGRES_PASSWORD",
];

export function errorResponse(err: unknown): NextResponse {
  if (err instanceof ApiError) {
    return NextResponse.json({ error: err.message }, { status: err.status });
  }
  // Unexpected errors can carry connection details from the pg driver. Log a
  // redacted copy server-side and never echo the raw message to the client.
  console.error(
    "[api] unhandled error:",
    redactSecrets(
      err instanceof Error ? err.message : err,
      SECRET_ENV.map((name) => process.env[name]),
    ),
  );
  return NextResponse.json({ error: "Internal server error" }, { status: 500 });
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
