# 0001. Polyglot Bazel monorepo

Status: accepted

## Context

Aperture adds tenancy, web and crawler ingestion, streaming analytics, durable workflows, agents and an MCP server. These need different runtimes, and each is best served by its own language.

## Decision

- One repository for every service, app, contract and deployment file, built with Bazel (bzlmod).
- Languages follow the runtime profile of each service: Java (Spring Boot, Spring Modulith, Kafka Streams) for the core domain and analytics, Rust for the ingestion edge and the CLI, Python for LLM and agent workers, Go for the crawler and notifier, TypeScript for the web app, the workbench and the MCP server, Swift for a later macOS app.
- Bazel owns proto codegen, backend builds, container images and dependency-direction checks. The TypeScript apps build with pnpm and are wrapped as Bazel targets until after M2.
- Each language has one lockfile and one version of each direct dependency. Java builds with Bazel only, so it has one dependency list.
- `core-api` is packaged by `spring-boot-loader-tools` driven from Bazel. A small tool calls Spring Boot's `Repackager` with the deployable's own jar and its runtime classpath, and writes a layered Spring Boot jar. Bazel's deploy jar is not used for Spring Boot: it keeps only the first `AutoConfiguration.imports` it meets, and the application loses its auto-configuration. `rules_spring` was considered and fails the adoption bar (last release February 2025). Spike evidence is in the delivery pull request of spec 000.

## Consequences

- Large up-front setup before product code compiles. M0 is a walking skeleton for this reason.
- Cross-service imports become impossible through Bazel `visibility` plus a `bazel query` test.
- The repackaging tool and its Bazel rule are ours to maintain. They follow the `Repackager` API across Spring Boot upgrades.
- A fast local loop may use a service's native toolchain where that toolchain shares Bazel's lockfile (Cargo, Go, uv, pnpm). Java runs through Bazel.
