# 006. First local probe: plan

## What enters

- **Command:** `aperture dev probe` in the Rust development CLI, with preview, one authorized request, offline replay and ADR 0011 JSON success and error output for those invocations. These are the only new command behaviors for RED. The actor is the developer with access to this host. No API operation, role check, screen, container, migration, shared row, event or change to OpenAPI or Protobuf.
- **Local process:** one non-web Java entry point built with the existing Bazel Java toolchain. A separate `java_binary` under `services/core-api` can own the probe analysis without bringing up Spring, listening on a port, reading service configuration or entering the server image. Isolate its sources from the existing recursive `core_api` glob with a Bazel subpackage. No new deployable or language.
- **Dependencies:** the official OpenAI Java SDK behind a narrow adapter and WireMock standalone solely as a temporary test fixture. No SDK types in analysis. No domain code in platform libraries.
- **Local state:** one versioned JSON file per successful probe. The developer supplies the input and deletes retained evidence. No background cleanup, upload or analytics.

[ADR 0014](../../docs/adr/0014-delivery-checks.md) places this host-only probe before shared access. The [M1 architecture](../../docs/architecture.html) and ADRs 0001, 0002 and 0005–0007 still govern shared probes, workers, tenancy and data ownership. [Spec 001](../001-delivery-tooling/spec.md) supplies delivery checks only; it introduces no CLI flags or Cargo feature.

## Command contract

Accept `--input @file` or `--input -` for one UTF-8 JSON object as in the spec (8 KiB maximum). Reject duplicate or unknown keys and invalid values. Require a name, zero to eight aliases (each term 1–64 Unicode scalar values after trimming), one ASCII DNS domain with at least two labels, and one nonblank question up to 512 UTF-8 bytes in `en-US`. No control characters. Lowercase the domain, remove one final root dot, and reject schemes, ports, IPs, wildcards and paths. Use the same literal term rule as for mentions on the whole question, including links, and reject the domain anywhere in it ignoring ASCII case.

- `--save ID --input @file --dry-run` previews the target, exact request body below, timeout, retries, estimate and its limits, confirmation and estimate flags, and file to be created. Accept without either flag or a readable credential. No secret resolution, network, evidence writes or prompting.
- `--save ID --input @file --confirm gpt-5.4-mini --max-estimate-microusd N` authorizes just this invocation. `N` is an unsigned integer in millionths of a US dollar. Missing or wrong confirmation fails even on a terminal. No flag defaults from config, environment, agent detection or piped input. A repeated invocation needs new consent; an existing destination fails before dispatch.
- Optional `--fixture-port PORT` selects a simulated surface for local development. Only a decimal port 1024–65535 on literal `http://127.0.0.1:PORT/v1/responses`, only the fixed public dummy value `aperture-fixture-only`, only synthetic data. Reject any other credential before opening a connection; construct the dummy authorization header from the constant. Label the origin `simulated` throughout. Never fall back to live or accept the dummy for live use. Same request, adapter, checks and analysis in both cases.
- `--replay ID` accepts none of the request flags. No credential lookup, clock refresh, network, writes or fallback to a new probe. Validate the entire record and recompute from `input` and `observation` even when `analysis` disagrees. Identical records give identical JSON, including array order. Replay establishes repeatability, not authenticity.

### Request and spending

One non-streaming `POST https://api.openai.com/v1/responses` in live use. No custom host, proxy, redirect, follow-up, continuation, retry or polling. Disable both SDK retries and underlying transport replays, including connection retries. Apply a 30-second wall-clock deadline from dispatch through reading the body. Bound the decompressed body to 256 KiB before parsing. The only variable content below is `input`, exactly the question. No brand metadata, domain filter, location inference from locale, previous messages or tools other than web search.

```json
{
  "model": "gpt-5.4-mini",
  "instructions": "Answer in en-US.",
  "input": "Which tools help teams plan shifts?",
  "tools": [{ "type": "web_search" }],
  "tool_choice": "required",
  "include": ["web_search_call.action.sources"],
  "max_tool_calls": 1,
  "max_output_tokens": 1000,
  "store": false,
  "stream": false
}
```

Version 1 uses a fixed planning allowance of 10,000 input tokens **including an assumed search contribution**, 1,000 output tokens and one web search tool call. At standard rates checked 20 Dec 2026 this is `7,500 + 4,500 + 10,000 = 22,000` micro-USD. Permit equality. The allowance is an estimate, never a provider-enforced input or dollar cap. Actual search content, billing units, rates and charges after timeouts can differ. `max_tool_calls` limits built-in tool calls, not the number of underlying searches or pages. No remote price or token lookup. Do not silently change the estimate or switch models.

