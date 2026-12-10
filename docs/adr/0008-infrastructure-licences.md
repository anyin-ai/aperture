# 0008. Licences of what we link and what we run

Status: accepted

## Context

Aperture is MIT and self-hosted: an operator runs our images next to infrastructure we chose. ADR 0000 delegates dependency licence policy to this ADR (its initial draft asked for "an OSI licence compatible with shipping Aperture self-hosted"). Read strictly, a binary permissive-only rule excludes Redpanda (source-available) and the Grafana stack (AGPL), which the design runs as separate containers, as well as unmodified file-level weak-copyleft libraries (`MPL-2.0`), unavoidable Spring Boot runtime JARs (`EPL-2.0` / `GPL-2.0-only WITH Classpath-exception-2.0`), and dev/test-only tooling (`EPL-2.0`). The rule needs to state what it applies to and classify licences by shipping risk.

## Decision

### Shipped linked code (three tiers)

- **Tier A — general allow-list (linked into shipped artifacts, no per-crate review):**
  - Permissive licences: `MIT`, `MIT-0`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `0BSD`, `CC0-1.0`, `Unicode-3.0`, `Unicode-DFS-2016`, `UPL-1.0`, `PSF-2.0`, `EDL-1.0`, `BSL-1.0` (Boost), and `OFL-1.1` (for fonts and data).
  - Unmodified file-level weak copyleft: `MPL-2.0`, provided upstream MPL files remain unmodified and no MPL source is copied into Aperture's own modules. This unlocks crates such as `progenitor` / `progenitor-client` without inlining MPL client source.
- **Tier B — linked in unmodified binary form, attributed and listed per artifact in `quality/dependencies.yaml`:**
  - `EPL-2.0`, `GPL-2.0-only WITH Classpath-exception-2.0`, and `CDDL-1.0` / `CDDL-1.1`.
  - Unavoidable Spring Boot runtime JARs covered here include `jakarta.annotation:jakarta.annotation-api` and `ch.qos.logback:logback-classic` / `logback-core`.
- **Tier C — never linked into shipped artifacts:**
  - `GPL` (without Classpath Exception), `AGPL`, `LGPL` (unless dynamically linked and replaceable, such as `@img/sharp-libvips`), `SSPL`, Business Source, `EUPL`, Commons Clause, and non-commercial licences.

### Scope: shipped artifacts vs dev/test

- The licence gate applies to artifacts we ship: runtime lockfile entries reachable from shipped binaries, container images and client bundles.
- Test-only and build-only dependencies (for example JUnit Jupiter under `EPL-2.0`, or `dataflow-nullaway`) are recorded for visibility, not gated as shipped code (following `cargo-deny`'s `include-dev = false` model).

### Separate-container infrastructure and data files

- **Infrastructure that runs as its own container**, unmodified, may be source-available or AGPL. Each such component is named here with the open interface that lets an operator replace it:

  | Component | Licence kind | Replaceable through |
  |---|---|---|
  | Redpanda | Source-available | The Kafka protocol |
  | Grafana, Loki, Tempo, Mimir | AGPL | OpenTelemetry |
  | k6 (development and CI only) | AGPL | Not shipped |

- We never modify or embed these, and our images do not contain them.
- **Data files** follow the same split. Geo-IP data is supplied by the operator, or is DB-IP Lite with its attribution.

### Evolution

- Spec 001 will introduce `quality/dependencies.yaml` to hold the allow-list and per-artifact Tier B exceptions, which will evolve through reviewed pull requests rather than a permanent freeze.
- Adding a row to the separate-container infrastructure table, or moving a Tier C licence into an allowed tier, requires a change to this ADR.

## Alternatives considered

- **Permissive licences everywhere.** Rejected: it excludes the broker and the observability stack with no comparable replacement at this footprint, rules out unmodified file-level weak-copyleft libraries (`MPL-2.0`, such as `progenitor` / `progenitor-client`), and blocks unavoidable Spring Boot runtime JARs (`jakarta.annotation:jakarta.annotation-api`, `ch.qos.logback:logback-classic` / `logback-core`) and dev/test tooling (`EPL-2.0`, such as JUnit Jupiter) that remain compatible with shipping Aperture under MIT.
- **A frozen allow-list.** Rejected: polyglot dependency trees across Java, Rust, TypeScript, Python and Go legitimately add new permissive or per-artifact Tier B entries as milestones land. Making `quality/dependencies.yaml` editable through reviewed pull requests avoids churn while preserving ADR governance for Tier C and separate-container infrastructure.
- **Apache Kafka in place of Redpanda.** Permissive, but heavier on one machine. Kept open: the decision for clusters is taken at M6, and nothing in our code depends on Redpanda beyond the Kafka protocol.

## Consequences

- An operator who cannot run AGPL or source-available software can swap each named separate-container component behind its open interface.
- `quality/dependencies.yaml` and the automated licence check will be introduced by spec 001's delivery tooling (no active CI licence job runs on `main` yet), and extended to enforce Tier B per-artifact lists and shipped-artifact vs dev/test scope classification as checks expand.
- Once enforced, the check will distinguish shipped runtime dependencies, dev/test dependencies and separate-container infrastructure by where each appears (runtime lockfile scope, dev/test scope, or a Compose and Helm image list): Tier A is allowed generally (`MPL-2.0` unmodified and uncopied), Tier B requires an attributed per-artifact entry in `quality/dependencies.yaml`, Tier C fails on shipped artifacts, and dev/test-only dependencies are recorded without gating shipped code.
- Once `quality/dependencies.yaml` is introduced, adding or adjusting Tier A entries or per-artifact Tier B exceptions will go through a reviewed pull request; adding an infrastructure row or moving a Tier C licence still requires changing this ADR.
