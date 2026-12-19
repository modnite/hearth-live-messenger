# Design Hill Climb, as Secpar runs it

`design-hillclimb` is a Claude Code **skill** by amElnagdy (MIT, https://github.com/amElnagdy/design-hillclimb). Claude changes the UI; independent AI models score screenshots of it. A change stays only if the judges prefer it blind and no score falls beyond the noise.

Secpar ran it on 18–19 December 2026 over its whole UI. The result was merged as Secpar PR 111 and shipped in 4.2.16.

| Folder | Contents |
| --- | --- |
| `skill/` | The installed skill: `SKILL.md`, brief templates, references, `council.mjs`. Its self-test cases (`evals/`) are left out |
| `secpar/` | Secpar's final briefs, council record, evidence manifest, judge config, exact round 4 command and order-swap helper |

## What it needs

| Need | On nigg10 |
| --- | --- |
| The skill | `C:\Users\c\.claude\skills\design-hillclimb` |
| Judge relays | `delegate-setup`, `codex-delegate`, `agy-delegate`, `opencode-delegate` in the same folder (from amElnagdy/delegate-skills, MIT) |
| GPT judge | Codex CLI, signed in with che's ChatGPT account, `gpt-6.3-astra` |
| DeepSeek judge | opencode CLI on che's OpenCode Go plan, `opencode-go/deepseek-v4.1-flash` |
| Gemini judge | Antigravity CLI (`agy`), `gemini-4-hydrogen-xhigh`. Weekly quota used up until 25 December, 12:34 UTC |
| Scoring script | `scripts/council.mjs` (Node). No browser or emulator: it only reads image files |

**`C:\hc` is still needed.** It holds the DeepSeek sign-in (`C:\hc\oc-go`), the swap helper and Secpar's results. The Secpar thread suggested che delete it. If it goes, DeepSeek needs a new device sign-in approved by che.

On 19 December, with the setup below, `council.mjs judges` listed both `gpt` and `deepseek`. That confirms the configuration, not a fresh scoring run.

## How Secpar split the work

- **Cloud thread (coordinator):** wrote the briefs, changed the code, rendered the screenshots, pushed them to the working branch, and decided keep or revert.
- **Session on nigg10:** copied the evidence, ran the judges, pushed only the council results, and reported.

The screenshots had to come from the app itself, with sample data and no real accounts:

- **Android:** a Robolectric/Roborazzi test, `ScreensRenderTest`, drew every screen on the JVM without an emulator (`SECPAR_SCREENS=1`).
- **Desktop:** a review mode built into the app saved its own screenshots (`SECPAR_REVIEW_SCREENSHOT_TO`).

## Setup

- **Scope:** che said "use it for the entire UI".
- **Evidence:** the same 45 images every round, with a `manifest.json` giving each file's platform, state and window size. Desktop at 1280×720 and 640×400; Android phone, small phone, landscape and DeX.
- **Criteria:** hierarchy, fit, consistency, clarity, polish, plus overall. Whole numbers 0–10, and anything under 10 needs a finding.
- **Brief:** product, che's latest complaint, anchors for each score, and a **settled decisions** list the judges may not argue with.
- **Budget:** four rounds.
- **Judges:** two, read-only, never Claude. They see copies of the images only.

## The loop

1. **Baseline.** Score the same evidence twice (rounds `0` and `0b`). `noise` is the biggest movement of any score, with a minimum of 1.
2. **Change.** Fix what both judges flagged first, then the severe findings. One commit per fix, so each can be undone.
3. **Capture** the full set again into a new folder. Never reuse or edit an old one.
4. **Score** the new set.
5. **Compare** blind against the last kept set. Judges see folders A and B and are not told which is newer.
6. **Swap check.** Compare again with A and B reversed (`flip.mjs`, round `<n>s`). This is Secpar's addition; the skill does not have it.
7. **Diff** the scores against the last kept round.
8. **Keep or revert**, then report and go to the next round.

**Keep** needs both: a strict majority prefers the new version (with two judges, both), and no single score drops by more than the noise. If only part of a change is bad, revert that part and judge the rest once as `<n>r`.

**Stop** when every judge gives at least 9 overall with no high-severity findings, or when the budget is spent. **Pause** and ask che after two losing rounds in a row.

Any change to the judges, brief or criteria means a new council folder and a new double baseline. Secpar went through four (`council` to `council4`) for this reason.

## Commands

Run in Git Bash on nigg10, from a clone on **C:** (git refuses folders on D:).

```sh
export PATH="${PATH//\"/}:/c/Users/c/AppData/Local/agy/bin"
O=C:/hc/oc-go
export XDG_DATA_HOME=$O/data XDG_CONFIG_HOME=$O/config XDG_STATE_HOME=$O/state XDG_CACHE_HOME=$O/cache OPENCODE_DISABLE_AUTOUPDATE=1
cli=C:/Users/c/.claude/skills/design-hillclimb/scripts/council.mjs
c=.hillclimb/council          # holds brief.md and compare-brief.md
ev=C:/hc/hearth-ev            # evidence copies, outside the council folder

node "$cli" judges
node "$cli" score   "$c" 0  $ev/r0 --judges gpt,deepseek --criteria hierarchy,fit,consistency,clarity,polish
node "$cli" score   "$c" 0b $ev/r0 --judges gpt,deepseek
node "$cli" noise   "$c" 0 0b
node "$cli" score   "$c" 1  $ev/r1 --judges gpt,deepseek
node "$cli" compare "$c" 1  $ev/r0 $ev/r1 --judges gpt,deepseek
node "$cli" diff    "$c" 0 1 --noise 1

# same comparison, order reversed
FLIP_FROM=$c/round-1/compare/mapping.json FLIP_JUDGES=gpt,deepseek \
  node --import file:///C:/hc/flip.mjs "$cli" compare "$c" 1s $ev/r0 $ev/r1 --judges gpt,deepseek
```

- The PATH line works around a stray quote in the system PATH that hides Codex.
- `XDG_CONFIG_HOME` also selects the judge config. Without it the judges are `gpt` and `gemini`, not `gpt` and `deepseek`.
- If one judge fails, rerun the same command once with only that judge. `secpar/round-4-command.sh` does this automatically.
- Replace every `<placeholder>` in the briefs, or the script refuses to run.
- Allow 15–25 minutes a round, and 35–60 with a new baseline.

## Where results go

Each round writes `.hillclimb/<council>/round-<n>/<score|compare>/`: `summary.json`, `verdicts/<judge>.json`, and raw replies in `results/`.

Secpar committed the summaries, verdicts, inputs, mappings and `final.txt` to the working branch. It left out `result.json`, logs and `work/`, which hold conversation IDs and scratch copies. All of `.hillclimb` was removed before the merge.

## What happened

| Round | Change | Judges' view | Outcome |
| --- | --- | --- | --- |
| Baseline | None | GPT 7, Gemini 5 (first brief had three wrong settled decisions, so it was redone) | – |
| 1 | Sign-in, friend requests, stats panel, transfer count, sign-out row, host settings | GPT and DeepSeek both preferred new, overall scores flat (Gemini hit its quota, so DeepSeek replaced it with a new baseline) | Kept |
| 2 | "This PC" wording, Files list ends on a whole row, small-phone sizes | GPT 7→8, DeepSeek 6→7, both preferred new | Kept |
| 3 | Settings width, squared chips, pill alignment | DeepSeek changed its mind when the order was swapped | Not kept whole |
| 3r | Round 3 without the width changes | All four blind picks for new, but DeepSeek's scores fell | Reverted by the rule, then kept by che |
| 4 | Taller preview in the small Computers window | All four blind picks for new, DeepSeek hierarchy 9→7 | Failed the rule, kept by che |

che chose to keep rounds 3r and 4 ("Keep both, then finish"); that card treated DeepSeek's noise as 2.

## What to carry over

- **Get the settled decisions right first.** A wrong list cost Secpar a full baseline.
- **Don't trust a single comparison.** DeepSeek's picks on small changes can flip with the order, and its scores drift by about 2 points on near-identical images.
- **Don't move things.** che's concern was "hoping none of these redesigns run counter to where I want things located". Check each round for moved controls.
- **Show before and after one screen at a time,** labelled and zoomed. che could not see the changes in combined, shrunken pictures.
- **Use realistic states.** A mislabelled "empty" screenshot stayed in every Secpar round.
- **Use sample data only.** Screenshots go to OpenAI and to OpenCode's DeepSeek provider.

## Applying it to Hearth

For Hearth the approved v2 boards in `../mockups` are the spec, so they belong in the settled decisions, along with che's rules in `../mockups/DECISIONS.md` (no descriptive text, nothing undismissable). Secpar's `brief.md` is a working example, but its settled decisions are about Secpar and must be replaced.

No standing Secpar rule about the climb was found in the Secpar notes, memory or `AGENTS.md`; the process above comes from the skill and from how the session ran.
