import { NextRequest, NextResponse } from "next/server";
import { loadActs } from "@/lib/db";
import { errorResponse, parseIntParam } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(req: NextRequest) {
  try {
    const sp = req.nextUrl.searchParams;
    const status = sp.get("status") || undefined;
    const branch = sp.get("branch") || undefined;
    const limit = parseIntParam(sp.get("limit"), 200, 1, 500);
    const offset = parseIntParam(sp.get("offset"), 0, 0);
    const lang = sp.get("lang") || "en";
    const data = await loadActs(status, branch, limit, offset, lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
