"""측정 파일의 동일 구간에서 프레임 통계와 자원 표본을 집계한다."""
from pathlib import Path
from statistics import mean
import sys


def summary(path):
    lines = path.read_text().splitlines()
    start, = [line.split() for line in lines if line.startswith("START ")]
    end, = [line.split() for line in lines if line.startswith("END ")]
    gpu = next((line for line in lines if line.startswith("gpu=")), "")
    if not gpu and not path.stem.endswith("-gpui"):
        raise ValueError("GPU 완료 시간 누락")
    m = dict(item.split("=", 1) for item in end[2:] + gpu.split())
    seconds = float(m["seconds"])
    if (seconds < 30 or float(end[1]) - float(start[1]) < 30 or int(m["errors"])
            or m["failure"] != "None" or (gpu and m["next"] != m["submitted"])
            or not 0 < int(m["next"]) <= int(m["submitted"])
            or int(m["decoded"]) != int(m["submitted"]) + int(m["skips"])
            or m["requests"] != m["decoded"] or m["peak"] != "1"
            or not any("iosurface=1" in line and "hw=1" in line for line in lines)):
        raise ValueError(f"{path.stem} 측정 상태 확인 필요")
    rows = []
    for line in path.with_suffix(".samples").read_text().splitlines():
        fields = line.split()
        if len(fields) == 4 and fields[0].isdigit() and float(start[1]) < int(fields[0]) < float(end[1]):
            rows.append(fields)
    if not rows:
        raise ValueError("자원 표본이 없습니다")
    cpu = [float(row[1]) for row in rows]
    rss = [int(row[2])/1024 for row in rows]
    usage = [float(row[3]) for row in rows if row[3] != "NA"]
    fps = [f'{int(m[key])/seconds:.2f}' for key in ("decoded", "submitted")]
    metrics = [path.stem, f"{seconds:.3f}", m["requests"], m["decoded"], m["submitted"],
               m["next"] if gpu else "콜백 "+m["next"], *fps, m["skips"], f"{mean(cpu):.1f}", f"{mean(rss):.1f}/{max(rss):.1f}",
               f"{mean(usage):.2f}" if usage else "미측정", str(len(rows))]
    latencies = [path.stem] + [m.get(k,"미측정") for k in ("decode", "prep", "total", "gpu", "ready_to_finish")]
    return metrics, latencies


def table(keys, rows):
    print("| " + " | ".join(keys) + " |")
    print("| --- |" + " ---: |"*(len(keys)-1))
    for row in rows:
        print("| " + " | ".join(row) + " |")
    print()


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("사용법 — python3 scripts/summarize-video.py local/vt/*.log 중 측정 로그 지정")
    values, timings = zip(*(summary(Path(name)) for name in sys.argv[1:]))
    table(["조건", "초", "요청", "완료", "제출", "GPU 완료/후속", "디코딩 FPS", "제출 FPS", "폐기",
           "CPU %", "RSS 평균/최대 MiB", "시스템 GPU %", "표본"], values)
    table(["조건", "디코딩", "준비", "요청→제출", "GPU 실행", "출력→완료 확인"], timings)
