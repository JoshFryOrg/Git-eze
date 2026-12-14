# Decisions

The maintainer's answers worth keeping, one file per feature (`<feature>.md`, from `TEMPLATE.md`), each question a
`### D<n>` entry. A question about work in flight lives in its plan's `## Maintainer decisions` instead, and moves
here only if it is still open, or worth keeping, when the plan lands.

## The lifecycle

| `status` | Set by | Meaning |
| --- | --- | --- |
| `open` | the agent asking | Waiting. Work continues on whatever does not depend on it. |
| `answered` | the maintainer | Decided, not yet applied. A filled `**Answer:**` counts whatever the status says. |
| `applied` | the agent that carried it out | Landed. Cut the entry down to the question, the answer and where it landed. |

Applying an answer: make it in the code, record it where it binds (the rulebook sentence it corrects, dated), then set
`status: applied` with one line saying where it landed. When an answer CHANGES, edit the entry to the current answer
with a dated line saying what it replaced.

## What is worth recording

A choice between real alternatives whose reason is not obvious from the code, an approach tried and rejected (with
what was measured), or an open question. Not "how it is built": the code, the skill and the rulebook say that.
