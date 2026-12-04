import { NextRequest, NextResponse } from "next/server";
import { searchIn } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(req: NextRequest) {
  try {
    const sp = req.nextUrl.searchParams;
    const q = sp.get("q") ?? "";
    const branch = sp.get("branch") || undefined;
    const jurisdiction = sp.get("jurisdiction") || "all";
    const lang = sp.get("lang") || "en";
    const data = await searchIn(q, branch, jurisdiction, lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
