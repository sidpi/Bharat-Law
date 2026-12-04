import { NextRequest, NextResponse } from "next/server";
import { getActDetail } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(
  req: NextRequest,
  context: { params: Promise<{ actId: string }> },
) {
  try {
    const { actId } = await context.params;
    const lang = req.nextUrl.searchParams.get("lang") || "en";
    const data = await getActDetail(actId, lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
