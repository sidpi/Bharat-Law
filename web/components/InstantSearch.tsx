"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { clientGet, errorMessage } from "@/lib/api";
import { browserLocale, dictionary, type Locale } from "@/lib/i18n";
import type { SearchResponse } from "@/lib/types";

const MATCH_LABEL: Record<string, string> = {
  title: "Act",
  alias: "Alias",
  number: "Act no.",
  fulltext: "Text",
};

// The API emits <mark> tokens around matched terms. Parse them into React
// text nodes; no HTML is ever injected, so snippet text cannot execute markup.
function MarkedSnippet({ text }: { text: string }) {
  const nodes: ReactNode[] = [];
  let marked = false;
  text.split(/(<mark>|<\/mark>)/).forEach((part, index) => {
    if (part === "<mark>") {
      marked = true;
    } else if (part === "</mark>") {
      marked = false;
    } else if (marked) {
      nodes.push(
        <mark key={index} className="rounded-sm bg-yellow-200/80 px-0.5 text-ink dark:bg-yellow-500/30">
          {part}
        </mark>,
      );
    } else {
      nodes.push(<span key={index}>{part}</span>);
    }
  });
  return <>{nodes}</>;
}

export default function InstantSearch({ locale: initialLocale }: { locale?: Locale }) {
  const locale = initialLocale ?? browserLocale();
  const t = dictionary(locale).search;
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    const term = query.trim();
    if (term.length < 2) {
      setResults(null);
      setError("");
      setLoading(false);
      return;
    }
    const controller = new AbortController();
    setLoading(true);
    setError("");
    const timer = window.setTimeout(async () => {
      try {
        const data = await clientGet<SearchResponse>(
          `/api/search?q=${encodeURIComponent(term)}`,
          controller.signal,
        );
        setResults(data);
      } catch (err) {
        if (!controller.signal.aborted) {
          setError(errorMessage(err));
          setResults(null);
        }
      } finally {
        if (!controller.signal.aborted) setLoading(false);
      }
    }, 220);

    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [query]);

  return (
    <div className="w-full">
      <div className="relative">
        <span aria-hidden="true" className="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-xl text-muted">
          ⌕
        </span>
        <input
          type="search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder={t.placeholder}
          aria-label={t.label}
          className="field rounded-lg py-4 pl-12 pr-24 font-serif text-lg shadow-sm"
        />
        <span className="pointer-events-none absolute right-4 top-1/2 -translate-y-1/2 font-mono text-xs text-muted">
          {loading ? t.searching : "↵"}
        </span>
      </div>

      <div aria-live="polite" className="mt-3">
        {error && (
          <p className="rounded-md border border-line bg-bad px-4 py-3 text-sm">
            {t.unavailable.replace("{error}", error)}
          </p>
        )}
        {results && !error && (
          <div className="overflow-hidden rounded-lg border border-line bg-paper shadow-sm">
            {results.results.length === 0 ? (
              <p className="px-4 py-5 text-sm text-muted">
                {t.empty.replace("{query}", results.query)}
              </p>
            ) : (
              <ul className="divide-y divide-line">
                {results.results.slice(0, 20).map((hit, index) => (
                  <li key={`${hit.act_id}-${hit.section_num}-${index}`}>
                    <Link
                      href={`/acts/${hit.act_id}${hit.section_num ? `#s-${hit.section_num}` : ""}`}
                      className="block px-4 py-3 transition-colors hover:bg-subtle"
                    >
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-medium">{hit.title}</span>
                        <span className="badge">{MATCH_LABEL[hit.match_type] ?? hit.match_type}</span>
                        {hit.section_num && (
                          <span className="font-mono text-xs text-muted">
                            {hit.heading ? `${hit.section_num} · ${hit.heading}` : hit.section_num}
                          </span>
                        )}
                      </div>
                      {hit.snippet && (
                        <p className="mt-1 line-clamp-2 font-serif text-sm text-muted">
                          <MarkedSnippet text={hit.snippet} />
                        </p>
                      )}
                    </Link>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
