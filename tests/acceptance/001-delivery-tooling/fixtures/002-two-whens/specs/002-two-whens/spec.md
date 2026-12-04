# 002. Two whens

## Outcome

A developer can greet the stack.

## Risk tier

Tier 1.

## Scope

- The greeting command.

## Non-goals

- Anything else.

## Supersedes

None.

## Scenarios

```gherkin
@AC-1 @persona-developer
Scenario: Greeting twice prints hello twice
  Given a checkout
  When the developer runs "aperture dev greet"
  When the developer runs "aperture dev greet" again
  Then the output says "hello" twice
```

## Open questions

None.
