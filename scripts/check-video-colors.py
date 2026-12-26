"""합성 기준색의 압축 전후와 Metal 출력 오차를 별도로 비교한다."""
import json
import os
import subprocess


def source(limited):
    colors = ["black", "white", "0x808080", "red", "lime", "blue", "yellow", "cyan"]
    boxes = [f"drawbox=x={240*i}:y=0:w=240:h=540:color={c}:t=fill" for i, c in enumerate(colors)]
    scale = f"scale=in_color_matrix=bt601:out_color_matrix=bt709:out_range={limited}"
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=60",
        "-vf", ",".join([*boxes, scale, "format=yuv420p"]), "-frames:v", "1",
        "-f", "rawvideo", "pipe:1"])
    size = 1920 * 1080
    return [[raw[1920*270+x], raw[size+960*135+x//2], raw[5*size//4+960*135+x//2]]
            for x in range(120, 1920, 240)]


def rgb(values, limited):
    def convert(y, cb, cr):
        y = (y - 16)*255/219 if limited else y
        cb, cr = [(x-128)*(255/224 if limited else 1) for x in (cb, cr)]
        channels = (y+1.5748*cr, y-0.187324*cb-0.468124*cr, y+1.8556*cb)
        return [max(0, min(255, round(v))) for v in channels]
    return [convert(*v) for v in values]


def error(ref, actual):
    if len(ref) != 8 or len(actual) != 8:
        raise ValueError("표본 수 불일치")
    delta = [abs(a-b) for p, q in zip(ref, actual) for a, b in zip(p, q)]
    return f"{sum(delta)/len(delta):.3f}/{max(delta)}"


def main():
    result = subprocess.check_output(["target/release/mote-client"],
                                     env=dict(os.environ, MOTE_BARS="1"), text=True)
    for line in result.splitlines():
        if line.startswith("bars "):
            _, kind, fmt, data = line.split(" ", 3)
            reference = rgb(source(kind), kind == "tv")
            decoded = rgb(json.loads(data), fmt == "v")
            print(kind, fmt, "입력→디코딩", error(reference, decoded))
        elif line.startswith(("gpui ", "mtk ")):
            name, data = line.split(" ", 1)
            actual = json.loads(data)
            print(name, "디코딩→출력", error(decoded, actual), "검정/흰색/회색/빨강", actual[:4])
            if name == "mtk" and any(abs(a-b) > 1 for p, q in zip(decoded, actual)
                                     for a, b in zip(p, q)):
                raise ValueError("BT.709 기준값과 1단계 초과 차이")


if __name__ == "__main__":
    main()
