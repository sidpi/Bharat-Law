import { NextRequest, NextResponse } from "next/server";
import { ApiError, resolveAliasFull } from "@/lib/db";
import { errorResponse } from "@/lib/route-utils";

export const dynamic = "force-dynamic";

export async function GET(req: NextRequest) {
  try {
    const alias = req.nextUrl.searchParams.get("alias") ?? "";
    if (!alias.trim()) {
      throw new ApiError(400, "'alias' is required");
    }
    const act_id = await resolveAliasFull(alias);
    return NextResponse.json({ alias, act_id });
  } catch (err) {
    return errorResponse(err);
  }
}