### Output and errors

Use [ADR 0011 §§2, 4–7](../../docs/adr/0011-ai-native-cli.md). Reuse the root global `--json` and `Cli::try_parse()` interception, including when parsing fails with `--json` before `--`. Accept the flag before or after the command. Keep help and version text at exit 0. No prompts. Under JSON capture or suppress child streams, including launcher noise. Success: exit 0, empty stderr, one compact UTF-8 JSON object plus LF on stdout:

- Preview: `schema_version: 1`, `mode: "preview"`, `origin` (`live` or `simulated`), `file` (absolute path), `plan` with `method`, `url`, `body`, `timeout_seconds`, `retries`, `estimate_microusd`, `estimate_only: true`, `required_flags` (the two flag names) and `search_limit: "One web search tool call; the number of underlying searches can vary."`
- Measurement: `schema_version: 1`, `mode: "probe"` or `"replay"`, `file`, `origin`, `surface: "openai.responses.web_search"`, `recorded_at`, `requested_model`, `actual_model`, `provider_request_id`, `usage`, `analysis_version` and `analysis` as below. Keep external strings in JSON data fields only; escape controls. Text mode gives the same preview or a short summary of origin, API surface, mode, both flags, counts and file. Leave external prose and links in the evidence; never render commands or add terminal escapes from data. No consumer answer display.

Failure: stdout empty; one compact JSON line plus LF on stderr with `schema_version: 1` and `error` containing `code`, safe nonempty `message` and `hint`, `next_actions` (array of safe command strings), `retryable: false`, `exit_code` equal to process status. Same codes in text. Use fixed guidance only. For missing consent give the exact authorized retry using validated ID, fixed model, estimate limit and, if selected, numeric fixture port; use `--input -` with a hint to resupply the same JSON rather than interpolating a file name. Never automatically repeat a potentially billed request.

| Exit | Code and condition |
|---|---|
| 1 | `LOCAL_FAILURE` for local execution or publication failure |
| 2 | `INVALID_INPUT` for usage, config, invalid ID or limits; `CONFIRMATION_REQUIRED`, `ESTIMATE_LIMIT_REQUIRED`, `PROMPT_NAMES_BRAND`, `FIXTURE_KEY_REQUIRED` as in AC-2 |
| 3 | `ESTIMATE_EXCEEDED`, `EVIDENCE_EXISTS`, `EVIDENCE_MISSING`, `EVIDENCE_UNSUPPORTED` for unknown schema or analysis version, `EVIDENCE_INVALID` for malformed or oversized evidence |
| 4 | `CREDENTIAL_REQUIRED` for absent or blank credential; `CREDENTIAL_REJECTED` for provider 401 |
| 5 | `GROUNDING_MISSING` for missing search evidence; `RESPONSE_INVALID` for incomplete, malformed, unsafe or oversized responses; `PROVIDER_FAILED` for other HTTP or transport failures; `PROVIDER_TIMEOUT` for deadline expiry |

Set `may_have_taken_effect: true` when dispatch may have occurred, including interruption, timeout or failed local persistence afterwards. In that case `next_actions` contains only `aperture dev probe --replay ID --json` to check for saved evidence. A missing file says nothing about billing. No fabricated zero usage or negative verdict on failure.

## Evidence schema and analysis version 1

`$HOME/.aperture/probes/ID.json`, ID matching `[a-z0-9][a-z0-9_-]{0,47}`. Private directory (0700), regular file (0600), no symlinks or traversal, atomic create without replacement. Check before spending and enforce at publication too. Maximum 1 MiB per file including analysis. Reject overflows whole; never truncate into a different answer. Leave no partial file on failure. Keep outside the checkout until the developer deletes it; deleting the file removes Aperture's copy. No promise about provider retention, terminal captures or backups.

The following is also the complete recipe for a hand-authored replay fixture. Use the spec's input and reply, `recorded_at` of `2026-12-01T10:00:00Z`, and the request above. Set `observation.provider_request_id` directly to `req_demo_006`. Replay needs only this file, with no headers, journal or prior successful command.

