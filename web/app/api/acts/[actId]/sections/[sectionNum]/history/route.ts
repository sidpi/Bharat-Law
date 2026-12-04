import { NextRequest, NextResponse } from "next/server";
import { sectionHistory } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(
  req: NextRequest,
  context: { params: Promise<{ actId: string; sectionNum: string }> },
) {
  try {
    const { actId, sectionNum } = await context.params;
    const lang = req.nextUrl.searchParams.get("lang") || "en";
    const data = await sectionHistory(actId, sectionNum, lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
