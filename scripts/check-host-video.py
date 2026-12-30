"""NVENC 원시 H.264 전체 디코딩과 macOS Metal 재생을 별도 검사한다."""
import argparse
import os
import re
import subprocess
from pathlib import Path


def run(command, **env):
    result = subprocess.run(command, stdout=subprocess.PIPE, text=True,
                            env={**base, **env})
    if result.returncode:
        print(result.stdout, end="")
        raise SystemExit(f"{command[0]} 종료 코드 {result.returncode}")
    return result.stdout


def require(pattern, output):
    match = re.search(pattern, output, re.MULTILINE)
    if not match:
        raise SystemExit(f"검증에 필요한 출력 누락: {pattern}")
    return match


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("video", type=Path)
parser.add_argument("fps", choices=["30", "60"])
parser.add_argument("--seconds", type=int, default=31, choices=range(1, 61), metavar="1~60")
parser.add_argument("--window", action="store_true", help="가시 창에서 MTKView 사용")
parser.add_argument("--frames", type=int, help="로그의 준비 출력과 완료 장수의 합")
args = parser.parse_args()
video = str(args.video.resolve(strict=True))
client = Path(__file__).resolve().parents[1] / "target/release/mote-client"
base = {key: value for key, value in os.environ.items() if not key.startswith("MOTE_")}
progress = run(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-progress", "pipe:1",
                "-f", "h264", "-i", video, "-fps_mode", "passthrough", "-f", "null", "-"])
require(r"^progress=end$", progress)
frames = [int(n) for n in re.findall(r"^frame=\s*(\d+)$", progress, re.MULTILINE)]
if not frames or not frames[-1]:
    raise SystemExit("FFmpeg 출력 프레임 없음")
print(f"FFmpeg 전체 {frames[-1]}장")
if args.frames is not None and frames[-1] != args.frames:
    raise SystemExit("호스트 로그 장수 불일치")
decoded = run([client], MOTE_DECODE=video, MOTE_VIDEO_RANGE="1")
print(decoded, end="")
if int(require(r"^AU=(\d+) ", decoded)[1]) != frames[-1]:
    raise SystemExit("VideoToolbox와 FFmpeg의 장수 불일치")
renderer = "mtk" if args.window else "mtk-metal"
print(f"렌더러 {renderer}")
playback = run([client], MOTE_H264=video, MOTE_VIDEO_RANGE="1", MOTE_RENDERER=renderer,
               MOTE_SECONDS=str(args.seconds), MOTE_FPS=args.fps)
print(playback, end="")
require(r"\bhw=1\b", playback)
end = require(r"^END .*$", playback)[0]
for field in ("decoded", "submitted"):
    require(rf"\b{field}=[1-9]\d*\b", end)
require(r"\berrors=0\b", end)
require(r"\bfailure=None\b", end)
