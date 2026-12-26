#!/bin/sh
# Framework-owned wrapper: preserve the real system linker and record only
# timing/status of its output, not command-line arguments or environment.
set -u
out=unknown
next=0
for arg in "$@"; do
    if [ "$next" -eq 1 ]; then out=${arg##*/}; next=0; continue; fi
    if [ "$arg" = "-o" ]; then next=1; fi
done
begin=$(date +%s%N)
cc "$@"
status=$?
end=$(date +%s%N)
if [ -n "${WAWONA_LINUX_LINK_TRACE:-}" ]; then
    printf '%s\t%s\t%s\n' "$out" "$(( (end - begin) / 1000000 ))" "$status" >> "$WAWONA_LINUX_LINK_TRACE"
fi
exit "$status"
