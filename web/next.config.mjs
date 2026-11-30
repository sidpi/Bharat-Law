import path from "node:path";

/** @type {import('next').NextConfig} */
const nextConfig = {
  // npm workspaces hoist deps to the repo root, which is the correct tracing root.
  outputFileTracingRoot: path.join(process.cwd(), ".."),
  // Legacy shortcut used by the smoke test and older bookmarks.
  async redirects() {
    return [
      {
        source: "/acts/constitution-of-india",
        destination: "/acts/constitution-1950",
        permanent: false,
      },
    ];
  },
};

export default nextConfig;
