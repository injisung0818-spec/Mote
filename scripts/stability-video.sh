#!/bin/bash
# 저장소 루트에서 caffeinate -di bash scripts/stability-video.sh 원본 합성 새결과폴더
set -eu
umask 077
[[ -f "$1" && -f "$2" && "$3" == local/* ]] || exit 2
mkdir "$3"
seconds=${MOTE_DURATION:-1801}
run_case() {
    local tag="$3/$4-$2" pid next now start sample gpu locked
    echo "$4 시작 $(date)"
    MOTE_TRACE=1 MOTE_FPS="${fps:-60}" MOTE_SECONDS="$seconds" MOTE_RENDERER="$2" MOTE_H264="$1" \
        target/release/mote-client >"$tag.log" 2>"$tag.trace" &
    pid=$!
    trap 'kill "$pid" 2>/dev/null || true' EXIT
    start=$(date +%s)
    next=$((start+10))
    while kill -0 "$pid" 2>/dev/null; do
        now=$(date +%s)
        sample=$(ps -p "$pid" -o %cpu=,rss=) || break
        gpu=$(ioreg -r -d 1 -w 0 -c AGXAccelerator | grep -oE '"Device Utilization %"=[0-9]+' | head -1 | cut -d= -f2)
        locked=0
        if ioreg -n Root -d1 | grep -q '"CGSSessionScreenIsLocked"=Yes'; then locked=1; fi
        echo "$now $locked" >>"$tag.lock"
        echo "$now $sample ${gpu:-NA}" >>"$tag.samples"
        if ((now >= next)); then
            {
                echo "SNAP $now $((now-start))"
                pmset -g batt | head -1
                vmmap -forkCorpse -summary "$pid" | grep -E '^Physical footprint|^IOSurface |^IOAccelerator '
                heap --forkCorpse "$pid" | grep -E ' (IOSurface |CVPixelBufferBacking |VTDecompressionSession |CVMetalTextureCache |AGX.*Texture |MTKView )'
                echo "DONE $(date +%s)"
            } >>"$tag.vm" 2>>"$tag.errors"
            next=$((next+300))
            if ((next > start+seconds)); then next=$((start+seconds-5)); fi
            if ((now >= start+seconds-5)); then next=$((start+seconds+60)); fi
        fi
        sleep 1
    done
    trap - EXIT
    wait "$pid"
    grep '^END ' "$tag.log"
}
case "${MOTE_SUITE:-all}" in
    integrated)
        run_case "$1" integrated "$3" A
        ;;
    matrix)
        seconds=31
        for fps in 30 60; do
            run_case "$2" integrated "$3" "F$fps"
            run_case "$1" integrated "$3" "Q$fps"
        done
        ;;
    integrated-visibility)
        export MOTE_OCCLUSION_TEST=1
        seconds=150
        run_case "$2" integrated "$3" V
        ;;
    all|metal)
        run_case "$1" mtk "$3" A
        run_case "$2" mtk "$3" B
        if [[ "${MOTE_SUITE:-all}" == all ]]; then run_case "$2" gpui "$3" C; fi
        ;;
    visibility)
        export MOTE_OCCLUSION_TEST=1
        seconds=150
        run_case "$2" gpui "$3" V
        run_case "$2" mtk "$3" V
        ;;
    *) exit 2 ;;
esac
