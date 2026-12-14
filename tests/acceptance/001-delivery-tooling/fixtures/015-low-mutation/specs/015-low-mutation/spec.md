# 015. Low mutation

## Outcome

A developer can greet the stack.

## Risk tier

Tier 2.

## Scope

- The greeting command.

## Non-goals

- Anything else.

## Supersedes

None.

## Scenarios

```gherkin
@AC-1 @persona-developer
Scenario: Greeting prints hello
  Given a checkout
  When the developer runs "aperture dev greet"
  Then the output says "hello"
```

## Open questions

None.
