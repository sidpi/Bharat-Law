const CONNECTION_STRING = /\b(postgres(?:ql)?:\/\/)([^\s:@/]+):([^\s@/]*)@/gi;
const KEY_VALUE_SECRET = /\b(password|pwd|pgpassword|postgres_password)\s*=\s*("[^"]*"|'[^']*'|[^\s;&"']+)/gi;
const NEON_TOKEN = /\bnpg_[A-Za-z0-9]{8,}\b/g;

function redactConnectionStrings(text: string): string {
  return text.replace(CONNECTION_STRING, (_match, proto: string, user: string) => {
    return `${proto}${user}:***@`;
  });
}

/**
 * Removes connection-string passwords, `password=` values and known secret
 * literals from text before it is logged, returned in an API response or
 * rendered into HTML. Inline extra secrets (e.g. process.env values) only when
 * running on the server.
 */
export function redactSecrets(
  text: unknown,
  extraSecrets: Array<string | undefined> = [],
): string {
  let out = redactConnectionStrings(String(text ?? ""));
  out = out.replace(
    KEY_VALUE_SECRET,
    (_match, key: string) => `${key}=***`,
  );
  out = out.replace(NEON_TOKEN, "npg_***");
  for (const secret of extraSecrets) {
    if (secret && secret.length >= 4) out = out.split(secret).join("***");
  }
  return out;
}
