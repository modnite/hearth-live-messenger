# Council operations

Run commands from the **target project** so delegate-skills can find trusted project lanes. Set `cli` to the absolute path of this skill's `scripts/council.mjs`. Use one fresh council directory (`c`) per review or climb, for example `.hillclimb/pricing/council`. For a review with no project writes use temporary storage. Use separate, immutable evidence folders outside the council directory for each capture.

For a climb, record the council path, budget, accepted round, commit IDs, evidence paths, noise, retries and consecutive losses in `.hillclimb/rounds.md`. On resume reconcile the log with the actual working tree. An unexecuted rollback is still pending. Avoid undoing unrelated changes.

## Commands

Use the agreed lane names (`judges`) and rubric keys (`keys`, omitting overall) as comma-separated lists. Copy the completed scoring template to `$c/brief.md` and the comparison template to `$c/compare-brief.md` for climbs. Run commands sequentially. The script runs the judges in parallel within each call.

For a one-time review of `shots` run only

```sh
node "$cli" score "$c" review "$shots" --judges "$judges" --criteria "$keys"
```

For a full climb, measure the baseline on the same evidence twice.

```sh
node "$cli" score "$c" 0 "$shots" --judges "$judges" --criteria "$keys"
node "$cli" score "$c" 0b "$shots" --judges "$judges"
node "$cli" noise "$c" 0 0b
```

For each candidate `n`, set `kept` to the last accepted round, `old` and `new` to their respective evidence folders, and `noise` to the measured value or 1 if zero.

```sh
node "$cli" score "$c" "$n" "$new" --judges "$judges"
node "$cli" compare "$c" "$n" "$old" "$new" --judges "$judges"
node "$cli" diff "$c" "$kept" "$n" --noise "$noise"
```

## Manual judging

Add `--manual` to each score and compare command when using manual judges. Give each judge only its printed work folder. Keep the mapping and other replies private. Save each full reply as the indicated `final.txt`. Run `node "$cli" collect "$c" "$n" score` or the same command ending in `compare` after replies arrive. Use the corresponding round label, including `review`, `0` or `0b`.

## Check results before proceeding

Read `round-<n>/<score-or-compare>/summary.json` and relevant `verdicts/` files. Successful execution can still report missing replies. Check all expected judges, criterion keys, overall scores, votes and severity labels. Confirm each manual judge's identity. For older saved runs also verify that the captures match, since they lack fingerprints.

- If any reply or required score is missing, leave the decision pending. A complete verdict can survive a relay disconnect. A proven judge edit disqualifies the reply.
- For a transient failure retry the same command once with only the failed names in `--judges`, the same round and unchanged evidence. A retry replaces those replies. For a late manual reply just save it and collect again. Check logs if a relay produced no reply. If unresolved, let the user choose whether to wait or change the council.
- For a changed rubric, brief or council, preserve the history and use a fresh directory. Rebaseline the last kept screen twice with the new agreement. Carry forward the remaining budget. Do the same before extending a legacy climb without a saved `council.json` roster.
- Use both the blind majority and the score diff for decisions. A preference alone cannot approve a candidate. If the CLI rejects mismatched captures, restore the matching evidence or rescore in a fresh round.
