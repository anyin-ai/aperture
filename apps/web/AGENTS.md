# web

The Aperture web app (Next.js, standalone output), served at `/` behind the edge. It reaches core-api only over HTTP through the edge (`/api/...`), never by importing service code.

## Check

```
bazel test //apps/web/...
```

## Build and run

- `bazel build //apps/web:next` runs `next build --webpack` inside Bazel (Turbopack cannot run in the sandbox).
- `bazel run //apps/web:image_load` loads `aperture/web:dev` into Docker.
- The Next.js config is `next.standalone.mjs`: rules_js generates `next.config.mjs` around it.

## Configuration

Keys are declared in `src/config.ts` and loaded by `@aperture/platform/config` when the server starts (`src/instrumentation.ts`). A configuration error stops the server. Only keys marked `public` may reach the browser.
