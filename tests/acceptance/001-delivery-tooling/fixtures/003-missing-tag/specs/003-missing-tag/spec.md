# 003. Missing tag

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
@persona-developer
Scenario: Greeting without a tag
  Given a checkout
  When the developer runs "aperture dev greet"
  Then the output says "hello"
```

## Open questions

None.
