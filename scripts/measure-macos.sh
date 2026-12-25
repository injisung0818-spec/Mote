#!/bin/bash
# 표준 출력은 프레임 통계, 표준 오류는 시각·프로세스 CPU·RSS·시스템 GPU 표본이다.
set -eu
MOTE_BENCH=1 target/release/mote-client &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
while kill -0 "$pid" 2>/dev/null; do
    sample=$(ps -p "$pid" -o %cpu=,rss=) || break
    gpu=$(ioreg -r -d 1 -w 0 -c AGXAccelerator | grep -oE '"Device Utilization %"=[0-9]+' | head -1 | cut -d= -f2)
    echo "$(date +%s) $sample ${gpu:-NA}" >&2
    sleep 1
done
trap - EXIT
wait "$pid"
