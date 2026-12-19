# <Screen>: which version is better?

You are one judge on a design council. This directory holds two captures of the same screen of <product>, in folders `A` and `B`. One is newer than the other; you are not told which. Other judges answer independently and you will never see their answers.

This is a review, not an implementation task. Do not create, edit, or delete any file. Read files only.

## Product

<The same product paragraph as the scoring brief.>

## Evidence

Each folder has the same layout: `manifest.json` describes every image. Open the matching images side by side.

## What to decide

For each criterion say which capture is better, `A`, `B`, or `same`: <the same criteria as the scoring brief, each with its one-line meaning>. Then say which is better **overall** for the person using this screen. Answer `same` when you cannot name a concrete difference that matters to them.

Name every **regression**: something that works in one capture and is broken or worse in the other. Give the file and where in it.

## Settled decisions

<The same list as the scoring brief.> A difference that only follows one of these is not a reason to prefer either capture.

## Output

End your reply with exactly one fenced `json` block and nothing after it:

```json
{
  "better": { "<criterion-key>": "A | B | same", "<criterion-key>": "A | B | same", "overall": "A | B | same" },
  "why": "one or two sentences on the overall choice",
  "regressions": [
    { "worse_in": "A | B", "evidence": "file path(s) and where", "what": "what is worse" }
  ]
}
```
