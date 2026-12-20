# 012. Harness error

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
Scenario: Frobnicate prints frobnicated
  Given a checkout
  When the developer runs "aperture dev frobnicate"
  Then the output says "frobnicated"
```

## Open questions

None.
