"use client";

import { useCallback, useEffect, useState } from "react";

export type BookmarkType = "act" | "section" | "diff";

export type Bookmark = {
  id: string;
  type: BookmarkType;
  actId: string;
  label: string;
  detail: string;
  href: string;
  createdAt: number;
};

const KEY = "bharatlaw:bookmarks:v1";
const EVENT = "bookmarks-changed";

function parse(value: string | null): Bookmark[] {
  if (!value) return [];
  try {
    const data: unknown = JSON.parse(value);
    return Array.isArray(data) ? (data as Bookmark[]) : [];
  } catch {
    return [];
  }
}

export function readBookmarks(): Bookmark[] {
  if (typeof window === "undefined") return [];
  return parse(window.localStorage.getItem(KEY));
}

function writeBookmarks(next: Bookmark[]) {
  window.localStorage.setItem(KEY, JSON.stringify(next));
  window.dispatchEvent(new Event(EVENT));
}

export function makeBookmark(
  input: Omit<Bookmark, "id" | "createdAt">,
): Bookmark {
  return { ...input, id: `${input.type}|${input.href}`, createdAt: Date.now() };
}

export function useBookmarks() {
  const [bookmarks, setBookmarks] = useState<Bookmark[]>([]);
  const [hydrated, setHydrated] = useState(false);

  useEffect(() => {
    const sync = () => {
      setBookmarks(readBookmarks());
      setHydrated(true);
    };
    sync();
    window.addEventListener(EVENT, sync);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(EVENT, sync);
      window.removeEventListener("storage", sync);
    };
  }, []);

  const add = useCallback((bookmark: Bookmark) => {
    const next = readBookmarks();
    if (!next.some((item) => item.id === bookmark.id)) {
      writeBookmarks([bookmark, ...next]);
    }
  }, []);

  const remove = useCallback((id: string) => {
    writeBookmarks(readBookmarks().filter((item) => item.id !== id));
  }, []);

  const clear = useCallback(() => writeBookmarks([]), []);

  return { bookmarks, hydrated, add, remove, clear };
}
