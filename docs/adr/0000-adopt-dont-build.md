# 0000. Adopt, don't build

Status: accepted

## Context

Aperture is eight services in five languages, built and maintained by one person with coding agents. Every concern we hand-write (parsing, auth, retries, outboxes, UI primitives, crypto) is code we must test, secure and keep current in every language it appears in.

## Decision

Our code is the domain plus thin glue. Anything that is not Aperture's differentiator comes from a maintained library, service or open specification.

- We build: visibility analysis and scoring, the action layer and domain model, ingestion and classification rules, agent routing and content workflows, the CLI command tree, MCP tool mapping, product screens.
- We adopt everything else, including UI components (shadcn/ui, assistant-ui, Ory Elements), CLI parsing and output (clap, anstream, comfy-table), the outbox (Spring Modulith), the event envelope (CloudEvents), retries and schedules (Temporal), sinks (Redpanda Connect), secret encryption (Tink) and identity (Ory).
- **Adoption bar for any new direct dependency** (advisory-first and risk-tiered):
  - **Licence:** complies with ADR 0008.
  - **Security and maintenance advisories:** required at adoption — zero open applicable RustSec or OSV CVEs or unmaintained advisories on the code path we use. CI currently runs OSV scans on pull requests and pushes to `main`; a planned nightly scan (not yet running on `main`) will flag newly published advisories and newly unmaintained direct dependencies.
  - **Activity and health signal:** commits or maintainer issue activity in the last 12 months, **or** a release in the last 24 months, **or** — for a finished, feature-complete utility — no unmaintained advisory and a responsive tracker.
  - **Maintainer diversity (risk-tiered):** single-maintainer libraries (for example `comfy-table`, `thiserror`, `schemars`, `jaq-core`) are accepted and recorded as such; **more than one maintainer or a backing organisation** is required strictly for **security-sensitive surfaces** (auth, crypto, transport, deserialization, sandboxing).
  - **Fit:** works in our language and under Bazel, and is usable by coding agents.
- Open-source Ory (Kratos, Hydra, Keto, Oathkeeper) meets the licence, activity, and security-sensitive maintainer-diversity criteria and needs no exception. Dated repository evidence checked on 3 Dec 2026: all four are at v26.2.0 (20 Mar 2026), with v25.4.0 (7 Nov 2025) before it, the last commit on each default branch is from 27 to 29 Jul 2026, Ory backs all four (meeting the security-sensitive maintainer-diversity bar for auth), and each is Apache-2.0. That 3 Dec 2026 check did not include an advisory audit; applicable CVEs and unmaintained advisories are checked separately at adoption and on pull requests and pushes in CI, with ongoing nightly advisory and maintenance-health monitoring planned (not yet running on `main`). If any component is flagged, the response is decided in an ADR.
- Hand-building something on the adopt side needs its own ADR naming the candidates considered and why each failed the bar.

## Alternatives considered

- **Fixed release-and-commit cadence veto** (originally a release in the last 6 months; later a release in the last 12 months and commits in the last 6). Rejected: stable, feature-complete libraries and slower-releasing infrastructure fail a pure calendar gate despite having no security issues and active maintenance.
- **More than one maintainer or a backing organisation for every dependency.** Rejected: widely used single-maintainer libraries (such as `comfy-table`, `thiserror`, `schemars`, `jaq-core`) would require routine exceptions or force worse substitutes; scoping the requirement to security-sensitive surfaces targets real blast radius.

## Consequences

- The verifier checks every new direct dependency against the bar and records the evidence (including single-maintainer status when applicable).
- Today CI runs OSV scans on pull requests and pushes to `main`; a planned nightly scan (not yet running on `main`) will check existing direct dependencies for newly published RustSec or OSV CVEs, newly unmaintained advisories, and stalled maintenance health.
- Banned packages, with their replacements, live in `quality/dependencies.yaml`.
- We accept upstream release cadence and breaking changes as the cost; Renovate keeps upgrades small.
- History of the bar: the first bar asked for a release in the last 6 months, which open-source Ory and the Rust config crate first chosen both failed; it was amended on 1 Dec 2026 to a 12-month release and 6-month commit bar (under which Ory passed and its exception was removed on 3 Dec 2026). That calendar-and-headcount veto still penalised stable single-maintainer and feature-complete libraries, so on 10 Dec 2026 it was replaced with the advisory-first, risk-tiered bar above.
