import { join } from "node:path";

export default {
  output: "standalone",
  outputFileTracingRoot: join(import.meta.dirname, "../.."),
  reactStrictMode: true,
  poweredByHeader: false,
  transpilePackages: ["@aperture/platform"],
  typescript: { ignoreBuildErrors: true },
};