| Field | Stored value |
|---|---|
| `schema_version`, `analysis_version` | Integers `1`, `1`; change the latter when matching or offset semantics change |
| `origin`, `surface`, `recorded_at` | `simulated` or `live`, `openai.responses.web_search`, UTC RFC 3339 capture time |
| `input`, `request`, `estimate_microusd` | Submitted object, exact JSON body without transport headers, `22000`; `requested_model` in stdout comes from `request.model` |
| `observation` | `status: "completed"`, `actual_model` from response `model`, `provider_request_id`, `usage` with `input_tokens` and `output_tokens`, `search`, `text`, `annotations` |
| `observation.search` | `id`, `status: "completed"`, `action: "search"`, `consulted_urls` in provider order from `web_search_call.action.sources` |
| `observation.annotations` | Ordered original `url_citation` objects with `type`, `title`, `url`, `start_index`, `end_index` from the assistant's `output_text` |
| `analysis` | `mentioned`, `brand_domain_cited`, `mentions` and `citations`. Each mention has `term` (configured spelling), `start`, `end`, `excerpt`. Each citation has `url`, `title`, `start`, `end`, `brand_domain` (boolean). |

Read only the `x-request-id` response header for `provider_request_id`. Accept a single value matching `[A-Za-z0-9_-]{1,128}` in full and containing no configured credential. For missing, repeated or unsafe values store explicit JSON `null`. Never substitute the response body ID or search ID. Replay requires the field, validates its shape and returns the stored value unchanged, including `null`. Never copy whole headers or persist credentials.

Retain the original answer text, annotations and search observations without normalization. Exclude headers, other provider fields, hidden reasoning, raw HTTP dumps and error bodies. Require one completed assistant message with one nonblank `output_text`, an annotations array, nonempty returned model and nonnegative integer usage. Ignore reasoning items. Reject refusals, ambiguous answers, invalid offsets or URLs, unsupported annotations and extra tools. Check response completion before grounding: require exactly one completed search with at least one URL source. Missing search evidence is `GROUNDING_MISSING`; an empty annotations array is valid. Replay applies the same validation, mapping bad content to `EVIDENCE_INVALID`.

1. Interpret spans as zero-based half-open Unicode scalar offsets in that text. Preserve provider indices. Exclude spans covered by annotations and literal HTTP(S) URLs (scheme through next whitespace or end) from mention matching. Match trimmed terms literally, ignoring ASCII case, without Unicode normalization. Reject adjacent Unicode letters, marks, digits or underscore on either side. Scan left to right, longest at each start, ties by name then input order, advancing past a match. Keep up to 24 scalar values of context on each side in `excerpt`.
2. Parse URLs locally with a maintained URL parser; require an absolute HTTP(S) URL with a DNS host and no user info. Compare only the lowercase ASCII host after removing one final root dot. Preserve citation order and repeats. Never infer a citation from `sources` or resolve or fetch URLs. Each answer flag is the existence of its own match.

## Boundaries and checks

- Rust owns clap, consent, files and presentation. Run the prebuilt Java executable directly via a fixed trusted path and bounded private pipes, without a shell, Bazel invocation at probe time or app-to-service dependency. Use the built development binary; the current root launcher starts Bazel and must not be handed a credential. Java owns request construction, provider observations and the same pure analysis for live, simulated and replay. No `core-api` HTTP client or alternate route around membership checks.
- Use a declared secret `openai.key` from `APERTURE_OPENAI_KEY` or `APERTURE_OPENAI_KEY_FILE` only. Reject both set, unreadable files, flags, YAML and unknown keys. Preview and replay never load credentials, so they cannot detect a secret pasted into free text. Pass the secret only to the scoped process that needs it. Scrub child environments including vendor overrides, JVM options and proxy settings. No ambient SDK configuration, build environment secrets, debug traces, telemetry, secrets in arguments or echoes in diagnostics. For an authorized probe, reject input containing the configured credential before dispatch and reject response bodies containing it before saving or printing content. Keep the fixture journal in memory and discard it after each case. Use only public synthetic inputs; arbitrary private data inside free text cannot be reliably detected.
- Golden checks for ADR 0011 envelopes, both flag positions, parse failures, poisoned child streams, terminal controls and credential echoes. Check unreadable secret files on preview/replay, both credential sources on dispatch, conflicts, unsafe paths, existing files, oversized records and bodies. Use WireMock for delayed responses, redirects, disconnects and retries: one journal entry even after failures, no second destination. Deny external egress in the harness, including during replay. Assert an actual model returned by the fake, never substitute the requested one.
- Run the spec's four named properties, Bazel dependency and image checks, Java and Rust unit checks and the applicable Tier 2 gates. Include evidence per row, changed-line mutation results, verifier flake run, independent model family and full human code read under the merged policy. No changes to protected tooling here.

## RED and order of work

