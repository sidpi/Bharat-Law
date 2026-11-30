"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import CopyButton from "@/components/CopyButton";
import SaveButton from "@/components/SaveButton";
import SectionBody from "@/components/SectionBody";
import WordDiff from "@/components/WordDiff";
import { clientGet, errorMessage } from "@/lib/api";
import { CONSTITUTION_COVERAGE, formatDate, shortSha } from "@/lib/site";
import { dictionary, type Locale } from "@/lib/i18n";
import type {
  ActDetailResponse,
  DiffResponse,
  RevisionResponse,
  Section,
  SectionHistoryEntry,
  TocItem,
} from "@/lib/types";

type View = { toc: TocItem[]; sections: Section[] };

function StatusBadge({ status, label }: { status: string; label: string }) {
  const tone =
    status === "in_force"
      ? "bg-good"
      : status === "upcoming"
        ? "bg-subtle text-accent"
        : "bg-bad";
  return <span className={`badge ${tone}`}>{label}</span>;
}

export default function ActWorkspace({
  detail,
  locale = "en",
}: {
  detail: ActDetailResponse;
  locale?: Locale;
}) {
  const t = dictionary(locale).act;
  const { act, revisions } = detail;
  const sortedRevisions = [...revisions].sort((a, b) =>
    b.commit_date.localeCompare(a.commit_date),
  );
  const [view, setView] = useState<View>({ toc: detail.toc, sections: detail.sections });
  const [selectedSha, setSelectedSha] = useState("");
  const [revisionError, setRevisionError] = useState("");
  const [mode, setMode] = useState<"clean" | "diff">("clean");
  const [diffFrom, setDiffFrom] = useState(sortedRevisions[1]?.commit_sha ?? "");
  const [diffTo, setDiffTo] = useState(sortedRevisions[0]?.commit_sha ?? "");
  const [diff, setDiff] = useState<DiffResponse | null>(null);
  const [diffError, setDiffError] = useState("");
  const [diffLoading, setDiffLoading] = useState(false);
  const [historyFor, setHistoryFor] = useState<string | null>(null);
  const [sectionHistory, setSectionHistory] = useState<SectionHistoryEntry[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyError, setHistoryError] = useState("");

  async function toggleHistory(sectionNum: string, id: string) {
    if (historyFor === id) {
      setHistoryFor(null);
      return;
    }
    setHistoryFor(id);
    setSectionHistory([]);
    setHistoryError("");
    setHistoryLoading(true);
    try {
      const data = await clientGet<{ revisions: SectionHistoryEntry[] }>(
        `/api/acts/${encodeURIComponent(act.act_id)}/sections/${encodeURIComponent(sectionNum)}/history`,
      );
      setSectionHistory(data.revisions);
    } catch (err) {
      setHistoryError(errorMessage(err));
    } finally {
      setHistoryLoading(false);
    }
  }

  async function selectRevision(sha: string) {
    setSelectedSha(sha);
    setRevisionError("");
    if (!sha) {
      setView({ toc: detail.toc, sections: detail.sections });
      return;
    }
    try {
      const data = await clientGet<RevisionResponse>(
        `/api/acts/${encodeURIComponent(act.act_id)}/revisions/${encodeURIComponent(sha)}`,
      );
      setView({ toc: data.toc, sections: data.sections });
    } catch (err) {
      setRevisionError(errorMessage(err));
    }
  }

  useEffect(() => {
    if (mode !== "diff" || !diffFrom || !diffTo) return;
    const controller = new AbortController();
    setDiffLoading(true);
    setDiffError("");
    clientGet<DiffResponse>(
      `/api/acts/${encodeURIComponent(act.act_id)}/diff?from=${encodeURIComponent(diffFrom)}&to=${encodeURIComponent(diffTo)}`,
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
        if (!controller.signal.aborted) setDiffLoading(false);
      });
    return () => controller.abort();
  }, [act.act_id, mode, diffFrom, diffTo]);

  const citation = `${act.title}${act.enacted ? ` (${act.enacted})` : ""} — BharatLaw, /acts/${act.act_id}`;

  return (
    <div className="shell py-8">
      <nav className="text-sm text-muted" aria-label="Breadcrumb">
        <Link className="link" href="/">Acts</Link>
        <span aria-hidden="true"> / </span>
        <span>{act.short_title || act.title}</span>
      </nav>

      {locale === "hi" && detail.fallback_to_en && (
        <div
          className="mt-5 rounded-md border border-line bg-subtle px-4 py-3 text-sm text-muted"
          data-testid="hi-fallback-banner"
        >
          {t.fallback}{" "}
          <Link className="link" href={`/acts/${act.act_id}?lang=en`} onClick={() => {
            document.cookie = "bharatlaw-lang=en; path=/; max-age=31536000; samesite=lax";
          }}>
            {t.switchEn}
          </Link>
        </div>
      )}

      <div className="mt-5 border-b border-line pb-7">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <h1 className="font-serif text-3xl leading-tight sm:text-4xl">{act.title}</h1>
            <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm text-muted">
              <StatusBadge status={act.status} label={dictionary(locale).status[act.status as keyof ReturnType<typeof dictionary>["status"]] ?? act.status.replaceAll("_", " ")} />
              {locale === "hi" && (
                <span
                  className="badge border border-line bg-subtle"
                  data-provenance={act.hi_source ?? "none"}
                >
                  {act.hi_source === "official" ? t.official : t.translated}
                </span>
              )}
              <span>Enacted <span className="font-mono">{act.enacted || "—"}</span></span>
              <span>Enforced <span className="font-mono">{act.enforced || "—"}</span></span>
              <span className="font-mono">{shortSha(act.latest_commit)}</span>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <CopyButton text={citation} label="Copy citation" className="btn" />
            <SaveButton
              bookmark={{
                type: "act",
                actId: act.act_id,
                label: act.title,
                detail: act.enforced,
                href: `/acts/${act.act_id}`,
              }}
            />
          </div>
        </div>

        {act.act_id === "constitution-1950" && (
          <div data-testid="coverage-note" className="mt-5 rounded-md border border-line bg-subtle px-4 py-3 text-sm text-muted">
            <p className="font-medium text-ink">Reconstructed coverage</p>
            <p>
              Verbatim amendment history is available for the Preamble and Articles{" "}
              {CONSTITUTION_COVERAGE.join(", ")}. Other Articles are outside this reconstruction.
            </p>
          </div>
        )}

        <div className="mt-6 flex flex-wrap items-end gap-4">
          <div>
            <label className="label" htmlFor="revision-select">Revision</label>
            <select
              id="revision-select"
              className="field w-auto min-w-56"
              value={selectedSha}
              onChange={(event) => void selectRevision(event.target.value)}
            >
              <option value="">Current text</option>
              {sortedRevisions.map((revision) => (
                <option key={revision.commit_sha} value={revision.commit_sha}>
                  {formatDate(revision.enforced_date || revision.commit_date)} · {revision.amending_act || revision.message.split(" — ")[0]}
                </option>
              ))}
            </select>
          </div>
          <div>
            <span className="label">Reading view</span>
            <div className="inline-flex rounded-md border border-line p-0.5">
              {(["clean", "diff"] as const).map((value) => (
                <button
                  key={value}
                  type="button"
                  aria-pressed={mode === value}
                  onClick={() => setMode(value)}
                  className={`rounded px-3 py-1.5 text-sm transition-colors ${mode === value ? "bg-accent text-white" : "hover:bg-subtle"}`}
                >
                  {value === "clean" ? "Clean Text" : "Show Amendment Diff"}
                </button>
              ))}
            </div>
          </div>
          {mode === "diff" && (
            <div className="flex flex-wrap gap-4">
              <div>
                <label className="label" htmlFor="diff-from">From</label>
                <select id="diff-from" className="field w-auto min-w-44" value={diffFrom} onChange={(e) => setDiffFrom(e.target.value)}>
                  <option value="">Original</option>
                  {sortedRevisions.map((revision) => (
                    <option key={revision.commit_sha} value={revision.commit_sha}>
                      {formatDate(revision.enforced_date || revision.commit_date)} · {shortSha(revision.commit_sha)}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="label" htmlFor="diff-to">To</label>
                <select id="diff-to" className="field w-auto min-w-44" value={diffTo} onChange={(e) => setDiffTo(e.target.value)}>
                  {sortedRevisions.map((revision) => (
                    <option key={revision.commit_sha} value={revision.commit_sha}>
                      {formatDate(revision.enforced_date || revision.commit_date)} · {shortSha(revision.commit_sha)}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          )}
        </div>
        {revisionError && <p className="mt-3 text-sm text-accent">Could not load revision: {revisionError}</p>}
      </div>

      <div className="mt-8 grid gap-10 lg:grid-cols-[15rem_minmax(0,1fr)]">
        <aside className="lg:sticky lg:top-20 lg:max-h-[calc(100vh-6rem)] lg:self-start lg:overflow-y-auto">
          <p className="eyebrow mb-3">Contents</p>
          {view.toc.length === 0 ? (
            <p className="text-sm text-muted">No contents available.</p>
          ) : (
            <nav aria-label="Table of contents" className="space-y-1 border-l border-line">
              {view.toc.map((item) => (
                <a
                  key={item.id}
                  href={`#${item.id}`}
                  className="block border-l-2 border-transparent py-1.5 pl-3 text-sm leading-snug text-muted transition-colors hover:border-accent hover:text-accent"
                >
                  <span className="mr-2 font-mono text-xs">{item.section_num}</span>
                  {item.heading || "Untitled"}
                </a>
              ))}
            </nav>
          )}
          <p className="mt-6 text-xs text-muted">
            Headings are listed by section; the API does not expose chapter metadata.
          </p>
        </aside>

        <div className="min-w-0 reading">
          {mode === "clean" ? (
            <>
              {view.sections.length === 0 && (
                <p className="card text-sm text-muted">No section text available for this revision.</p>
              )}
              {view.sections.map((section) => (
                <article key={section.id} id={section.id} className="border-b border-line py-8 first:pt-0">
                  <div className="mb-4 flex flex-wrap items-start justify-between gap-3">
                    <div>
                      <p className="font-mono text-xs text-accent">{section.section_num}</p>
                      <h2 className="mt-1 font-serif text-2xl leading-snug">{section.heading || "Untitled section"}</h2>
                    </div>
                    <div className="flex flex-wrap items-center gap-1">
                      <a className="btn-ghost font-mono text-xs" href={`#${section.id}`} title="Permalink to section">#</a>
                      <button
                        type="button"
                        className="btn-ghost"
                        aria-expanded={historyFor === section.id}
                        aria-label={`History for section ${section.section_num}`}
                        onClick={() => void toggleHistory(section.section_num, section.id)}
                      >
                        History
                      </button>
                      <SaveButton
                        compact
                        bookmark={{
                          type: "section",
                          actId: act.act_id,
                          label: `${act.title} · ${section.section_num}`,
                          detail: section.heading,
                          href: `/acts/${act.act_id}#${section.id}`,
                        }}
                      />
                    </div>
                  </div>
                  <SectionBody body={section.body_md} />
                  {historyFor === section.id && (
                    <div data-testid="section-history" className="mt-5 rounded-md border border-line bg-subtle p-4 font-sans">
                      <p className="label">Commits touching section {section.section_num}</p>
                      {historyLoading && <p className="text-sm text-muted">Loading history…</p>}
                      {historyError && <p className="text-sm text-accent">History unavailable: {historyError}</p>}
                      {!historyLoading && !historyError && sectionHistory.length === 0 && (
                        <p className="text-sm text-muted">No revisions touched this section.</p>
                      )}
                      {!historyLoading && !historyError && (
                        <ol className="space-y-3 text-sm">
                          {sectionHistory.map((entry) => (
                            <li key={entry.commit_sha} className="flex flex-wrap items-start justify-between gap-2">
                              <div className="min-w-0">
                                <p className="font-medium">{entry.message}</p>
                                <p className="font-mono text-xs text-muted">
                                  {formatDate(entry.enforced_date || entry.commit_date)} · {shortSha(entry.commit_sha)} · {entry.change_type}
                                </p>
                                {entry.change_type === "modified" && (
                                  <div className="mt-2 text-xs leading-relaxed">
                                    {entry.words
                                      .filter((word) => word.op !== "equal")
                                      .map((word, i) => (
                                        <span
                                          key={i}
                                          className={
                                            word.op === "insert"
                                              ? "bg-good px-0.5 text-green-900"
                                              : "bg-bad px-0.5 text-red-900 line-through"
                                          }
                                        >
                                          {word.value}{" "}
                                        </span>
                                      ))}
                                  </div>
                                )}
                              </div>
                              {entry.prev_commit_sha && (
                                <Link
                                  className="link text-xs"
                                  href={`/compare?act=${encodeURIComponent(act.act_id)}&from=${encodeURIComponent(entry.prev_commit_sha)}&to=${encodeURIComponent(entry.commit_sha)}`}
                                >
                                  View diff
                                </Link>
                              )}
                            </li>
                          ))}
                        </ol>
                      )}
                    </div>
                  )}
                </article>
              ))}
            </>
          ) : (
            <div>
              <div className="mb-6 flex flex-wrap items-center justify-between gap-2 text-sm text-muted">
                <span>
                  Comparing{" "}
                  <span className="font-mono">{diffFrom ? shortSha(diffFrom) : "original"}</span> →{" "}
                  <span className="font-mono">{diffTo ? shortSha(diffTo) : "current"}</span>
                </span>
                <span className="font-mono text-xs">
                  <span className="bg-good px-1">added</span>{" "}
                  <span className="bg-bad px-1 line-through">removed</span>
                </span>
              </div>
              {diffLoading && <p className="text-sm text-muted">Loading diff…</p>}
              {diffError && (
                <p className="rounded-md border border-line bg-bad px-4 py-3 text-sm">
                  Diff unavailable ({diffError}). The API may not be running yet.
                </p>
              )}
              {!diffLoading && !diffError && diff && diff.sections.length === 0 && (
                <p className="text-sm text-muted">No differences between these revisions.</p>
              )}
              {!diffLoading && !diffError && diff?.sections.map((section, index) => (
                <article key={`${section.section_num}-${index}`} className="border-b border-line py-8 first:pt-0">
                  <div className="mb-4 flex flex-wrap items-center gap-3">
                    <span className="font-mono text-xs text-accent">{section.section_num}</span>
                    <h2 className="font-serif text-xl leading-snug">{section.heading || "Untitled section"}</h2>
                    <span className="badge">{section.status}</span>
                  </div>
                  <WordDiff words={section.words} />
                  <div className="mt-4 flex gap-2">
                    <CopyButton
                      text={`${section.heading || section.section_num} — ${citation}`}
                      label="Copy citation"
                      className="text-xs"
                    />
                    <SaveButton
                      compact
                      bookmark={{
                        type: "diff",
                        actId: act.act_id,
                        label: `${act.title} · diff ${section.section_num}`,
                        detail: `${shortSha(diffFrom)} → ${shortSha(diffTo)}`,
                        href: `/compare?act=${encodeURIComponent(act.act_id)}&from=${encodeURIComponent(diffFrom)}&to=${encodeURIComponent(diffTo)}`,
                      }}
                    />
                  </div>
                </article>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
