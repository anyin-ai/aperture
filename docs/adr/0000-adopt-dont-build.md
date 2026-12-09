# 0000. Adopt, don't build

Status: accepted

## Context

Aperture is eight services in five languages, built and maintained by one person with coding agents. Every concern we hand-write (parsing, auth, retries, outboxes, UI primitives, crypto) is code we must test, secure and keep current in every language it appears in.

## Decision

Our code is the domain plus thin glue. Anything that is not Aperture's differentiator comes from a maintained library, service or open specification.

- We build: visibility analysis and scoring, the action layer and domain model, ingestion and classification rules, agent routing and content workflows, the CLI command tree, MCP tool mapping, product screens.
- We adopt everything else, including UI components (shadcn/ui, assistant-ui, Ory Elements), CLI parsing and output (clap, anstream, comfy-table), the outbox (Spring Modulith), the event envelope (CloudEvents), retries and schedules (Temporal), sinks (Redpanda Connect), secret encryption (Tink) and identity (Ory).
- Adoption bar for any new dependency: maintained, more than one maintainer or a backing organisation, a licence that fits ADR 0008, works in our language and under Bazel, and usable by coding agents. "Maintained" means a release in the last twelve months and fixes or commits in the last six.
- Open-source Ory (Kratos, Hydra, Keto, Oathkeeper) meets the bar and needs no exception. Checked against each project's repository on 3 Dec 2026: all four are at v26.2.0 (20 Mar 2026), with v25.4.0 (7 Nov 2025) before it, and the last commit on each default branch is from 27 to 29 Jul 2026. Ory backs all four and each is Apache-2.0. The margin is thin: without new commits the four fall below the bar at the end of January 2027, and without a release on 20 Mar 2027. The nightly report will say so; the response is then decided in an ADR.
- Building something on the adopt side needs its own ADR naming the candidates and why each failed the bar.

## Consequences

- The verifier checks every new direct dependency against the bar and records the evidence. A nightly report flags existing dependencies that fall below it.
- Banned packages, with their replacements, live in `quality/dependencies.yaml`.
- We accept upstream release cadence and breaking changes as the cost; Renovate keeps upgrades small.
- The first bar asked for a release in the last six months. Open-source Ory and the Rust config crate first chosen both failed it, which showed the bar measured cadence, not maintenance. Amended on 1 Dec 2026. Under the amended bar Ory passes, so the exception first written for it was removed on 3 Dec 2026.
