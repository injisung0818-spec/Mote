#!/bin/bash
# 경로, 프레임률, 측정 초, 렌더러를 명시한다. 사용자 파일명은 기록하지 않는다.
set -eu
export MOTE_H264=${1:?} MOTE_FPS=${2:?} MOTE_SECONDS=${3:?} MOTE_RENDERER=${4:?}
target/release/mote-client &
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
