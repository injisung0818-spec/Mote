"""두 자동 측정 로그와 프로세스 표본으로 Markdown 표의 데이터 행을 만듭니다."""

from pathlib import Path
from statistics import mean


def read_samples(path):
    for line in path.read_text().splitlines():
        parts = line.split()
        if len(parts) == 4 and parts[0].isdigit():
            stamp, cpu, rss, gpu = parts
            yield int(stamp), float(cpu), int(rss) / 1024, None if gpu == "NA" else float(gpu)


def summarize(name, image):
    path = Path("local") / ("image" if image else "video")
    samples = list(read_samples(path.with_suffix(".samples")))
    pending = ["1920/30", "1920/60", "2560/30", "2560/60"]
    start = None
    for line in path.with_suffix(".log").read_text().splitlines():
        fields = line.split()
        if not fields or fields[0] not in {"START", "END"}:
            continue
        if fields[0] == "START":
            if start is not None or fields[2] != pending[0]:
                raise ValueError(f"시작 순서 확인 필요 — {line}")
            start = float(fields[1])
            continue

        mode = fields[3]
        if start is None or mode != pending.pop(0) or fields[2] != f"image={str(image).lower()}":
            raise ValueError(f"측정 경로 또는 순서 확인 필요 — {line}")
        metrics = dict(field.split("=") for field in fields[4:])
        if float(metrics["seconds"]) < 30 or int(metrics["errors"]):
            raise ValueError(f"측정 시간 또는 프레임 준비 오류 확인 필요 — {line}")
        rows = [row for row in samples if start < row[0] < float(fields[1])]
        if not rows:
            raise ValueError(f"{mode} 자원 표본 없음")
        _, cpu, rss, gpu = zip(*rows)
        keys = ("seconds", "generated", "submitted", "next", "fps", "missed",
                "mean", "p50", "p95", "max")
        yield [f"{name} {mode}", *(metrics[k] for k in keys), f"{mean(cpu):.1f}",
               f"{mean(rss):.1f} / {max(rss):.1f}",
               "미측정" if None in gpu else f"{mean(gpu):.1f}", str(len(rows))]
        start = None
    if pending:
        raise ValueError(f"측정 미완료 — {pending}")


if __name__ == "__main__":
    for row in [*summarize("A", True), *summarize("B", False)]:
        print("| " + " | ".join(row) + " |")
