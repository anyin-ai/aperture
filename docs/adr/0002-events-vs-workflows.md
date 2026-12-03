# 0002. Events for data, workflows for work

Status: accepted

## Context

Aperture has two kinds of activity. High-volume facts (web beacons, crawler hits, scored probe answers) arrive continuously and are never updated. Goal-directed work (a probe run of thousands of LLM calls, a crawl, an agent session, a content draft waiting a week for approval) has a start, an end, retries and human waits. Temporal now hosts agent frameworks such as Pydantic AI inside workflows, so the choice is no longer Temporal or an agent framework.

## Decision

- Facts stream through Redpanda as CloudEvents in the Kafka binary mode: attributes travel as `ce_*` headers and the record value is the registry-framed Protobuf payload. Kafka Streams removes duplicates by event id, and Redpanda Connect loads ClickHouse. No workflow per event.
- Goal-directed work is a Temporal workflow. Agents run inside workflows with Pydantic AI; model and tool calls are activities.
- `core-api` publishes domain events through Spring Modulith's event publication registry, which is the outbox. Workers publish nothing: they return results to `core-api` (ADR 0007). Each topic has one producer, and `core-api` consumes none, so the topic graph has no cycle. Domain events are kept for a period; state topics are compacted and keyed by entity id.
- Every event carries the workspace as the attribute `workspaceid`. The rule for rows is in ADR 0005.

## Consequences

- Retries, fan-in, schedules and human waits are adopted from Temporal instead of hand-built sagas.
- Workflow code must stay deterministic; replay tests against checked-in histories run on every pull request.
- Consumers must tolerate duplicate and out-of-order delivery; a test delivers every event twice and out of order to every consumer. Each consumer has a dead-letter policy.
- The first version used the CloudEvents structured Protobuf format, which gives the schema registry one envelope schema for every topic. Amended on 1 Dec 2026.
