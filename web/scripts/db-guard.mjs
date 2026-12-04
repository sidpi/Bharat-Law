#!/usr/bin/env node
// Refuse to run schema pushes, seeds or destructive migrations against a
// remote (non-local) database unless explicitly allowed. Vercel env vars are
// shared across environments, so preview/CI runs can otherwise hit production.
//
// Usage:
//   node scripts/db-guard.mjs "schema push"            # check, exit non-zero if blocked
//   ALLOW_REMOTE_DB_MUTATION=1 node scripts/db-guard.mjs "seed"
//   ALLOW_PRODUCTION_DB_MUTATION=1 ALLOW_REMOTE_DB_MUTATION=1 node scripts/db-guard.mjs "migrate"

const conn =
  process.env.DATABASE_URL_UNPOOLED ||
  process.env.DATABASE_URL ||
  process.env.POSTGRES_URL;

const operation = process.argv.slice(2).join(" ") || "database mutation";

function mask(raw) {
  try {
    const u = new URL(raw);
    const user = decodeURIComponent(u.username) || "user";
    return `${u.protocol}//${user}:***@${u.hostname}:${u.port || "5432"}${u.pathname}`;
  } catch {
    return "an unparseable connection string";
  }
}

function isLocal(raw) {
  try {
    const host = new URL(raw).hostname;
    return ["localhost", "127.0.0.1", "::1", "0.0.0.0"].includes(host);
  } catch {
    return false;
  }
}

const flag = (name) => process.env[name] === "1" || process.env[name] === "true";

if (!conn) {
  console.error(`Refusing to run "${operation}": no database connection string is configured.`);
  process.exit(1);
}

if (isLocal(conn)) {
  console.error(`[db-guard] "${operation}" allowed against local database ${mask(conn)}.`);
  process.exit(0);
}

if (!flag("ALLOW_REMOTE_DB_MUTATION")) {
  console.error(
    `Refusing to run "${operation}" against remote database ${mask(conn)}. ` +
      "This database is shared across Vercel environments. Set ALLOW_REMOTE_DB_MUTATION=1 to proceed deliberately.",
  );
  process.exit(1);
}

console.warn(
  `[db-guard] WARNING: running "${operation}" against remote database ${mask(conn)}.`,
);

const isProduction =
  process.env.VERCEL_ENV === "production" ||
  process.env.NODE_ENV === "production" ||
  process.env.CI_PRODUCTION === "1";
if (isProduction && !flag("ALLOW_PRODUCTION_DB_MUTATION")) {
  console.error(
    `Refusing to run "${operation}" against a production database (${mask(conn)}). ` +
      "Set ALLOW_PRODUCTION_DB_MUTATION=1 only when you are certain.",
  );
  process.exit(1);
}

console.error(`[db-guard] "${operation}" is allowed to mutate ${mask(conn)}.`);
process.exit(0);
