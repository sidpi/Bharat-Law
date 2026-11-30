export const REPO_URL = "https://github.com/bharatlaw/bharatlaw";

export const CONSTITUTION_COVERAGE = [
  "PREAMBLE", "13", "15", "16", "19", "21", "31", "32", "39", "43", "45", "51",
  "102", "191", "246", "279", "300", "326", "330", "332", "334", "352", "368",
  "21A", "39A", "43B", "51A", "246A", "279A", "300A", "330A", "332A", "334A",
];

export const QUICK_ACTS = [
  { slug: "constitution-1950", title: "Constitution of India", note: "1950 · Articles", match: /constitution/i },
  { slug: "bharatiya-nyaya-sanhita", title: "Bharatiya Nyaya Sanhita (BNS) 2023", note: "2023 · Criminal code", match: /nyaya|bns/i },
  { slug: "indian-contract-act", title: "Indian Contract Act 1872", note: "1872 · Contracts", match: /contract/i },
  { slug: "companies-act", title: "Companies Act 2013", note: "2013 · Corporate law", match: /companies/i },
  { slug: "dpdp-act", title: "DPDP Act 2023", note: "2023 · Data protection", match: /digital personal|dpdp/i },
  { slug: "rti-act", title: "RTI Act 2005", note: "2005 · Transparency", match: /right to information|rti/i },
] as const;

export function formatDate(value: string): string {
  if (!value) return "—";
  const date = new Date(value.length === 10 ? `${value}T00:00:00Z` : value);
  return Number.isNaN(date.getTime())
    ? value
    : date.toLocaleDateString("en-IN", {
        day: "numeric",
        month: "short",
        year: "numeric",
        timeZone: "UTC",
      });
}

export function shortSha(sha: string): string {
  return sha ? sha.slice(0, 8) : "—";
}
