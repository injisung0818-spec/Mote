"""전환 자체까지 포함한 합계와 전환 후 안정 구간을 별도로 본다."""
from bisect import bisect_right
from collections import Counter, defaultdict
from pathlib import Path
from statistics import fmean
import sys


def analyze(path):
    steps, states, delivered, gpu, displayed = {}, [], {}, {}, {}
    draws, frames, samples = [], [], []
    for suffix in (".log", ".trace", ".samples"):
        with path.with_suffix(suffix).open() as lines:
            for line in lines:
                a = line.split()
                if not a:
                    continue
                if a[0] == "FRAME" and a[4] == "1":
                    frames.append((float(a[6]), int(a[1]), int(a[5])))
                elif a[0] == "DELIVER":
                    delivered[int(a[1])] = float(a[2])
                elif a[0] == "STATE":
                    states.append((float(a[3]), float(a[2]), tuple(map(int, a[4:]))))
                elif a[0] == "STEP":
                    steps[int(a[1])] = float(a[2])
                elif a[0] == "GPU":
                    gpu[int(a[1])] = float(a[3])
                elif a[0] == "DISPLAY" and float(a[2]) > 0:
                    displayed[int(a[1])] = float(a[2])
                elif a[0] == "DRAW":
                    draws.append(float(a[1]))
                elif suffix == ".samples" and len(a) == 4 and a[3] != "NA":
                    samples.append(tuple(map(float, a)))
    if set(steps) != set(range(25)) or not states:
        raise ValueError("전환 또는 창 상태 기록 누락")
    times = [t for t, _, _ in frames]
    offset = fmean(t-host for t, host, _ in states)
    names = ["활성", "포커스 상실", "일부 가림", "전체 가림", "가림 복원", "최소화",
             "최소화 복원", "다른 Space", "Space 복귀 중", "재활성", "전체 화면", "전체 화면 복귀"]
    print("전체 디코딩/제출/교체", len(frames), len(delivered), sum(x[2] for x in frames))
    print("상태 표본 최대 간격 ms", round(max(b[0]-a[0] for a,b in zip(states,states[1:]))*1000, 2))
    print("| 조건 | 가시/키/최소/Space/전체 | 디코딩 FPS | 제출 FPS | GPU 완료 FPS | 교체 | 그리기 간격 평균/최대 ms | CPU % | 시스템 GPU % |")
    print("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    restores = []
    for phase, name in enumerate(names):
        counts, cpu, usage, gaps = Counter(), [], [], []
        dec = sent = done = skipped = 0
        duration = 0
        for i in (phase, phase+12):
            action = steps[i]+offset
            start, end = action+1.5, steps[i+1]+offset
            if end <= start:
                raise ValueError("전환 후 표본 시간 부족")
            duration += end-start
            counts.update(flags for t, _, flags in states if start <= t < end)
            for t, _, skip in frames:
                if start <= t < end:
                    dec += 1
                    skipped += skip
            sent += sum(start <= t < end for t in delivered.values())
            done += sum(start <= t+offset < end for t in gpu.values())
            ticks = [t for t in draws if start <= t < end]
            gaps.extend((b-a)*1000 for a, b in zip(ticks, ticks[1:]))
            for t, c, _, g in samples:
                if start <= t < end:
                    cpu.append(c)
                    usage.append(g)
            if phase in (4, 6, 8, 9, 11):
                first = next(((n,t) for n,t in delivered.items() if action <= t < end), None)
                if first:
                    n,t = first
                    latest = bisect_right(times,t)-1
                    lag = frames[latest][1]-n if latest >= 0 else None
                    display = next((x for k,x in sorted(displayed.items()) if k>=n and steps[i]<=x<steps[i+1]), None)
                    restores.append((i,name,n,round((t-action)*1000,2),lag,
                                     round((display-steps[i])*1000,2) if display else "-"))
                else:
                    restores.append((i,name,"제출 없음"))
        flags = ", ".join("".join(map(str,key))+"×"+str(n) for key,n in counts.most_common())
        avg = lambda a: f"{fmean(a):.2f}" if a else "-"
        print("|", name, "|", flags, "|", f"{dec/duration:.2f}", "|", f"{sent/duration:.2f}",
              "|", f"{done/duration:.2f}" if gpu else "-", "|", skipped, "|",
              f"{avg(gaps)}/{max(gaps):.2f}" if gaps else "-", "|", avg(cpu), "|", avg(usage), "|")
    print("\n전환 번호, 조건, 첫 제출 번호, 제출까지 ms, 전달 시점 최신 번호 차이, 첫 유효 표시까지 ms")
    for row in sorted(restores):
        print(*row)


if __name__ == "__main__":
    analyze(Path(sys.argv[1]))
