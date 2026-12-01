# 0001. Rewrite as a polyglot Bazel monorepo

Status: accepted

## Context

v0 was a FastAPI backend and a Next.js frontend for running visibility audits against LLM providers. v2 adds tenancy, web and crawler ingestion, streaming analytics, durable workflows, agents and an MCP server. The v0 code shares neither its data model nor its runtime shape with v2, and keeping it alive would mean a migration nobody needs. v0 is preserved at the `v0-legacy` tag.

## Decision

- Delete v0 from `main` and start from an empty tree.
- One repository for every service, app, contract and deployment file, built with Bazel (bzlmod).
- Languages follow the runtime profile of each service: Java (Spring Boot, Spring Modulith, Kafka Streams) for the core domain and analytics, Rust for the ingestion edge and the CLI, Python for LLM and agent workers, Go for the crawler and notifier, TypeScript for the console and the MCP server, Swift for a later macOS app.
- Bazel owns proto codegen, backend builds, container images and dependency-direction checks. The TypeScript apps build with pnpm and are wrapped as Bazel targets until after M2.
- Each language has one lockfile and one version per library.

## Consequences

- Large up-front setup before product code compiles. M0 is a walking skeleton for this reason.
- Cross-service imports become impossible through Bazel `visibility` plus a `bazel query` test.
- `aperture dev run` uses each service's native toolchain for fast local loops; Bazel is for CI and release.
