# 011. Superseder

## Outcome

A developer can greet the stack.

## Risk tier

Tier 1.

## Scope

- The greeting command.

## Non-goals

- Anything else.

## Supersedes

- `good @AC-1`. The greeting now carries the date. Replaced by `@AC-1`.

## Scenarios

```gherkin
@AC-1 @persona-developer
Scenario: Greeting prints hello and the date
  Given a checkout
  When the developer runs "aperture dev greet"
  Then the output says "hello" and the date
```

## Open questions

None.
