#!/bin/sh
# Stands in for clipsync in tests. Run through a link in a test's own directory:
# records its arguments in "calls" there, then does what the files there ask for.
dir=$(dirname -- "$0")
echo "$*" >> "$dir/calls"
[ -f "$dir/hang" ] && exec sleep 5
[ -f "$dir/exit-code" ] && exit "$(cat "$dir/exit-code")"
exit 0