1. **Before tests:** the merged 001 decision sets the order. Wait for the owner to confirm [001 enforcement](../001-delivery-tooling/plan.md#order-and-authority) from the landed base and for human approval and merge of this spec. This PR contains no tests.
2. **Independent test PR:** the owner supplies a [history-free export](../001-delivery-tooling/plan.md#independent-review) without implementation source, a pinned standalone runner and the clean base CLI. Use synthetic data in an isolated home with only local WireMock reachable. Prove `aperture dev --help` works and the journal records a control request, then reset to zero per row. AC-6/7 use self-contained files. Setup needs no proposed Java binary.
3. **RED:** run only the proposed 006 tests against the verified clean base. Discover and execute seven logical tests covering 23 cases exactly once per [required project](../001-delivery-tooling/plan.md#1-scenario-trace) (currently `test`). For every row, all earlier steps and controls must pass. The first failure must be a Playwright `expect` in the first `new:` step needing `dev probe`. Capture both streams and status; assert the specific success or error envelope before checking exit or absence. An unknown command can also exit 2 with zero requests. A throw, timeout or setup failure proves nothing. The owner checks each assertion against fresh [native RED evidence](../001-delivery-tooling/plan.md#3-red-proof).
4. **Separate delivery PR:** start implementation only after the owner reviews and merges the exact 006 test and fixture tree into Git as pending. The protected base selects that frozen set separately from required regressions; exclude unrelated pending tests. Both suites must pass. An independent Tier 2 verifier records `Required: 006-first-probe` and the verified change. Require [fresh protected CI evidence](../001-delivery-tooling/plan.md#4-verification-freshness) for the current base, final head and tested merge in one attempt. Only the owner-approved delivery merge promotes 006 to required.
5. **Live demo:** after delivery approval, only a human may preview and explicitly authorize a live probe with their own credential. Keep live evidence out of Git and PRs.

## Verify before implementing and primary sources

- [Responses create](https://developers.openai.com/api/reference/resources/responses/methods/create/), [web search](https://developers.openai.com/api/docs/guides/tools-web-search/), [GPT-5.4 mini](https://developers.openai.com/api/docs/models/gpt-5.4-mini/), [pricing](https://developers.openai.com/api/docs/pricing/) and [data controls](https://developers.openai.com/api/docs/guides/your-data/). Check the documented combination, cost assumptions and annotation units, especially non-BMP text. Use synthetic fixtures only. If incompatible, stop for a spec revision; never relax grounding, guess offsets or substitute a model. A fake cannot prove live availability or billing.
- [OpenAI Java 5.10.0](https://github.com/openai/openai-java/releases/tag/v5.10.0) (18 Dec 2026, OpenAI, [Apache-2.0](https://github.com/openai/openai-java/blob/v5.10.0/LICENSE)). The [SDK](https://github.com/openai/openai-java/blob/v5.10.0/README.md) supports custom OkHttp configuration and retries by default. Check pinned Bazel resolution, Jackson compatibility, body bounds, no redirects and exactly one attempt against the journal. If the SDK cannot enforce them with supported transport settings, block live use and revisit the adapter; no custom HTTP client.
- [WireMock 3.13.3](https://github.com/wiremock/wiremock/releases/tag/3.13.3) (15 Dec 2026, recent fixes, [multiple contributors](https://github.com/wiremock/wiremock/releases), [Apache-2.0](https://github.com/wiremock/wiremock/blob/3.13.3/LICENSE.txt)). [Standalone](https://wiremock.org/docs/standalone/java-jar/) supports loopback binding and dynamic ports; [verification](https://wiremock.org/docs/verifying/) exposes received requests and reset. Prefer the pinned standalone JAR on the existing JDK. If packaging fails, try the same release's official image bound only to loopback as a disposable fixture. If neither meets policy, stop for maintainer approval of an ADR before changing fakes. No handwritten stub or real fallback.
- These are candidates. Recheck ADRs 0000/0008 at adoption: release and commit windows, maintainers, licences, advisories, lockfile, agent usability and a clean Bazel build. Check the built launcher resolves the Java executable outside the test author's export without passing credentials to Bazel. If necessary supply the pair prebuilt in a trusted directory; fail closed if unavailable.
- Local reference: `v0-legacy` at `f32c40c`, `backend/app/services/{analysis.py,audit_service.py,llm/openai_service.py}`. Keep the useful alias and failed-answer distinctions. The earlier Chat Completions path cannot supply this grounding evidence; its retries, configurable URL and additive overlapping counts do not carry over.
