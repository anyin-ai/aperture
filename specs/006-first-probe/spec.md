# 006. First local probe

## Outcome

A developer can preview one probe, authorize it once and see two independent answers: did the answer mention the brand, and did it cite the brand's domain? The developer can inspect the evidence and repeat the analysis offline. This measures a search-grounded API response, a proxy for what someone might see in a consumer product.

## Risk tier

Tier 2. A provider credential authorizes a potentially billable request. The answer and the local evidence are untrusted data.

Preview and replay never load credentials, so they cannot detect a secret pasted into free text. Keep secrets out of the input and replay files.

## Scope

`aperture dev probe` runs on the developer's host with the stack stopped. One input, one brand, one prompt in `en-US`, one surface (OpenAI Responses with web search), one private local file on success. A replay reads that file. No sign-in or workspace is involved.

Example `one.json`:

```json
{
  "brand": { "name": "Shift Fox", "aliases": ["SFX", "Fox"], "domain": "shiftfox.example" },
  "prompt": { "text": "Which tools help teams plan shifts?", "locale": "en-US" }
}
```

Only the question and a fixed locale instruction go to the surface. Reject a question containing the brand name, an alias as a whole term or the domain before dispatch. The developer chooses a neutral question; this check cannot establish neutrality of meaning.

### Reading the evidence

- Require a completed response with one completed web search tool call, reported consulted URLs and a nonempty answer. An answer with no citation can still pass this check. A missing search, incomplete response or provider failure yields no measurement.
- Keep the provider request ID from `x-request-id` when safe, otherwise record `null`. This identifies the HTTP request separately from the response and search tool call.
- `mentioned` is true if the answer contains at least one mention. Match literal terms at word boundaries, ignoring ASCII case and taking the leftmost longest match once. Ignore citation spans and URLs. Keep the matched term, position and excerpt in the original text.
- `brand_domain_cited` is true if at least one `url_citation` has an HTTP(S) host equal to the brand domain or ending in a dot followed by it. A title, URL in prose, path or consulted URL alone cannot establish this. Keep other citations too.
- Replay computes both answers from the saved inputs and provider observations, using the recorded analysis version. It never trusts a saved verdict or requests another answer.

Property checks for delivery: **literal spans** (original offsets, non-overlap, duplicate aliases and punctuation), **host boundary** (case, subdomains, lookalikes and paths), **independent predicates** (changing only consulted URLs cannot turn a citation on), **stable replay** (changing only derived fields cannot change recomputed analysis). The [plan](plan.md) fixes the version 1 rules and CLI contract.

## Non-goals

No public API, sign-in shortcut, workspace data, shared storage, web app, worker, workflow, events or new running service. No comparisons, judge, aggregate score, schedule, second surface, automatic retry, real provider traffic in automation or claim about the final bill. No changes to other commands' behavior or the remaining ADR 0011 roadmap.

## Supersedes

None.

## Scenarios

All examples use synthetic data, an isolated home and a journaled WireMock on `127.0.0.1` with external traffic blocked. Each row starts fresh. “The authorized command” means `aperture dev probe --input @one.json --save first --fixture-port PORT --confirm gpt-5.4-mini --max-estimate-microusd 22000 --json` with the fake's port and `APERTURE_OPENAI_KEY` set to the public dummy value `aperture-fixture-only` unless stated otherwise. No example authorizes a live request.

The standard reply has the synthetic header `x-request-id: req_demo_006`. Its body has response ID `resp_1`, status `completed`, model `gpt-5.4-mini-2026-03-17`, usage 120 input and 12 output tokens, one completed `web_search_call` named `ws_1` with action `search` and consulted URLs `https://guide.example/a` and `https://shiftfox.example/b`. Its text is `Try sFx. [1]` with one `url_citation` titled `Guide` on `[1]` to `https://guide.example/a`. Offsets below start at zero and exclude the end.

```gherkin
@AC-1 @persona-developer
Scenario: Previewing a probe needs no credential
  Given one.json and no provider credential
  When the developer runs "aperture dev probe --input @one.json --save first --dry-run --json"
  Then the command exits 0 with one schema_version 1 preview on stdout and empty stderr
  And it shows one planned POST to "https://api.openai.com/v1/responses", the question, locale instruction and model "gpt-5.4-mini"
  And it shows a limit of one web search tool call and says the number of underlying searches can vary
  And it shows 1000 output tokens, 30 seconds, zero retries and an estimate of 22000 micro-USD marked as an estimate only
  And it shows the planned file "first.json" and both required spending flags
  And the journal has zero requests, the network guard recorded no external attempt and no evidence file was created
```

