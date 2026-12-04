import { NextRequest, NextResponse } from "next/server";
import { getRevisionDetail } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(
  req: NextRequest,
  context: { params: Promise<{ actId: string; sha: string }> },
) {
  try {
    const { actId, sha } = await context.params;
    const lang = req.nextUrl.searchParams.get("lang") || "en";
    const data = await getRevisionDetail(actId, sha, lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
