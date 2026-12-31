---
name: evidence-loop
description: Enforces a deterministic evidence lifecycle for repeated experiments — raw artifact verified, result recorded, result reviewed, artifact committed to git, closure recorded, closure reviewed — before any hypothesis conclusion is allowed. Use when running an experiment loop where a hypothesis is being tested against evidence and premature or overreaching conclusions are a real risk.
---

# evidence-loop — Evidence Bookkeeping and Closure Enforcement

**Trigger:** Use this skill when you are running (or resuming) an experiment loop that produces raw
evidence, and a hypothesis conclusion should not get ahead of that evidence — e.g. "run the next
experiment", "record this result", "is H1 supported yet", or when a project has a `BOARD.md` created by
`evidence-loop init`.

**Do NOT activate for:** one-off analysis with no hypothesis to protect, or a project that isn't using
`evidence-loop` (no `BOARD.md` in the project root or an ancestor directory).

## The rule that governs everything below

The `evidence-loop` CLI (in `tools/evidence-loop/` of this repo, built as the `evidence-loop` binary) is
the only source of truth for what state an experiment is in and what you may do next. You do not infer
the workflow — you ask the tool.

**One invocation of this skill performs at most one state transition.** Run the one command `next`
tells you is legal, then stop and report what happened. Do not chain multiple `evidence-loop` commands
in a row to walk further down the lifecycle in a single turn, even if you believe every later
precondition already holds.

## Procedure

1. Run `evidence-loop next --json` (or `evidence-loop status --json` if you don't know the current
   experiment). This returns the current experiment, its state, and the one command that is legal next
   (`command_line` is that command with `<placeholders>` for what you must supply), along with
   `required_facts` (what you must establish before running it) and `forbidden` (what not to do while
   running it). If `rejected_because` is set, a reviewer turned down the last attempt at this step:
   answer that objection, and do not record the same thing again.
2. If `next_command` is `null`, check `state`. `HYPOTHESIS_GATE` means its evidence is fully closed out
   and reviewed; `ABANDONED` means it was set aside and concluded nothing. A new
   hypothesis is a new experiment (`evidence-loop new "<hypothesis>"`), not a transition of this one.
   Stop and report the gate's decision; do not silently start a new experiment unless asked to. `new` is
   refused while any experiment is still open.
3. Otherwise, perform exactly the action `next_command` names, satisfying every item in
   `required_facts`, and run the corresponding `evidence-loop` command yourself:

   | Command | What it does |
   |---|---|
   | `verify <id> <path>` | Mechanically checks a raw artifact (hash, structure, git baseline). `path` may be a single file or a directory of related files (an evidence bundle) — the whole set is hashed together. Never call this before the artifact actually exists. Empty evidence is refused. |
   | `result <id> --classification --mechanism --hypothesis-status --observation --interpretation` | Records a result from verified evidence. `classification` is `CONCLUSIVE`/`INCONCLUSIVE`/`DEGENERATE`; `mechanism` is `EXERCISED`/`UNEXERCISED`; `hypothesis-status` is `SUPPORTED`/`REFUTED`/`UNTESTED`, and only `UNTESTED` when the mechanism is `UNEXERCISED`. |
   | `review-result <id> --reviewer <name> --independent\|--self --approve\|--reject "<why>"` | Records the review and its verdict. One flag of each pair is required. `--reject` keeps the result on file as rejected and goes back to `result`. Get an independent review first — see "Independent review by subagent" below. Pass `--self` only when no subagent capability is available and you are reviewing your own recorded result. |
   | `commit-artifact <id> [--local]` | Commits the raw artifact (or bundle) to git, separately from interpretation. Fails if it changed since verification — that means it's new evidence, not this one. Pass `--local` to pin the artifact's hash for integrity without writing it into the subject repository's git history — use when the raw evidence itself (command output, environment detail, etc.) shouldn't become part of that repo's public/shared history. |
   | `close <id> --status --established --not-established --remaining-questions` | Records closure. `status` is `CONFIRMED`/`REFUTED`/`INCONCLUSIVE` and must follow the recorded result: `SUPPORTED` closes `CONFIRMED`, `REFUTED` closes `REFUTED`, and `UNTESTED` or `INCONCLUSIVE` results close `INCONCLUSIVE`. Closing `INCONCLUSIVE` is always allowed; any other mismatch is refused. |
   | `review-closure <id> --reviewer <name> --independent\|--self --approve\|--reject "<why>"` | Same for the closure, with the same independent-review procedure and flag rules. `--reject` goes back to `close`; it does not reopen the result. |
   | `gate <id>` | Rechecks everything recorded and opens the hypothesis gate. Only this command may conclude an experiment. |

   Outside that sequence, `abandon <id> --reason "<why>"` sets an unfinished experiment aside without a
   conclusion. It cannot be undone, so run it only when the user asks for it or agrees to it — never to
   get past a rejection or to clear the way for `new`.

