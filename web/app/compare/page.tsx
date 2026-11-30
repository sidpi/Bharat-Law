import type { Metadata } from "next";
import { Suspense } from "react";
import CompareClient from "@/components/CompareClient";
import { serverGet } from "@/lib/api";
import type { ActsResponse } from "@/lib/types";

export const dynamic = "force-dynamic";

export const metadata: Metadata = {
  title: "Compare revisions",
  description: "Compare two revisions of an Indian statute inline or side by side.",
};

export default async function ComparePage() {
  let acts: ActsResponse["acts"] = [];
  try {
    const data = await serverGet<ActsResponse>("/api/acts?limit=500");
    acts = data.acts ?? [];
  } catch {
    // The client still renders with an empty catalog and an error hint.
  }

  return (
    <div className="shell py-12">
      <p className="eyebrow">Revision comparison</p>
      <h1 className="mt-3 font-serif text-4xl">Compare revisions</h1>
      <p className="mt-3 max-w-2xl text-muted">
        Pick an Act and two revisions to see word-level amendments, or open the curated IPC → BNS sample.
      </p>
      <div className="mt-10">
        <Suspense fallback={<p className="text-sm text-muted">Loading comparison controls…</p>}>
          <CompareClient acts={acts} />
        </Suspense>
      </div>
    </div>
  );
}
