# Aperture

**AI visibility infrastructure.** How visible is a brand inside AI systems like ChatGPT, Google AI Overviews and Perplexity? Why, and what should it do about it?

Aperture probes what AI systems say about a brand, measures what AI crawlers and AI referrals do on its site, and checks what the site offers them. Self-hosted, bring your own model keys.

## Status

[Boot](specs/000-boot/spec.md) shipped. `./aperture dev up` starts the local stack. Its eight acceptance cases remain required.

M0b: ordinary CI also requires all 57 [delivery tooling](specs/001-delivery-tooling/plan.md) cases. The owner reviews evidence manually until the protected checks are activated. Later features remain blocked until enforcement is confirmed. The first local probe comes before shared access under a separate spec.

An earlier version was removed because it was built without this care. It is kept at the tag `v0-legacy`.

## Goals

This is a one-person project with two kinds of goals, and both shape the design.

### What the project is for

- **Answer three questions for a brand:** what do AI systems say about it, what do AI crawlers and AI referrals do on its site, and what does the site offer them.
- **Turn the answers into work:** briefs, drafts, alerts and agent sessions, not only charts.
- **Self-hosted and open.** One machine with Docker Compose is a supported install. Model keys belong to whoever runs it.
- **Honest numbers.** Every figure says how the surface was reached, because an API answer is a proxy for what the consumer product shows.

### What I want to learn by building it

Some choices here cost more than a small product needs. That cost is deliberate.

- **Running a polyglot system with real boundaries.** Eight services in five languages (Java, Rust, Python, Go, TypeScript), each chosen for its runtime, in one Bazel monorepo.
- **Durable workflows and streaming side by side:** Temporal for work that has a goal and an end, Kafka-protocol streams and ClickHouse for facts.
- **Identity done properly** with adopted parts (Ory) instead of a hand-written login.
- **Whether one person can deliver with coding agents and still trust the result.** Four roles in separate sessions, on different agents and models, graded by evidence instead of by reading every line.

Where a learning goal and a product goal pull apart, the ADR for that decision says which one won.

## Architecture in one paragraph

A polyglot monorepo built with Bazel. `core-api` (Java, Spring Modulith) is the action layer: the only public API and the only writer of Postgres, with one module per bounded context. `probe-worker` and `copilot` (Python on Temporal) run LLM probes and agents and hold no data. `analytics` (Java, Kafka Streams) deduplicates facts and serves queries over ClickHouse. `collector` (Rust) ingests web and crawler traffic. `crawler` and `notifier` are Go. `mcp-server` is TypeScript. Clients are the web app (Next.js), the `aperture` CLI (Rust) and, later, a native macOS app. A workbench (Angular) is the visual companion of `aperture dev`, for development only. Events for data, workflows for work. Ory handles identity at the edge.

## Where to read

| To learn                                 | Read                                             |
| ---------------------------------------- | ------------------------------------------------ |
| The architecture and the milestones      | [docs/architecture.html](docs/architecture.html) |
| Why each decision was made               | [docs/adr](docs/adr)                             |
| The rules every change follows           | [AGENTS.md](AGENTS.md)                           |
| How a feature is delivered, role by role | [docs/agents](docs/agents/README.md)             |
| What is built first                      | [specs](specs)                                   |
| The words we use                         | [docs/glossary.md](docs/glossary.md)             |

`docs/architecture.html` is a single file. Open it in a browser from a checkout.

## How work is done here

Four principles apply to every change: adopt, don't build; behavior by example; nobody grades their own work; evidence, not gut feeling. A feature is three pull requests: the spec, then the tests, then the code with its verification. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
