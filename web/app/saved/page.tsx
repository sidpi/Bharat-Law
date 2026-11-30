import type { Metadata } from "next";
import SavedClient from "@/components/SavedClient";

export const metadata: Metadata = {
  title: "Saved bookmarks",
  description: "Locally saved acts, sections and revision diffs.",
};

export default function SavedPage() {
  return (
    <div className="shell py-12">
      <p className="eyebrow">Your reading list</p>
      <h1 className="mt-3 font-serif text-4xl">Saved</h1>
      <p className="mt-3 max-w-2xl text-muted">
        Bookmarks for Acts, sections and diffs live only in this browser. Nothing is uploaded.
      </p>
      <div className="mt-10">
        <SavedClient />
      </div>
    </div>
  );
}
