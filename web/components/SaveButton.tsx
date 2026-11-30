"use client";

import type { Bookmark } from "@/lib/bookmarks";
import { makeBookmark, useBookmarks } from "@/lib/bookmarks";

export default function SaveButton({
  bookmark,
  compact = false,
}: {
  bookmark: Omit<Bookmark, "id" | "createdAt">;
  compact?: boolean;
}) {
  const { bookmarks, add, remove } = useBookmarks();
  const target = makeBookmark(bookmark);
  const saved = bookmarks.some((item) => item.id === target.id);

  return (
    <button
      type="button"
      aria-pressed={saved}
      className={`btn-ghost ${compact ? "px-2 py-1 text-xs" : ""}`}
      onClick={() => (saved ? remove(target.id) : add(target))}
    >
      <span aria-hidden="true">{saved ? "★" : "☆"}</span> {saved ? "Saved" : "Save"}
    </button>
  );
}
