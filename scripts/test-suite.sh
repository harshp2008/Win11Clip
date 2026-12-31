#!/usr/bin/env bash
# The whole test suite, one step at a time, with each step's result on disk the moment it is
# known, and resumable: a stopped run (usage limit, crash, reboot) started again with --resume
# skips the steps it finished and, inside a step, the cases or scenarios it finished.
#
#   scripts/test-suite.sh [--results DIR] [--resume] [--lab PATH] [--binary PATH] [STEP ...]
#
# --results DIR  where results go (default docs/experiments/results/<today>-suite):
#                results.jsonl (one line per finished step), summary.md (rewritten after each
#                step), logs/<step>.log, and the per-case files of the GUI and live steps
# --resume       keep DIR's results and skip what is done
# --lab PATH     a clipsync checkout with the incoming feed (clipsync-lab PR #15): adds the
#                steps against real clipsync daemons (live-real, live-big)
# --binary PATH  the build to test (default src-tauri/target/release/win11clip-bin)
# STEP ...       only these steps (names below)
#
# Watch it:  watch -n5 cat DIR/summary.md
#
# Steps: lint unit cargo, the GUI scenarios with clipsync absent, stopped (socket file left),
# stopped-clean (no socket, command installed), linked and unlinked (gui-absent ... gui-unlinked), the live checks without clipsync
# (live-optional-linked, live-optional-unlinked), the incoming tiles in both themes
# (live-tiles-dark, live-tiles-light) and, with --lab, live-real and live-big. Heavy steps run
# one after another, never side by side.
set -uo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
results="$repo/docs/experiments/results/$(date +%F)-suite"
resume=0
lab=""
binary="$repo/src-tauri/target/release/win11clip-bin"
only=()
while [ $# -gt 0 ]; do
  case "$1" in
    --results) results="$2"; shift 2 ;;
    --resume) resume=1; shift ;;
    --lab) lab="$(realpath "$2")"; shift 2 ;;
    --binary) binary="$(realpath "$2")"; shift 2 ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) only+=("$1"); shift ;;
  esac
done
mkdir -p "$results/logs"
results="$(realpath "$results")"
jsonl="$results/results.jsonl"
[ "$resume" = 1 ] || : > "$jsonl"
export PATH="$HOME/.cargo/bin:$PATH"

steps=(lint unit cargo gui-absent gui-stopped gui-stopped-clean gui-linked gui-unlinked
       live-optional-linked live-optional-unlinked live-tiles-dark live-tiles-light)
