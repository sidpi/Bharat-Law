"use client";

import { useSearchParams } from "next/navigation";
import { useEffect, useState } from "react";
import WordDiff from "@/components/WordDiff";
import SectionBody from "@/components/SectionBody";
import { clientGet, errorMessage } from "@/lib/api";
import { formatDate, shortSha } from "@/lib/site";
import type {
  Act,
  ActDetailResponse,
  CrosswalkPair,
  CrosswalkResponse,
  DiffResponse,
  Revision,
} from "@/lib/types";

export default function CompareClient({ acts }: { acts: Act[] }) {
  const params = useSearchParams();
  const [tab, setTab] = useState<"revisions" | "legacy">("revisions");
  const [actId, setActId] = useState(params.get("act") ?? acts[0]?.act_id ?? "");
  const [revisions, setRevisions] = useState<Revision[]>([]);
  const [revisionError, setRevisionError] = useState("");
  const [from, setFrom] = useState(params.get("from") ?? "");
  const [to, setTo] = useState(params.get("to") ?? "");
  const [layout, setLayout] = useState<"inline" | "side">("inline");
  const [diff, setDiff] = useState<DiffResponse | null>(null);
  const [diffError, setDiffError] = useState("");
  const [loading, setLoading] = useState(false);
  const [crosswalk, setCrosswalk] = useState<CrosswalkPair[]>([]);
  const [crosswalkError, setCrosswalkError] = useState("");

  useEffect(() => {
    if (!actId) {
      setRevisions([]);
      return;
    }
    const controller = new AbortController();
    setRevisionError("");
    setDiff(null);
    clientGet<ActDetailResponse>(
      `/api/acts/${encodeURIComponent(actId)}`,
      controller.signal,
    )
      .then((detail) => {
        const sorted = [...detail.revisions].sort((a, b) =>
          b.commit_date.localeCompare(a.commit_date),
        );
        setRevisions(sorted);
        setFrom((previous) => previous || sorted[1]?.commit_sha || "");
        setTo((previous) => previous || sorted[0]?.commit_sha || "");
      })
      .catch((err: unknown) => {
        if (!controller.signal.aborted) setRevisionError(errorMessage(err));
      });
    return () => controller.abort();
  }, [actId]);

  useEffect(() => {
    if (tab !== "revisions" || !actId || !from || !to) return;
    const controller = new AbortController();
    setLoading(true);
    setDiffError("");
    clientGet<DiffResponse>(
      `/api/acts/${encodeURIComponent(actId)}/diff?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`,
      controller.signal,
    )
      .then(setDiff)
      .catch((err: unknown) => {
        if (!controller.signal.aborted) {
          setDiffError(errorMessage(err));
          setDiff(null);
        }
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, [tab, actId, from, to]);

  useEffect(() => {
    if (tab !== "legacy") return;
    const controller = new AbortController();
    setCrosswalkError("");
    clientGet<CrosswalkResponse>("/api/crosswalks/ipc-bns", controller.signal)
      .then((data) => setCrosswalk(data.mappings ?? []))
      .catch((err: unknown) => {
        if (!controller.signal.aborted) setCrosswalkError(errorMessage(err));
      });
    return () => controller.abort();
  }, [tab]);

  const sections = diff?.sections ?? [];

  return (
    <div>
      <div className="mb-8 inline-flex rounded-md border border-line p-0.5" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={tab === "revisions"}
          onClick={() => setTab("revisions")}
          className={`rounded px-4 py-2 text-sm ${tab === "revisions" ? "bg-accent text-white" : "hover:bg-subtle"}`}
        >
          Revision diff
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={tab === "legacy"}
          onClick={() => setTab("legacy")}
          className={`rounded px-4 py-2 text-sm ${tab === "legacy" ? "bg-accent text-white" : "hover:bg-subtle"}`}
        >
          Legacy vs New Code
        </button>
      </div>

      {tab === "revisions" ? (
        <>
          <div className="mb-8 grid gap-4 rounded-lg border border-line bg-subtle p-5 sm:grid-cols-3">
            <div>
              <label className="label" htmlFor="compare-act">Act</label>
              <select id="compare-act" className="field" value={actId} onChange={(e) => setActId(e.target.value)}>
                <option value="">Select an act…</option>
                {acts.map((act) => (
                  <option key={act.act_id} value={act.act_id}>{act.title}</option>
                ))}
              </select>
              {acts.length === 0 && (
                <p className="mt-1 text-xs text-muted">Catalog unavailable — type an act id in the URL.</p>
              )}
            </div>
            <div>
              <label className="label" htmlFor="compare-from">Revision A (from)</label>
              <select id="compare-from" className="field" value={from} onChange={(e) => setFrom(e.target.value)}>
                <option value="">Original</option>
                {revisions.map((revision) => (
                  <option key={revision.commit_sha} value={revision.commit_sha}>
                    {formatDate(revision.enforced_date || revision.commit_date)} · {shortSha(revision.commit_sha)}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="label" htmlFor="compare-to">Revision B (to)</label>
              <select id="compare-to" className="field" value={to} onChange={(e) => setTo(e.target.value)}>
                {revisions.map((revision) => (
                  <option key={revision.commit_sha} value={revision.commit_sha}>
                    {formatDate(revision.enforced_date || revision.commit_date)} · {shortSha(revision.commit_sha)}
                  </option>
                ))}
              </select>
            </div>
            {!actId && <p className="text-sm text-muted sm:col-span-3">Choose an act to compare its revisions.</p>}
            {revisionError && <p className="text-sm text-accent sm:col-span-3">Could not load revisions: {revisionError}</p>}
          </div>
          <LayoutToggle layout={layout} onChange={setLayout} />
          {loading && <p className="mt-6 text-sm text-muted">Loading diff…</p>}
          {diffError && (
            <p className="mt-6 rounded-md border border-line bg-bad px-4 py-3 text-sm">
              Diff unavailable ({diffError}). The API may not be running yet.
            </p>
          )}
          {!loading && !diffError && diff && diff.sections.length === 0 && (
            <p className="mt-6 text-sm text-muted">No differences between these revisions.</p>
          )}
        </>
      ) : (
        <>
          <p className="mb-2 max-w-2xl text-sm text-muted">
            Indian Penal Code 1860 vs Bharatiya Nyaya Sanhita 2023.
          </p>
          <p className="mb-6">
            <span className="badge text-muted">
              Curated reference crosswalk — not official Gazette text
            </span>
          </p>
          <LayoutToggle layout={layout} onChange={setLayout} />
        </>
      )}

      {tab === "legacy" ? (
        <div className="mt-8 grid gap-4 md:grid-cols-2">
          {crosswalkError && <p className="text-sm text-accent">Crosswalk unavailable: {crosswalkError}</p>}
          {crosswalk.length === 0 && !crosswalkError && (
            <p className="text-sm text-muted">Loading crosswalk…</p>
          )}
          {crosswalk.map((pair) => (
            <article key={`${pair.ipc_section}-${pair.bns_section}`} className="rounded-lg border border-line p-5">
              <div className="mb-3 flex items-center gap-3 font-mono text-sm">
                <span className="text-accent">IPC {pair.ipc_section}</span>
                <span aria-hidden="true">→</span>
                <span>BNS {pair.bns_section}</span>
              </div>
              <h2 className="font-serif text-xl leading-snug">{pair.topic}</h2>
              <p className="mt-2 text-sm text-muted">{pair.notes}</p>
              {(pair.ipc_text || pair.bns_text) && (
                <div className="mt-3 grid gap-3 border-t border-line pt-3 text-sm sm:grid-cols-2">
                  {pair.ipc_text && (
                    <div>
                      <p className="label">IPC {pair.ipc_section}</p>
                      <p className="font-serif leading-relaxed">{pair.ipc_text}</p>
                    </div>
                  )}
                  {pair.bns_text && (
                    <div>
                      <p className="label">BNS {pair.bns_section}</p>
                      <p className="font-serif leading-relaxed">{pair.bns_text}</p>
                    </div>
                  )}
                </div>
              )}
            </article>
          ))}
        </div>
      ) : (
      <div className="mt-8 reading">
        {sections.map((section, index) => (
          <article key={`${section.section_num}-${index}`} className="mb-8 rounded-lg border border-line p-5">
            <div className="mb-4 flex flex-wrap items-center gap-3">
              <span className="font-mono text-xs text-accent">{section.section_num}</span>
              <h2 className="font-serif text-xl leading-snug">{section.heading}</h2>
              <span className="badge">{section.status}</span>
            </div>
            {layout === "inline" ? (
              <WordDiff words={section.words} />
            ) : (
              <div className="grid gap-5 md:grid-cols-2">
                <div>
                  <p className="label">Revision A</p>
                  <SectionBody body={section.from_body} />
                </div>
                <div className="md:border-l md:border-line md:pl-5">
                  <p className="label">Revision B</p>
                  <SectionBody body={section.to_body} />
                </div>
              </div>
            )}
          </article>
        ))}
      </div>
      )}
    </div>
  );
}

function LayoutToggle({
  layout,
  onChange,
}: {
  layout: "inline" | "side";
  onChange: (value: "inline" | "side") => void;
}) {
  return (
    <div className="inline-flex rounded-md border border-line p-0.5">
      {(["inline", "side"] as const).map((value) => (
        <button
          key={value}
          type="button"
          aria-pressed={layout === value}
          onClick={() => onChange(value)}
          className={`rounded px-3 py-1.5 text-sm ${layout === value ? "bg-subtle font-medium" : "text-muted hover:text-ink"}`}
        >
          {value === "inline" ? "Inline diff" : "Side by side"}
        </button>
      ))}
    </div>
  );
}
