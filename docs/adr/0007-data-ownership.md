# 0007. One action layer, one writer

Status: accepted

## Context

An earlier draft gave each worker its own Postgres schema (`probe-worker` owned probe runs and answers, `copilot` owned sessions and drafts) and combined three rules: every capability is an action in `core-api`, no service reads another service's schema, and workers are Temporal workers with no HTTP API. Together they left worker-owned rows with no way to be read. "Show me the answers of this run" had no endpoint until ClickHouse arrived a milestone later, and `core-api` could not create the run row it was supposed to authorize.

The textbook microservice answer is that each service owns its tables and exposes its own API. That rule exists mainly so separate teams can ship without coordinating. Aperture has one maintainer and is delivered by agents, so that benefit is small today, while the cost is paid in full: a migration tool, an authorization check and a public contract per service.

## Decision

- `core-api` is the only public API and the only writer of Postgres. It owns one schema per module: `tenancy`, `catalog`, `probe`, `crawl`, `content`, `agent`, `alerts`.
- `probe-worker`, `copilot` and `crawler` are stateless. They return results through Temporal activities that a `core-api` worker runs, which saves the rows and the outbox event in one transaction.
- Services stay separate where the workload differs: `collector` for public high-volume ingestion, the Python workers for slow LLM calls, the Go services for bursty I/O, `analytics` with its own store (ClickHouse) and query API.
- High-volume facts never pass through `core-api`. They go from `collector` through Redpanda to ClickHouse.
- `notifier` keeps one private table, its delivery ledger, because it exists only to make delivery idempotent and nobody reads it.

## Alternatives considered

- **Each worker owns its tables and exposes an API; `core-api` is a facade.** The textbook shape. Rejected for now: three migration tools (Flyway, alembic, goose), tenant isolation and authorization implemented three times, and an extra public contract per worker, with no team boundary to justify it.
- **Workers own their tables; `core-api` builds read projections from their events.** Rejected: every screen becomes eventually consistent, and `core-api` would consume the topics it also triggers, which puts a cycle in the event graph.
- **Workers write `core-api`'s schemas directly.** Rejected: it breaks schema ownership and bypasses the action layer's authorization.

## Keeping the textbook option open

A module must be liftable into its own service, with its own database, without rewriting it. These rules hold from the first module and each is a check:

- One schema per module, with its own migration directory. No foreign key and no query crosses a schema; another module's row is referenced by id only. A schema test asserts there is no cross-schema foreign key.
- A module reaches another module only through its published interface or its events. Spring Modulith's verification fails the build otherwise.
- Every state change a module makes is published as an event through the outbox, so a consumer never needs the table.
- Workers reach state only through activities named in `proto/aperture/workflows/v1`. Which process runs a persist activity is deployment, not design.
- Public paths are grouped by module in the OpenAPI file, so the edge can route a path prefix to a new service without changing a client.

Extract a module when one of these is true, and record it in a new ADR:

- A separate team or contributor group owns it and is blocked by `core-api` releases.
- Its write load bounds another module's throughput, measured.
- It needs a different store, runtime or availability target than `core-api`.

Extraction is then: point the module's schema at its own database, deploy the module as a service that runs its own persist activities, and route its path prefix to it.

## Consequences

- Every screen has a read path from the milestone that creates its data.
- Membership, role and tenant isolation are enforced once, and there is one OpenAPI file and one authorization matrix.
- `core-api` grows to seven modules in one deployable and releases them together. Its write throughput bounds probe throughput until the probe module is extracted.
- Each scored answer takes one extra hop through a `core-api` activity.
- The rule "one deployable, one Postgres schema" in `AGENTS.md` becomes "one schema per module, one writer per schema".
