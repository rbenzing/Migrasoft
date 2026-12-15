# Proposals (RFC)

A proposal is a question that is not decided yet: what the problem is, what could be done, what each choice costs, and what is recommended. It exists so that the decision is made once, with the facts in front of whoever makes it.

| No. | Question | Status | For |
|---|---|---|---|
| [0001](0001-office-store-apps-and-pins.md) | Carry Microsoft Office options, Store applications, and Start and taskbar pins? | Open | The owner |
| [0002](0002-sign-the-installer.md) | Sign the installer? | Open | The owner |
| [0003](0003-desktop-picture-and-windows-spotlight.md) | What should happen to a carried desktop picture when the new PC shows Windows spotlight? | Open: needs a test on a real PC | Engineering, then the owner |

## When to write one

Write a proposal when a choice changes what the product carries, what it trusts or what it costs to run, and it is not obvious, or it is the owner's to make. A fault is not a proposal: fix it. A choice already made is a [decision record](../adr/README.md).

## Shape

```markdown
# RFC-NNNN: The question

| | |
|---|---|
| Status | Open, Accepted (see ADR-NNNN), or Declined |
| Opened | YYYY-MM-DD |
| Decision for | Who decides |

## The question

One paragraph. What a person using the product would notice.

## What is known

Facts, each with where it comes from. What is not known, said plainly.

## Options

Each with what it would take and what it would cost.

## Recommendation

One option, and the reason.
```

## When it is decided

- **Accepted:** write the [decision record](../adr/README.md), set the status here to "Accepted (see ADR-NNNN)", and build it.
- **Declined:** set the status to "Declined" and add one line saying why. Keep the file: the question will be asked again.
