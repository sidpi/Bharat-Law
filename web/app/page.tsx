import Link from "next/link";
import InstantSearch from "@/components/InstantSearch";
import { serverGet } from "@/lib/api";
import { QUICK_ACTS } from "@/lib/site";
import { dictionary, withLang } from "@/lib/i18n";
import { getLocale } from "@/lib/i18n-server";
import type { SearchResponse } from "@/lib/types";

export const dynamic = "force-dynamic";

async function quickActHref(title: string, match: RegExp, slug: string, locale: "en" | "hi") {
  try {
    const { results } = await serverGet<SearchResponse>(
      withLang(`/api/search?q=${encodeURIComponent(title)}`, locale),
    );
    const hits = results ?? [];
    const found =
      hits.find((hit) => hit.act_id === slug) ??
      hits.find((hit) => match.test(hit.title)) ??
      hits[0];
    return { href: `/acts/${found?.act_id ?? slug}`, live: Boolean(found) };
  } catch {
    return { href: `/acts/${slug}`, live: false };
  }
}

export default async function HomePage() {
  const locale = await getLocale();
  const t = dictionary(locale);
  const cards = await Promise.all(
    QUICK_ACTS.map(async (act) => ({
      ...act,
      ...(await quickActHref(act.title, act.match, act.slug, locale)),
    })),
  );
  const catalogLive = cards.some((card) => card.live);

  return (
    <>
      <section className="border-b border-line">
        <div className="shell py-16 sm:py-24">
          <p className="eyebrow">{t.hero.eyebrow}</p>
          <h1 className="mt-4 max-w-4xl font-serif text-4xl leading-[1.1] tracking-tight sm:text-6xl">
            {t.hero.title} <span className="text-accent">{t.hero.accent}</span>
          </h1>
          <p className="mt-5 max-w-2xl text-lg text-muted">{t.hero.subtitle}</p>
          <div className="mt-9 max-w-3xl">
            <InstantSearch locale={locale} />
          </div>
        </div>
      </section>

      <section className="shell py-14">
        <div className="mb-6 flex flex-wrap items-end justify-between gap-3">
          <div>
            <p className="eyebrow">{t.home.start}</p>
            <h2 className="mt-2 font-serif text-2xl">{t.home.quick}</h2>
          </div>
          <Link className="btn" href="/amendments">
            {t.home.browse}
          </Link>
        </div>
        {!catalogLive && (
          <p className="mb-5 rounded-md border border-line bg-subtle px-4 py-3 text-sm text-muted">
            {t.home.offline}
          </p>
        )}
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {cards.map((act) => (
            <Link
              key={act.slug}
              href={act.href}
              className="card group transition-colors hover:border-accent"
            >
              <div className="flex items-start justify-between gap-3">
                <div>
                  <p className="font-mono text-xs text-muted">{act.note}</p>
                  <h3 className="mt-2 font-serif text-xl leading-snug">{act.title}</h3>
                </div>
                <span aria-hidden="true" className="text-muted transition-transform group-hover:translate-x-1">
                  →
                </span>
              </div>
            </Link>
          ))}
        </div>
      </section>

      <section className="shell pb-10">
        <div className="grid gap-4 border-t border-line pt-10 sm:grid-cols-3">
          <Link className="card hover:border-accent" href="/amendments">
            <h3 className="font-serif text-lg">{t.home.timeline}</h3>
            <p className="mt-1 text-sm text-muted">{t.home.timelineBody}</p>
          </Link>
          <Link className="card hover:border-accent" href="/compare">
            <h3 className="font-serif text-lg">{t.home.compare}</h3>
            <p className="mt-1 text-sm text-muted">{t.home.compareBody}</p>
          </Link>
          <Link className="card hover:border-accent" href="/api-docs">
            <h3 className="font-serif text-lg">{t.home.api}</h3>
            <p className="mt-1 text-sm text-muted">{t.home.apiBody}</p>
          </Link>
        </div>
      </section>
    </>
  );
}
