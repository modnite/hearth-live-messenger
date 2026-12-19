export PATH="${PATH//\"/}:/c/Users/c/AppData/Local/agy/bin"; O=C:/hc/oc-go; export XDG_DATA_HOME=$O/data XDG_CONFIG_HOME=$O/config XDG_STATE_HOME=$O/state XDG_CACHE_HOME=$O/cache OPENCODE_DISABLE_AUTOUPDATE=1
cd /c/hc/secpar; cli=C:/Users/c/.claude/skills/design-hillclimb/scripts/council.mjs; c=.hillclimb/council4; NODE=node
complete(){ grep -q '"complete": true' "$c/round-$1/$2/summary.json" 2>/dev/null; }
missing(){ node -e 'const s=JSON.parse(require("fs").readFileSync(process.argv[1]));process.stdout.write(Object.keys(s.noVerdict).join(","))' "$c/round-$1/$2/summary.json"; }
pass(){ m=$1; r=$2; shift 2; date -u; $NODE "$cli" $m "$c" $r "$@" --judges gpt,deepseek; complete $r $m && return; who=$(missing $r $m); [ "$who" ] || { echo "INCOMPLETE $r $m"; exit 2; }; echo "--- retry $r $m: $who"; cp -r $c/round-$r/$m/results C:/hc/failed4-$r-$m; node "$cli" $m "$c" $r "$@" --judges $who; complete $r $m || { echo "INCOMPLETE after retry: $r $m"; exit 2; }; }
pass score 4 C:/hc/ev/r4
pass compare 4 C:/hc/ev/b4 C:/hc/ev/r4
echo "=== diff"; node "$cli" diff "$c" 0 4 --noise 1; echo "diff exit $?"
export FLIP_FROM=$c/round-4/compare/mapping.json FLIP_JUDGES=gpt,deepseek; NODE="node --import file:///C:/hc/flip.mjs"
pass compare 4s C:/hc/ev/b4 C:/hc/ev/r4
echo "4:"; tr -d '\n ' < $c/round-4/compare/mapping.json; echo; echo "4s:"; tr -d '\n ' < $c/round-4s/compare/mapping.json; echo; date -u
timeout 20 opencode service stop </dev/null 2>&1 | tail -1