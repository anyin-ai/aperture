# 004. Banned word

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
Scenario: Greeting a tenant
  Given a tenant "acme-marketing" that holds one brand
  When the developer runs "aperture dev greet"
  Then the output says "hello"
```

## Open questions

None.
