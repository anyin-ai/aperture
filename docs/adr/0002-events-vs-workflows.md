# 0002. Events for data, workflows for work

Status: accepted

## Context

Aperture has two kinds of activity. High-volume facts (web beacons, crawler hits, scored probe answers) arrive continuously and are never updated. Goal-directed work (a probe run of thousands of LLM calls, a crawl, an agent session, a content draft waiting a week for approval) has a start, an end, retries and human waits. Temporal now hosts agent frameworks such as Pydantic AI inside workflows, so the choice is no longer Temporal or an agent framework.

## Decision

- Facts stream through Redpanda as CloudEvents in the Protobuf format, are processed by Kafka Streams and loaded into ClickHouse by Redpanda Connect. No workflow per event.
- Goal-directed work is a Temporal workflow. Agents run inside workflows with Pydantic AI; model and tool calls are activities.
- Services publish domain events at workflow boundaries: `core-api` through Spring Modulith's event publication registry and Kafka externalization, workers through an idempotent producer with a deterministic event id.
- Every event and every domain row carries `workspace_id`.

## Consequences

- Retries, fan-in, schedules and human waits are adopted from Temporal instead of hand-built sagas.
- Workflow code must stay deterministic; replay tests against checked-in histories run on every pull request.
- Consumers must tolerate duplicate delivery; a double-delivery test runs against every consumer.
