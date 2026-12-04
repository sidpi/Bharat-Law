import { NextRequest, NextResponse } from "next/server";
import { loadCrosswalk } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(req: NextRequest) {
  try {
    const lang = req.nextUrl.searchParams.get("lang") || "en";
    const data = await loadCrosswalk(lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
