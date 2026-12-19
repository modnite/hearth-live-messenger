---
name: design-hillclimb
description: Use for UI hillclimbs, independent design council reviews, or iterative improvements guided by other models scoring screenshots. For ordinary UI polish or a specific layout fix, use this only if the user requests a council or hillclimb.
---

# Design hillclimb

You build and verify. Independent image-capable models judge screenshots against a shared brief. Never score your own work, fill a missing seat yourself, or silently substitute a model. Keep judges blind to other votes, your reasoning and which capture is newer.

## Choose the mode from the request

- **Full climb** when asked to hillclimb or improve through repeated judging. Establish a baseline, try reversible changes and keep only improvements.
- **Council review** when asked for an independent assessment. Score the current screen once per judge and report findings. Skip cleanup, commits, comparisons and implementation. Use existing evidence where sufficient. Keep review artifacts separate from project files when the user wants a read-only review.
- **Resume** when asked about an existing climb. Read its notes, briefs, results, and last kept state first. Continue only from the next unfinished step the user authorized. For a decision or report alone, use saved evidence and stop. In that reporting case, label proposed actions as pending and do not call judges, edit files or revert anything.

If the request leaves implementation ambiguous, start with review. Respect narrower instructions throughout.

## Set up a new review or climb

Read any saved `.hillclimb/config.md` for council and coverage. Ask together for unresolved choices and wait for them before capturing, editing or dispatching.

- Confirm the screen, exclusions, complaint in the user's words, languages, themes, window sizes and relevant states. Only explicitly settled decisions are protected.
- Propose three to five screen-specific criteria, each with a one-line definition of success. Get agreement on them. Every judge also gives an overall score and a one-sentence verdict.
- Run `node "<skill-dir>/scripts/council.mjs" judges` from the target project. Offer eligible choices, preferably three from different makers, excluding your own model. Check image support and permission to share the evidence with the selected services. If there are no suitable lanes, offer manual judging. When the user declines automated judges, skip discovery and mention the manual route once. Without independent judges, stop the climb and offer unscored cleanup only if they wanted edits.
- For a climb, propose up to four rounds with reports between rounds. Explain the success and pause rules below. Estimate time from available evidence and disclose calls. Three judges cost six calls for the double baseline and six per round, plus retries or survivor checks. A single review costs three.

Follow [council operations](references/council-operations.md) for commands, storage, manual judging and recovery. When permitted, save the chosen council and coverage to `.hillclimb/config.md` for reuse. Keep evidence and council artifacts out of version control.

## Capture and score

Use the project's browser tooling or Playwright to capture the agreed states reproducibly. Inspect every screenshot. Include a neutral `manifest.json` identifying state, language, theme and viewport. Use matching paths across versions and exclude private data, version clues and unrelated files.

For a full climb only, fix obvious measurable defects within scope before scoring and recapture. Ask about unknown product facts. Record this cleanup separately so the user can distinguish the original screen from the scored baseline.

Fill [the scoring brief](assets/brief-template.md) and, for climbs, [the comparison brief](assets/compare-template.md). Keep product context, decisions and criterion meanings identical. Preserve the output schemas with the agreed keys.

For a review, score once, verify findings against the images and [report](references/reporting.md). Stop there.

For a climb, score identical evidence twice (0 and 0b). Use round 0 as the starting point. Noise is the largest absolute score movement, with a minimum of one. Report the baseline and key screenshots. Freeze criteria and scoring instructions. Changing the council or rubric requires a fresh double baseline on the last kept screen before comparing again.

## Run a climb

1. Verify findings against the screenshots. Prioritize issues shared by multiple judges, then severe defects. Consider removing unnecessary elements within scope.
2. Keep changes independently reversible, one commit per fix when authorized. Protect unrelated work. Ask before initializing Git. Capture and inspect all changed views and fix visible breakage before judging.
3. Score the candidate and blindly compare it to the last kept capture. Check every score against that same kept round. Incomplete evidence leaves the decision pending, with no loss charged.
4. **Keep** only if a strict majority of the full council picks the candidate and no score from any judge drops by more than the noise. A tie fails. A drop exactly equal to noise is allowed.
5. **Otherwise revert** the losing changes. If clearly separable fixes survive, recapture and judge the survivors once as `<n>r` against the same kept round. Keep them only if they pass both checks. If attribution is unclear or the retry loses, revert the whole round. Never patch a losing change forward.
6. Record the outcome and [report](references/reporting.md) with key before and after images. Count the survivor check as part of the original round.

## Stop, pause and finish

Check the last kept screen after baseline and each decided round. Stop when every judge scores it at least 9 overall with no high-severity findings. At budget exhaustion report what remains and ask whether to extend.

Pause after two consecutive rounds with nothing kept, even under instructions to continue automatically. Explain both losses, outstanding issues, remaining budget and a different next attempt. Wait for the user's decision before another round.

When the climb ends, [verify changed behavior](references/behavior-pass.md) and give the final report. Stay within the user's authorization for commits, external review, pushes, PRs and deployment.
