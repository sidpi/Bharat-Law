"use client";

import Link from "next/link";
import { useState } from "react";
import { formatDate, shortSha } from "@/lib/site";
import type { Revision } from "@/lib/types";

export type BranchData = {
  branch: "main" | "upcoming";
  amendments: Revision[];
  error: string;
};

export default function AmendmentsTimeline({
  data,
  titles,
}: {
  data: BranchData[];
  titles: Record<string, string>;
}) {
  const [active, setActive] = useState<"main" | "upcoming">("main");
  const current = data.find((item) => item.branch === active) ?? data[0];
  const amendments = [...(current?.amendments ?? [])].sort((a, b) =>
    b.commit_date.localeCompare(a.commit_date),
  );

  return (
    <div>
      <div className="mb-8 inline-flex rounded-md border border-line p-0.5" role="tablist">
        {data.map((item) => (
          <button
            key={item.branch}
            type="button"
            role="tab"
            aria-selected={active === item.branch}
            onClick={() => setActive(item.branch)}
            className={`rounded px-4 py-2 text-sm transition-colors ${active === item.branch ? "bg-accent text-white" : "hover:bg-subtle"}`}
          >
            {item.branch === "main" ? "Enforced (main)" : "Upcoming (not yet in force)"}
            <span className="ml-2 font-mono text-xs opacity-70">{item.amendments.length}</span>
          </button>
        ))}
      </div>

      {current?.error && (
        <p className="rounded-md border border-line bg-bad px-4 py-3 text-sm">
          Could not load amendments ({current.error}). The API may not be running yet.
        </p>
      )}
      {!current?.error && amendments.length === 0 && (
        <p className="card text-muted">No amendments recorded on this branch.</p>
      )}

      {!current?.error && amendments.length > 0 && (
        <ol className="border-l border-line pl-6">
          {amendments.map((revision) => (
            <li key={revision.commit_sha} className="relative pb-10 last:pb-0">
              <span className="absolute -left-[1.72rem] top-2 h-2.5 w-2.5 rounded-full border-2 border-paper bg-accent" />
              <p className="font-mono text-xs text-muted">
                {formatDate(revision.enforced_date || revision.commit_date)}
              </p>
              <h2 className="mt-1 font-serif text-xl leading-snug">
                <Link className="link" href={`/acts/${encodeURIComponent(revision.act_id)}`}>
                  {titles[revision.act_id] ?? revision.act_id}
                </Link>
              </h2>
              <p className="mt-1 text-sm">{revision.message}</p>
              <dl className="mt-3 grid gap-x-6 gap-y-1 text-sm sm:grid-cols-2">
                <div className="flex gap-2">
                  <dt className="text-muted">Enforced:</dt>
                  <dd className="font-mono text-xs">{revision.enforced_date || "—"}</dd>
                </div>
                <div className="flex gap-2">
                  <dt className="text-muted">Amending Act:</dt>
                  <dd>{revision.amending_act || "—"}</dd>
                </div>
                <div className="flex gap-2">
                  <dt className="text-muted">Gazette:</dt>
                  <dd className="font-mono text-xs">{revision.gazette_ref || "—"}</dd>
                </div>
                <div className="flex gap-2">
                  <dt className="text-muted">Commit:</dt>
                  <dd className="font-mono text-xs">{shortSha(revision.commit_sha)}</dd>
                </div>
              </dl>
              <Link
                className="btn mt-4 text-xs"
                href={`/compare?act=${encodeURIComponent(revision.act_id)}&from=${encodeURIComponent(revision.parent_sha)}&to=${encodeURIComponent(revision.commit_sha)}`}
              >
                View diff →
              </Link>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
