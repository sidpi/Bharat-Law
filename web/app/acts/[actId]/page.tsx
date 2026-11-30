import type { Metadata } from "next";
import Link from "next/link";
import ActWorkspace from "@/components/ActWorkspace";
import { errorMessage, serverGet, tryGetAct } from "@/lib/api";
import { withLang } from "@/lib/i18n";
import { getLocale } from "@/lib/i18n-server";
import type { ActDetailResponse } from "@/lib/types";

export const dynamic = "force-dynamic";

type Params = { params: Promise<{ actId: string }> };

export async function generateMetadata({ params }: Params): Promise<Metadata> {
  const { actId } = await params;
  const detail = await tryGetAct(actId);
  if (!detail) return { title: "Act unavailable" };
  return {
    title: detail.act.title,
    description: `${detail.act.title} — clean statutory text, amendments and citations.`,
  };
}

export default async function ActPage({ params }: Params) {
  const { actId } = await params;
  const locale = await getLocale();
  let detail: ActDetailResponse | null = null;
  let error = "";
  try {
    detail = await serverGet<ActDetailResponse>(
      withLang(`/api/acts/${encodeURIComponent(actId)}`, locale),
    );
  } catch (err) {
    error = errorMessage(err);
  }

  if (!detail) {
    return (
      <div className="shell py-20">
        <p className="eyebrow">Act unavailable</p>
        <h1 className="mt-3 font-serif text-3xl">Could not load this Act</h1>
        <p className="mt-3 max-w-xl text-muted">
          {error || "The API did not return this act."} The API may not be running yet — start it with{" "}
          <code className="font-mono text-sm">make dev</code> and reload.
        </p>
        <Link className="btn mt-6 inline-flex" href="/">Back to search</Link>
      </div>
    );
  }

  return <ActWorkspace detail={detail} locale={locale} />;
}