```gherkin
@AC-2 @persona-developer
Scenario Outline: A refusal happens before spending
  Given the standard reply and a working journal reset after a control request
  When the developer runs the authorized command with <change>
  Then stderr contains one version 1 error "<code>" with exit_code <exit> and retryable false
  And the command exits <exit> with empty stdout and no credential in either stream
  And the journal has zero requests and no evidence file was created

  Examples:
    | change                                    | code                    | exit |
    | the estimate limit reduced to 21999       | ESTIMATE_EXCEEDED       | 3    |
    | the confirmation omitted                  | CONFIRMATION_REQUIRED   | 2    |
    | the estimate limit omitted                | ESTIMATE_LIMIT_REQUIRED | 2    |
    | the question changed to "Why choose SFX?" | PROMPT_NAMES_BRAND      | 2    |
    | no credential                             | CREDENTIAL_REQUIRED     | 4    |
    | a different synthetic credential          | FIXTURE_KEY_REQUIRED    | 2    |
```

```gherkin
@AC-3 @persona-developer
Scenario: One authorized probe preserves what the surface reported
  Given the standard reply and the synthetic credential supplied only by file
  When the developer runs the authorized command
  Then the command exits 0 with one schema_version 1 result on stdout and empty stderr
  And the journal shows exactly one POST to "/v1/responses" with the synthetic bearer and the exact neutral request in the plan
  And the result identifies a simulated search-grounded API response and file "first.json"
  And that owner-only file contains the input, requested model "gpt-5.4-mini", returned model "gpt-5.4-mini-2026-03-17", UTC time and usage 120 in, 12 out
  And the file's observation and stdout both show provider_request_id "req_demo_006"
  And it records completed search "ws_1", both consulted URLs and only the Guide citation at [9,12)
  And the result and file agree on analysis version 1, mentioned true, brand_domain_cited false and one alias "SFX" at [4,7) with excerpt "Try sFx. [1]"
  And neither stream nor the file contains the credential or authorization header
```

```gherkin
@AC-4 @persona-developer
Scenario Outline: A mention and a citation can occur separately, together or neither
  Given the standard reply with text "<text>" and a citation on "[1]" to <url> unless the row says none
  When the developer runs the authorized command
  Then the command exits 0 and stdout reports mentioned <mentioned> and brand_domain_cited <cited>
  And the result has <mentions> mentions and <citations> citations
  And the journal shows exactly one request

  Examples:
    | text                             | url                                    | mentioned | cited | mentions | citations |
    | Try Shift Fox. [1]               | https://guide.example/shiftfox.example | true      | false | 1        | 1         |
    | Try it. [1]                      | https://Help.ShiftFox.example/x        | false     | true  | 0        | 1         |
    | Try SFX. [1]                     | https://shiftfox.example/x             | true      | true  | 1        | 1         |
    | Foxes use SFX2. [1]              | https://notshiftfox.example/x          | false     | false | 0        | 1         |
    | See https://shiftfox.example/Fox | none                                   | false     | false | 0        | 0         |
    | Try it. [1]                      | https://shiftfox.example.evil.test/x   | false     | false | 0        | 1         |
```

```gherkin
@AC-5 @persona-developer
Scenario Outline: An unusable response cannot become a negative measurement
  Given WireMock will return <reply>
  When the developer runs the authorized command
  Then stderr contains one version 1 error "<code>" with exit_code 5 and retryable false
  And the error says may_have_taken_effect true
  And the command exits 5 with empty stdout and no evidence file
  And the journal shows exactly one POST and neither stream contains the credential or raw error body

  Examples:
    | reply                                                      | code              |
    | the standard reply without a web search                    | GROUNDING_MISSING |
    | the standard reply with an empty list of sources           | GROUNDING_MISSING |
    | the standard reply with response status incomplete         | RESPONSE_INVALID  |
    | the standard reply with the credential appended to text    | RESPONSE_INVALID  |
    | HTTP 503 with the synthetic credential in the message      | PROVIDER_FAILED   |
```

```gherkin
@AC-6 @persona-developer
Scenario: Replay recomputes the original analysis without spending
  Given a synthetic first.json for the standard reply with the stored analysis replaced by two false flags and empty lists
  And no credential and a working journal reset after a control request
  When the developer runs "aperture dev probe --replay first --json"
  Then the command exits 0 with a version 1 replay on stdout and empty stderr
  And the result retains provider_request_id "req_demo_006", original time, simulated origin, returned model and usage
  And analysis version 1 reports mentioned true, brand_domain_cited false, "SFX" at [4,7) and only the Guide citation at [9,12)
  And the journal has zero requests, the network guard recorded no external attempt and the file is byte-identical to its input
```

```gherkin
@AC-7 @persona-developer
Scenario Outline: Replay refuses evidence it cannot interpret
  Given a synthetic first.json for the standard reply with <change>
  And a working journal reset after a control request
  When the developer runs "aperture dev probe --replay first --json"
  Then stderr contains one version 1 error "<code>" with exit_code 3 and retryable false
  And the command exits 3 with empty stdout and the journal has zero requests
  And the evidence file is byte-identical to its input

  Examples:
    | change                            | code                 |
    | schema_version 2                  | EVIDENCE_UNSUPPORTED |
    | analysis_version 2                | EVIDENCE_UNSUPPORTED |
    | the citation ending at offset 999 | EVIDENCE_INVALID     |
```

## Open questions

None about observable behavior. The plan lists feasibility checks and the sequencing decision required before delivery.
