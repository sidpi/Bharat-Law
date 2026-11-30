"use client";

import Link from "next/link";
import { useState } from "react";
import type { BookmarkType } from "@/lib/bookmarks";
import { makeBookmark, useBookmarks } from "@/lib/bookmarks";

const TYPES: { value: BookmarkType; label: string }[] = [
  { value: "act", label: "Act" },
  { value: "section", label: "Section" },
  { value: "diff", label: "Diff" },
];

export default function SavedClient() {
  const { bookmarks, hydrated, add, remove, clear } = useBookmarks();
  const [type, setType] = useState<BookmarkType>("act");
  const [actId, setActId] = useState("");
  const [label, setLabel] = useState("");
  const [detail, setDetail] = useState("");
  const [href, setHref] = useState("");

  function submit(event: React.FormEvent) {
    event.preventDefault();
    if (!actId.trim() || !label.trim() || !href.trim()) return;
    add(makeBookmark({ type, actId: actId.trim(), label: label.trim(), detail: detail.trim(), href: href.trim() }));
    setLabel("");
    setDetail("");
    setHref("");
  }

  return (
    <div className="grid gap-12 lg:grid-cols-[20rem_minmax(0,1fr)]">
      <section>
        <h2 className="font-serif text-2xl">Add a bookmark</h2>
        <p className="mt-2 text-sm text-muted">
          Stored in this browser&apos;s localStorage — no account, no sync.
        </p>
        <form onSubmit={submit} className="mt-6 space-y-4 rounded-lg border border-line bg-subtle p-5">
          <div>
            <label className="label" htmlFor="save-type">Type</label>
            <select id="save-type" className="field" value={type} onChange={(e) => setType(e.target.value as BookmarkType)}>
              {TYPES.map((item) => <option key={item.value} value={item.value}>{item.label}</option>)}
            </select>
          </div>
          <div>
            <label className="label" htmlFor="save-act">Act id</label>
            <input id="save-act" className="field font-mono" placeholder="constitution-1950" value={actId} onChange={(e) => setActId(e.target.value)} required />
          </div>
          <div>
            <label className="label" htmlFor="save-label">Title</label>
            <input id="save-label" className="field" placeholder="Article 19 — Free speech" value={label} onChange={(e) => setLabel(e.target.value)} required />
          </div>
          <div>
            <label className="label" htmlFor="save-detail">Note (optional)</label>
            <input id="save-detail" className="field" value={detail} onChange={(e) => setDetail(e.target.value)} />
          </div>
          <div>
            <label className="label" htmlFor="save-href">Link</label>
            <input id="save-href" className="field font-mono" placeholder="/acts/constitution-1950#s-19" value={href} onChange={(e) => setHref(e.target.value)} required />
          </div>
          <button type="submit" className="btn-primary w-full">Add bookmark</button>
        </form>
      </section>

      <section>
        <div className="mb-5 flex items-center justify-between gap-3">
          <h2 className="font-serif text-2xl">Saved ({hydrated ? bookmarks.length : "…"})</h2>
          {hydrated && bookmarks.length > 0 && (
            <button type="button" className="btn-ghost text-xs" onClick={clear}>Clear all</button>
          )}
        </div>
        {!hydrated && <p className="text-sm text-muted">Loading bookmarks…</p>}
        {hydrated && bookmarks.length === 0 && (
          <p className="card text-muted">Nothing saved yet. Use the form or the ☆ Save buttons on an Act page.</p>
        )}
        <div className="space-y-8">
          {TYPES.map((item) => {
            const group = bookmarks.filter((bookmark) => bookmark.type === item.value);
            if (group.length === 0) return null;
            return (
              <div key={item.value}>
                <h3 className="eyebrow mb-3">{item.label}s</h3>
                <ul className="space-y-3">
                  {group.map((bookmark) => (
                    <li key={bookmark.id} className="card flex flex-wrap items-start justify-between gap-3">
                      <div className="min-w-0">
                        <Link className="font-serif text-lg hover:text-accent" href={bookmark.href}>
                          {bookmark.label}
                        </Link>
                        {bookmark.detail && <p className="mt-0.5 text-sm text-muted">{bookmark.detail}</p>}
                        <p className="mt-1 break-all font-mono text-xs text-muted">{bookmark.actId} · {bookmark.href}</p>
                      </div>
                      <button
                        type="button"
                        className="btn-ghost text-xs"
                        onClick={() => remove(bookmark.id)}
                        aria-label={`Remove ${bookmark.label}`}
                      >
                        Remove
                      </button>
                    </li>
                  ))}
                </ul>
              </div>
            );
          })}
        </div>
      </section>
    </div>
  );
}
