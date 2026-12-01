# 0001. Polyglot Bazel monorepo

Status: accepted

## Context

Aperture adds tenancy, web and crawler ingestion, streaming analytics, durable workflows, agents and an MCP server. These need different runtimes, and each is best served by its own language.

## Decision

- One repository for every service, app, contract and deployment file, built with Bazel (bzlmod).
- Languages follow the runtime profile of each service: Java (Spring Boot, Spring Modulith, Kafka Streams) for the core domain and analytics, Rust for the ingestion edge and the CLI, Python for LLM and agent workers, Go for the crawler and notifier, TypeScript for the web app, the workbench and the MCP server, Swift for a later macOS app.
- Bazel owns proto codegen, backend builds, container images and dependency-direction checks. The TypeScript apps build with pnpm and are wrapped as Bazel targets until after M2.
- Each language has one lockfile and one version of each direct dependency. Java builds with Bazel only, so it has one dependency list.

## Consequences

- Large up-front setup before product code compiles. M0 is a walking skeleton for this reason.
- Cross-service imports become impossible through Bazel `visibility` plus a `bazel query` test.
- A fast local loop may use a service's native toolchain where that toolchain shares Bazel's lockfile (Cargo, Go, uv, pnpm). Java runs through Bazel.
