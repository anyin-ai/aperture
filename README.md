# Aperture

**AI visibility infrastructure.** How visible is a brand inside AI systems, why, and what should it do about it?

Aperture probes what AI systems say about a brand, measures what AI crawlers and AI referrals do on its site, and checks what the site offers them. Self-hosted, bring your own model keys.

## Status

Aperture is being rebuilt from scratch as v2. Nothing in this branch runs yet. The first milestone (M0) is a walking skeleton: one command brings up the stack, seeds personas, and opens a console where you can sign in as each persona.

The previous version (FastAPI backend, Next.js frontend) is preserved at the [`v0-legacy`](https://github.com/anyin-ai/aperture/tree/v0-legacy) tag.

## Architecture in one paragraph

A polyglot monorepo built with Bazel. Eight services, each owning one bounded context: `core-api` (Java, Spring Modulith) for tenancy, catalog and the action layer every client calls; `probe-worker` and `copilot` (Python, Pydantic AI on Temporal) for LLM probes and agents; `analytics` (Java, Kafka Streams) for facts in ClickHouse; `collector` (Rust) for web and crawler ingestion; `crawler` and `notifier` (Go); `mcp-server` (TypeScript). Clients are the console (Next.js), the `aperture` CLI (Rust) and, later, a native macOS app. Events for data, workflows for work: facts stream through Redpanda, goal-directed work runs as Temporal workflows. Ory handles identity at the edge. The decisions and their reasons are in [docs/adr](docs/adr).

## How work is done here

Read [AGENTS.md](AGENTS.md). Four principles apply to every change: adopt, don't build; behavior by example; nobody grades their own work; evidence, not gut feeling.

## License

[MIT](LICENSE)
