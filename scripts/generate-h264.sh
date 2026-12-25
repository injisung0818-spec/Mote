#!/bin/bash
# 로컬에서만 생성하는 BT.709 진단 영상. 상단은 기준색, 하단은 움직이는 시계열 패턴이다.
set -eu
mkdir -p local/vt
for w in 1920 2560; do
  h=$((w*9/16))
  for range in tv pc; do
    filters=""
    i=0
    for color in black white 0x808080 red lime blue yellow cyan; do
      filters+="drawbox=x=$((w*i/8)):y=0:w=$((w/8)):h=$((h/2)):color=$color:t=fill,"
      i=$((i+1))
    done
    ffmpeg -v error -nostdin -n -f lavfi -i "testsrc2=size=${w}x$h:rate=60" \
      -vf "${filters}scale=in_color_matrix=bt601:out_color_matrix=bt709:out_range=$range,format=yuv420p" \
      -frames:v 120 -c:v libx264 -threads 4 -preset veryfast -crf 16 -bf 0 -g 60 \
      -color_range "$range" -colorspace bt709 -color_primaries bt709 -color_trc bt709 \
      -x264-params "slices=4:aud=0:repeat-headers=1:force-cfr=1:colorprim=bt709:transfer=bt709:colormatrix=bt709" "local/vt/$w-$range.h264"
  done
done
