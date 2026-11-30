import type { Metadata } from "next";
import CopyButton from "@/components/CopyButton";

export const metadata: Metadata = {
  title: "REST & MCP API",
  description: "curl examples for every BharatLaw REST endpoint and MCP client configuration.",
};

const BASE = "http://127.0.0.1:8181";

const ENDPOINTS = [
  {
    path: "GET /api/search?q=&branch=",
    description: "Instant search across titles, aliases, act numbers and clause text. branch is optional.",
    curl: `curl '${BASE}/api/search?q=BNS&branch=main'`,
  },
  {
    path: "GET /api/acts?status=&branch=",
    description: "List acts, optionally filtered by status (in_force, upcoming, repealed) and branch.",
    curl: `curl '${BASE}/api/acts?status=in_force&branch=main'`,
  },
  {
    path: "GET /api/acts/:actId",
    description: "Current text: act metadata, table of contents, sections and revision history.",
    curl: `curl '${BASE}/api/acts/constitution-1950'`,
  },
  {
    path: "GET /api/acts/:actId/revisions/:sha",
    description: "A full snapshot at one commit.",
    curl: `curl '${BASE}/api/acts/constitution-1950/revisions/<sha>'`,
  },
  {
    path: "GET /api/acts/:actId/diff?from=&to=",
    description: "Word-level diff of two revisions. from and to are commit SHAs.",
    curl: `curl '${BASE}/api/acts/constitution-1950/diff?from=<sha>&to=<sha>'`,
  },
  {
    path: "GET /api/amendments?branch=main|upcoming",
    description: "Amendments ordered by commit_date DESC.",
    curl: `curl '${BASE}/api/amendments?branch=main'`,
  },
  {
    path: "GET /healthz",
    description: "Liveness check.",
    curl: `curl '${BASE}/healthz'`,
  },
];

const MCP_CONFIG = `{
  "mcpServers": {
    "bharatlaw": {
      "transport": "streamable-http",
      "url": "http://127.0.0.1:8181/mcp"
    }
  }
}`;

const MCP_INIT = `curl -X POST '${BASE}/mcp' \\
  -H 'Content-Type: application/json' \\
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"1"}}}'`;

const TOOLS = [
  { name: "search_indian_laws", args: "{ query: string, branch?: \"main\" | \"upcoming\" }" },
  { name: "get_act_section", args: "{ act_id: string, section_num: string, revision?: string }" },
  { name: "get_amendment_history", args: "{ act_id: string, branch?: string }" },
  { name: "diff_act_revisions", args: "{ act_id: string, from: string, to: string }" },
];

export default function ApiDocsPage() {
  return (
    <div className="shell py-12">
      <p className="eyebrow">Developer reference</p>
      <h1 className="mt-3 font-serif text-4xl">REST &amp; MCP API</h1>
      <p className="mt-3 max-w-2xl text-muted">
        All REST responses are JSON with snake_case field names. The MCP endpoint is JSON-RPC 2.0
        Streamable HTTP. Source of truth: <code className="font-mono text-sm">docs/ARCHITECTURE.md</code>.
      </p>

      <section className="mt-12">
        <h2 className="font-serif text-2xl">REST endpoints</h2>
        <div className="mt-5 space-y-4">
          {ENDPOINTS.map((endpoint) => (
            <div key={endpoint.path} className="card">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <h3 className="font-mono text-sm text-accent">{endpoint.path}</h3>
                <CopyButton text={endpoint.curl} label="Copy curl" className="text-xs" />
              </div>
              <p className="mt-2 text-sm text-muted">{endpoint.description}</p>
              <pre className="mt-3 overflow-x-auto rounded-md border border-line bg-subtle p-3 font-mono text-xs leading-relaxed">
                <code>{endpoint.curl}</code>
              </pre>
            </div>
          ))}
        </div>
      </section>

      <section className="mt-12">
        <h2 className="font-serif text-2xl">MCP client configuration</h2>
        <p className="mt-2 text-sm text-muted">
          Add this to your MCP client (the exact key names vary by client). The server runs on port 8181.
        </p>
        <div className="card mt-5">
          <div className="flex items-center justify-between gap-3">
            <h3 className="font-mono text-sm text-accent">mcpServers.bharatlaw</h3>
            <CopyButton text={MCP_CONFIG} label="Copy JSON" className="text-xs" />
          </div>
          <pre className="mt-3 overflow-x-auto rounded-md border border-line bg-subtle p-3 font-mono text-xs leading-relaxed">
            <code>{MCP_CONFIG}</code>
          </pre>
        </div>
        <div className="card mt-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <h3 className="font-mono text-sm text-accent">POST /mcp — initialize</h3>
            <CopyButton text={MCP_INIT} label="Copy curl" className="text-xs" />
          </div>
          <pre className="mt-3 overflow-x-auto rounded-md border border-line bg-subtle p-3 font-mono text-xs leading-relaxed">
            <code>{MCP_INIT}</code>
          </pre>
        </div>
      </section>

      <section className="mt-12">
        <h2 className="font-serif text-2xl">MCP tools</h2>
        <ul className="mt-5 grid gap-4 sm:grid-cols-2">
          {TOOLS.map((tool) => (
            <li key={tool.name} className="card">
              <p className="font-mono text-sm text-accent">{tool.name}</p>
              <p className="mt-2 font-mono text-xs text-muted">{tool.args}</p>
            </li>
          ))}
        </ul>
      </section>

      <section className="mt-12">
        <h2 className="font-serif text-2xl">Configuration</h2>
        <p className="mt-2 text-sm text-muted">
          The API listens on <code className="font-mono">127.0.0.1:8181</code>. Override the server-side
          base with <code className="font-mono">API_BASE_URL</code> and the browser base with{" "}
          <code className="font-mono">NEXT_PUBLIC_API_BASE_URL</code>. CORS is open (<code className="font-mono">*</code>).
        </p>
      </section>
    </div>
  );
}
