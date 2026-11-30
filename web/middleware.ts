import { NextResponse, type NextRequest } from "next/server";

// Shorthand aliases and legacy act-number slugs resolve to the canonical Act id.
export async function middleware(request: NextRequest) {
  const parts = request.nextUrl.pathname.split("/").filter(Boolean);
  if (parts.length !== 2 || parts[0] !== "acts") return NextResponse.next();
  const slug = decodeURIComponent(parts[1]);
  try {
    const base = process.env.API_BASE_URL ?? "http://127.0.0.1:8181";
    const response = await fetch(
      `${base}/api/aliases/resolve?alias=${encodeURIComponent(slug)}`,
      { cache: "no-store" },
    );
    if (response.ok) {
      const data = (await response.json()) as { act_id?: string };
      if (data.act_id && data.act_id !== slug) {
        const url = request.nextUrl.clone();
        url.pathname = `/acts/${data.act_id}`;
        return NextResponse.redirect(url, 308);
      }
    }
  } catch {
    // Alias resolution is best-effort; the Act page renders independently.
  }
  return NextResponse.next();
}

export const config = { matcher: ["/acts/:slug"] };