[ -n "$lab" ] && steps+=(live-real live-big)
[ ${#only[@]} -gt 0 ] && steps=("${only[@]}")

done_already() { grep -q "\"step\": \"$1\"" "$jsonl" 2>/dev/null; }

summary() {
  python3 -I - "$jsonl" "$results/summary.md" "${steps[*]}" <<'EOF'
import json, sys, time
lines = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
steps = sys.argv[3].split()
done = {l["step"]: l for l in lines}
out = [f"# Test suite: {sum(l['ok'] for l in lines)}/{len(lines)} steps passed, "
       f"{len(steps) - len(done)} to go", "", f"Updated {time.strftime('%Y-%m-%d %H:%M:%S')}", "",
       "| Step | Result | Counts | Seconds |", "|---|---|---|---|"]
for s in steps:
    l = done.get(s)
    out.append(f"| {s} | {'PASS' if l and l['ok'] else 'FAIL' if l else '(to do)'} | "
               f"{l['counts'] if l else ''} | {l['seconds'] if l else ''} |")
open(sys.argv[2], "w").write("\n".join(out) + "\n")
EOF
}

# The counts a step's log ends with, e.g. "45/45 checks" or "212 passed, 0 failed".
counts() {
  python3 -I - "$1" "$2" <<'EOF'
import re, sys
step, text = sys.argv[1], open(sys.argv[2], errors="replace").read()
if step == "cargo":
    p = sum(map(int, re.findall(r"test result: \w+\. (\d+) passed", text)))
    f = sum(map(int, re.findall(r"(\d+) failed;", text)))
    i = sum(map(int, re.findall(r"(\d+) ignored;", text)))
    print(f"{p} passed, {f} failed, {i} ignored")
elif step == "unit":
    get = lambda k: (re.findall(rf"ℹ {k} (\d+)", text) or ["?"])[-1]
    print(f"{get('pass')} passed, {get('fail')} failed, {get('skipped')} skipped of {get('tests')}")
elif step == "lint":
    print("clean" if "error" not in text.lower() else "errors")
else:
    found = re.findall(r"(\d+/\d+ (?:checks|scenarios) passed(?: \(\d+/\d+ checks\))?)", text)
    every = re.findall(r"with the earlier runs: (\d+/\d+)", text)
    print((found[-1] if found else "no count") + (f"; with earlier runs {every[-1]}" if every else ""))
EOF
}

run_step() {
  local step="$1" log="$results/logs/$1.log" r=()
  [ "$resume" = 1 ] && r=(--resume)
  case "$step" in
    lint) (cd "$repo" && npm run lint) ;;
    unit) (cd "$repo" && npm run test:unit) ;;
    cargo) nice "$repo/scripts/cargo-test-sandboxed.sh" ;;
    gui-*) nice "$repo/scripts/gui-test/run.sh" --binary "$binary" --clipsync "${step#gui-}" \
             --results "$results" "${r[@]}" flows.py ;;
    live-optional-linked) W11C_SETTINGS='{"clipsync_linked": true}' W11C_RUN="$step" \
      "$repo/scripts/clipsync-live/run.sh" --binary "$binary" --optional "${r[@]}" ;;
    live-optional-unlinked) W11C_SETTINGS='{"clipsync_linked": false}' W11C_RUN="$step" \
      "$repo/scripts/clipsync-live/run.sh" --binary "$binary" --optional "${r[@]}" ;;
    live-tiles-*) W11C_THEME="${step#live-tiles-}" W11C_RUN="$step" \
      "$repo/scripts/clipsync-live/run.sh" --binary "$binary" --tiles "${r[@]}" ;;
    live-real) W11C_RUN="$step" "$repo/scripts/clipsync-live/run.sh" --binary "$binary" --lab "$lab" ;;
    live-big) W11C_RUN="$step" "$repo/scripts/clipsync-live/run.sh" --binary "$binary" --lab "$lab" --slow ;;
    *) echo "unknown step $step" >&2; return 2 ;;
  esac > "$log" 2>&1
  local code=$?
  # The live steps' per-check files (written as they go) are kept with the suite's results.
  cp "$repo/scripts/clipsync-live/out/$step-results.jsonl" "$repo/scripts/clipsync-live/out/$step-summary.md" \
    "$results/" 2>/dev/null
  return $code
}

echo "results: $jsonl  (watch -n5 cat $results/summary.md)"
summary
for step in "${steps[@]}"; do
  if [ "$resume" = 1 ] && done_already "$step"; then
    echo "skip $step (done)"; continue
  fi
  echo "run  $step ..."
  start=$(date +%s)
  run_step "$step"; code=$?
  c="$(counts "$step" "$results/logs/$step.log")"
  python3 -I -c 'import json,sys; print(json.dumps({"step": sys.argv[1], "ok": sys.argv[2] == "0", "exit": int(sys.argv[2]), "counts": sys.argv[3], "seconds": int(sys.argv[4]), "at": sys.argv[5]}))' \
    "$step" "$code" "$c" "$(( $(date +%s) - start ))" "$(date +%H:%M:%S)" >> "$jsonl"
  summary
  echo "     $step: exit $code, $c"
done
cat "$results/summary.md"
! grep -q '"ok": false' "$jsonl"
