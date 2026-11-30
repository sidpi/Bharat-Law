import type { Metadata } from "next";
import AmendmentsTimeline, { type BranchData } from "@/components/AmendmentsTimeline";
import { errorMessage, serverGet } from "@/lib/api";
import type { Act, ActsResponse, AmendmentsResponse } from "@/lib/types";

export const dynamic = "force-dynamic";

export const metadata: Metadata = {
  title: "Amendment timeline",
  description: "Enforced and upcoming amendments to Indian statutes, newest first.",
};

async function loadBranch(branch: "main" | "upcoming"): Promise<BranchData> {
  try {
    const data = await serverGet<AmendmentsResponse>(
      `/api/amendments?branch=${branch}&limit=100`,
    );
    return { branch, amendments: data.amendments ?? [], error: "" };
  } catch (err) {
    return { branch, amendments: [], error: errorMessage(err) };
  }
}

export default async function AmendmentsPage() {
  const [branches, actsResult] = await Promise.all([
    Promise.all([loadBranch("main"), loadBranch("upcoming")]),
    serverGet<ActsResponse>("/api/acts?limit=500").catch(() => null),
  ]);
  const titles: Record<string, string> = {};
  for (const act of (actsResult?.acts ?? []) as Act[]) titles[act.act_id] = act.title;

  return (
    <div className="shell py-12">
      <p className="eyebrow">Revision history</p>
      <h1 className="mt-3 font-serif text-4xl">Amendment timeline</h1>
      <p className="mt-3 max-w-2xl text-muted">
        Every recorded change, ordered newest first. Enforced changes live on{" "}
        <code className="font-mono text-sm">main</code>; not-yet-in-force changes live on{" "}
        <code className="font-mono text-sm">upcoming</code>.
      </p>
      <div className="mt-10 max-w-3xl">
        <AmendmentsTimeline data={branches} titles={titles} />
      </div>
    </div>
  );
}
