# 0008. Licences of what we link and what we run

Status: accepted

## Context

Aperture is MIT and self-hosted: an operator runs our images next to infrastructure we chose. ADR 0000 asks for "an OSI licence compatible with shipping Aperture self-hosted". Read strictly, that excludes Redpanda (source-available) and the Grafana stack (AGPL), which the design uses, while an earlier draft rejected another AGPL component for the same reason. The rule needs to say what it applies to.

## Decision

- **Code linked into what we ship** (libraries in our binaries, images and client bundles) must carry either a permissive licence on the allow-list or a named file-level weak-copyleft licence on the allow-list (`MPL-2.0`), provided upstream MPL files remain unmodified (any modification to an MPL file is published under MPL-2.0) and no MPL source is copied into Aperture's own modules (for example, `progenitor` / `progenitor-client` used without inlining MPL client source).
- **Test-only dependencies** never linked into shipped production binaries, images or client bundles may carry a named weak-copyleft test licence on the allow-list (`EPL-2.0`, for example JUnit 5).
- **Infrastructure that runs as its own container**, unmodified, may be source-available or AGPL. Each such component is named here with the open interface that lets an operator replace it:

  | Component | Licence kind | Replaceable through |
  |---|---|---|
  | Redpanda | Source-available | The Kafka protocol |
  | Grafana, Loki, Tempo, Mimir | AGPL | OpenTelemetry |
  | k6 (development and CI only) | AGPL | Not shipped |

- We never modify or embed these, and our images do not contain them.
- **The allow-list is generated, then frozen.** A dry run over the dependency set of M0 produces the first list; a human reviews it once. After that a new licence needs a change to the list in the same pull request.
- **Data files** follow the same split. Geo-IP data is supplied by the operator, or is DB-IP Lite with its attribution.

## Alternatives considered

- **Permissive licences everywhere.** Rejected: it excludes the broker and the observability stack with no comparable replacement at this footprint, and rules out file-level weak-copyleft libraries (`MPL-2.0`, such as `progenitor`) and test-only tooling (`EPL-2.0`, such as JUnit 5) that remain compatible with shipping Aperture under MIT.
- **Apache Kafka in place of Redpanda.** Permissive, but heavier on one machine. Kept open: the decision for clusters is taken at M6, and nothing in our code depends on Redpanda beyond the Kafka protocol.

## Consequences

- An operator who cannot run AGPL or source-available software can swap each named component behind its interface.
- The licence check distinguishes linked production code, test-only dependencies and run infrastructure by where a dependency appears (lockfile scope, or a Compose and Helm image list), and enforces the allow-list category for each (`MPL-2.0` unmodified and uncopied in linked code; `EPL-2.0` restricted to test-only scope).
- Adding a row to the table above, or allowing another weak-copyleft licence, is a decision, so it needs a change to this ADR.
