import { NextRequest, NextResponse } from "next/server";
import { ApiError, diffAct } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(
  req: NextRequest,
  context: { params: Promise<{ actId: string }> },
) {
  try {
    const { actId } = await context.params;
    const sp = req.nextUrl.searchParams;
    const from = sp.get("from") ?? "";
    const to = sp.get("to") ?? "";
    if (!from || !to) {
      throw new ApiError(400, "Both 'from' and 'to' are required");
    }
    const lang = sp.get("lang") || "en";
    const data = await diffAct(actId, from, to, lang);
    return NextResponse.json(data);
  } catch (err) {
    return errorResponse(err);
  }
}
