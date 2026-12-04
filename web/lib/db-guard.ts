export type DatabaseTarget = {
  protocol: string;
  username: string;
  host: string;
  port: string;
  database: string;
  isLocal: boolean;
};

export function parseDatabaseTarget(connectionString: string): DatabaseTarget {
  try {
    const url = new URL(connectionString);
    const host = url.hostname;
    const isLocal =
      host === "localhost" ||
      host === "127.0.0.1" ||
      host === "::1" ||
      host === "0.0.0.0";
    return {
      protocol: url.protocol.replace(/:$/, ""),
      username: decodeURIComponent(url.username),
      host,
      port: url.port || "5432",
      database: decodeURIComponent(url.pathname.replace(/^\//, "")) || "",
      isLocal,
    };
  } catch {
    // A malformed URL is treated as non-local so guards stay conservative.
    return {
      protocol: "unknown",
      username: "",
      host: "unknown",
      port: "",
      database: "",
      isLocal: false,
    };
  }
}

export function maskDatabaseTarget(target: DatabaseTarget): string {
  return `${target.protocol}://${target.username || "user"}:***@${target.host}:${target.port}/${target.database}`;
}

/**
 * The project's Postgres variables are shared across all Vercel environments.
 * Warn when a non-production deployment talks to a remote database so preview
 * builds do not silently read/write production data.
 */
export function warnOnCrossEnvironmentUse(target: DatabaseTarget): void {
  const env = process.env.VERCEL_ENV;
  if (env && env !== "production" && !target.isLocal) {
    console.warn(
      `[db] VERCEL_ENV=${env} is connected to remote database ${maskDatabaseTarget(target)}. ` +
        "Vercel env vars are shared across environments; use a branch database for previews.",
    );
  }
}