4. If the CLI rejects the command (illegal transition, or a semantic validation error), that rejection is
   the correct behavior — do not retry with different flags to force it through, and do not hand-edit
   `BOARD.md` or the `.evidence-loop/experiments/<id>.yml` sidecar to route around it. Read the error,
   fix the actual problem (wrong state, missing artifact, an inconsistent classification), and re-run.
5. Report the transition and stop. On the next invocation, start again from step 1 — do not rely on
   memory of where the experiment was.

## Independent review by subagent

`review-result` and `review-closure` exist to catch conclusions that got ahead of the evidence. A
review by the same agent that recorded the result is the weakest form of that check — it re-reads its
own reasoning and tends to agree with it. When you have the ability to spawn a subagent, use one as the
independent reviewer instead of `--self`.

Procedure, when `next_command` is `review-result` or `review-closure`:

1. **Assemble a stripped record** — only what a reviewer can observe, with the persuasion removed:
   - the hypothesis text
   - the `verify` facts (baseline commit, artifact hash, component/row counts)
   - the raw artifact itself (file or bundle contents), or its path if large
   - the recorded fields under review: for `review-result`, `classification` / `mechanism` /
     `hypothesis-status` / `observation` / `interpretation`; for `review-closure`, `status` /
     `established` / `not-established` / `remaining-questions`
   - **Leave out**: any prior "Review notes", the soak's motivation, and any framing about why
     independent review matters or what you expect the reviewer to find.

2. **Spawn a fresh subagent** (`Explore` for a read-only check, `general-purpose` if it needs to run a
   command to reproduce something) with just that record and this task:
   - verify every quoted detail (verdicts, IDs, exit codes, counts) against the raw artifact
   - judge whether `classification` / `mechanism` / `hypothesis-status` (or the closure fields) are
     justified **by the artifact alone**, not by the observation prose
   - name any evidence or reasoning gap — specifically, any claim in the observation/interpretation
     that the artifact does not actually show (e.g. "mechanism EXERCISED" when nothing distinguishes a
     live call from a cached or mocked response of the same shape)
   - do not manufacture disagreement; confirm what is sound
   - end with a verdict: approve, or reject with the reason

3. **Record the verdict it gave, not the one you wanted.** If it found a substantive gap, that is
   `--reject "<its reason>"`. Do not approve with the objection tucked into `--notes`, and do not ask
   another reviewer in the hope of a different answer. A rejection is a normal transition: record it,
   report it and stop. The next invocation records a corrected `result` or `close`, which then gets a
   fresh review of its own. Minor caveats that do not change the verdict belong in `--notes`.

4. **Record it as a real review**: `review-result <id> --reviewer "independent-subagent" --independent`
   plus the verdict. The board shows independence as claimed, since the CLI cannot check it. Put the
   reviewer's other findings in `--notes`.

5. **Fall back to `--self`** only when no subagent capability is available in the current environment.
   Never label a `--self` review as independent.

This is the one part of the loop with direct evidence behind it: experiment E004 in the SKILLmama soak
showed a cold subagent review, given only the stripped record, caught two substantive gaps that the
original self-review missed while correctly confirming the parts that were sound.

## Rules you must never route around

- **Never treat an `UNEXERCISED` mechanism as a refutation.** Nor as support. With
  `--mechanism UNEXERCISED` the CLI accepts only `--hypothesis-status UNTESTED`, and no override changes
  that; the rejection is protecting a real invariant, not a bug to work around.
- **Never claim a `DEGENERATE` result supports or refutes the hypothesis** without an explicit,
  human-reviewable `--override-flag --override-reason`. If you don't have a genuine reason a degenerate
  run still bears on the hypothesis, the honest result is `--hypothesis-status UNTESTED`.
- **Never rewrite historical raw evidence.** If a committed artifact needs to change, that's a new
  experiment (`evidence-loop new`), not an edit to the old one.
- **Never skip states**, even when you're confident the intermediate step is a formality. `next --json`
  is the only thing that tells you what's legal.
- **Never claim an independent review you didn't get.** A subagent given the stripped record (see
  "Independent review by subagent") is a real independent review. Reviewing your own recorded result or
  closure yourself is not — pass `--self` on `review-result`/`review-closure` for that. Self-review does
  not block the transition, but it must stay visible as self-review on the board and in the sidecar
  (`review_kind: SELF`) rather than looking identical to a real independent check. Do not fabricate a
  second reviewer identity, and do not label a `--self` review as `independent-subagent`.

See `docs/evidence-loop/protocol.md`, `docs/evidence-loop/state-machine.md`, and
`docs/evidence-loop/board-format.md` in this repo for the full specification.
