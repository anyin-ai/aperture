# 0000. Adopt, don't build

Status: accepted

## Context

Aperture v2 is eight services in five languages, built and maintained by one person with coding agents. Every concern we hand-write (parsing, auth, retries, outboxes, UI primitives, crypto) is code we must test, secure and keep current in every language it appears in.

## Decision

Our code is the domain plus thin glue. Anything that is not Aperture's differentiator comes from a maintained library, service or open specification.

- We build: visibility analysis and scoring, the action layer and domain model, ingestion and classification rules, agent routing and content workflows, the CLI command tree, MCP tool mapping, product screens.
- We adopt everything else, including UI components (shadcn/ui, assistant-ui, Ory Elements), CLI parsing and output (clap, miette, comfy-table), the outbox (Spring Modulith), the event envelope (CloudEvents), retries and schedules (Temporal), sinks (Redpanda Connect), secret encryption (Tink) and identity (Ory).
- Adoption bar for any new dependency: a release in the last six months, more than one maintainer or a backing organisation, an OSI licence compatible with shipping Aperture self-hosted, works in our language and under Bazel, and usable by coding agents.
- Building something on the adopt side needs its own ADR naming the candidates and why each failed the bar.

## Consequences

- The verifier checks every new direct dependency against the bar and records the evidence. A nightly report flags existing dependencies that fall below it.
- Banned packages, with their replacements, live in `quality/dependencies.yaml`.
- We accept upstream release cadence and breaking changes as the cost; Renovate keeps upgrades small.
