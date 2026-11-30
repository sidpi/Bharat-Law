import type { WordChange } from "@/lib/types";

export default function WordDiff({ words }: { words: WordChange[] }) {
  if (words.length === 0) {
    return <p className="font-serif italic text-muted">No text in this revision.</p>;
  }
  return (
    <p className="whitespace-pre-wrap font-serif text-[1rem] leading-[1.8]">
      {words.map((change, index) => (
        <span
          key={index}
          className={
            change.op === "insert"
              ? "rounded-sm bg-good px-0.5 text-ink"
              : change.op === "delete"
                ? "rounded-sm bg-bad px-0.5 text-ink line-through"
                : undefined
          }
        >
          {change.value}
        </span>
      ))}
    </p>
  );
}
