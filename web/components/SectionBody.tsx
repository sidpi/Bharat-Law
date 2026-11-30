import type { ReactNode } from "react";

// Only table markup from our own generated Markdown is passed through;
// everything else is escaped by React.
const TABLE_TAGS = new Set(["table", "thead", "tbody", "tfoot", "tr", "th", "td"]);

function sanitizeTable(html: string): string {
  return html
    .replace(/<\/?([a-zA-Z][a-zA-Z0-9]*)\b([^>]*)>/g, (whole, tag: string, attrs: string) => {
      const name = tag.toLowerCase();
      if (!TABLE_TAGS.has(name)) return "";
      const allowed = (
        attrs.match(/\b(?:colspan|rowspan|scope)\s*=\s*["']?[\w-]+["']?/gi) ?? []
      ).join(" ");
      return `<${whole.startsWith("</") ? "/" : ""}${name}${allowed ? ` ${allowed}` : ""}>`;
    })
    .replace(/javascript:/gi, "");
}

function Inline({ text }: { text: string }): ReactNode {
  return text.split(/(\*\*[^*]+\*\*)/g).map((part, index) =>
    part.startsWith("**") && part.endsWith("**") ? (
      <strong key={index}>{part.slice(2, -2)}</strong>
    ) : (
      part
    ),
  );
}

function TextChunk({ text }: { text: string }) {
  const lines = text.split("\n");
  const prose: string[] = [];
  const footnotes: string[] = [];
  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    if (trimmed.startsWith("> **[Footnote")) footnotes.push(trimmed.replace(/^>\s*/, ""));
    else prose.push(trimmed);
  }
  return (
    <>
      {prose.map((line, index) => (
        <p key={index}>
          <Inline text={line} />
        </p>
      ))}
      {footnotes.length > 0 && (
        <aside className="border-l-2 border-line pl-4 font-sans text-sm text-muted">
          {footnotes.map((note, index) => (
            <p key={index}>
              <Inline text={note} />
            </p>
          ))}
        </aside>
      )}
    </>
  );
}

export default function SectionBody({ body }: { body: string }) {
  const chunks = body.split(/(<table\b[\s\S]*?<\/table>)/gi).filter((part) => part.trim());
  return (
    <div className="statute-body space-y-4 font-serif text-[1.0625rem] leading-[1.75]">
      {chunks.map((chunk, index) =>
        /^<table/i.test(chunk.trim()) ? (
          <div
            key={index}
            className="overflow-x-auto text-sm font-sans"
            dangerouslySetInnerHTML={{ __html: sanitizeTable(chunk) }}
          />
        ) : (
          <TextChunk key={index} text={chunk} />
        ),
      )}
    </div>
  );
}
