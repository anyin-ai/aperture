# 013. Approved only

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
Scenario: Greeting prints hello
  Given a checkout
  When the developer runs "aperture dev greet"
  Then the output says "hello"
```

```gherkin
@AC-2 @persona-developer
Scenario: Greeting a name prints the name
  Given a checkout
  When the developer runs "aperture dev greet Ada"
  Then the output says "hello Ada"
```

## Open questions

None.
