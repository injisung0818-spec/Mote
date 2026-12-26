"""MOTE_TRACE 한 실행의 프레임 번호를 맞춰 지연 분포를 계산한다."""
import math
import sys
from collections import defaultdict
from pathlib import Path
from statistics import fmean


def rows(path, tags):
    with path.open() as stream:
        for line in stream:
            fields = line.split()
            if fields and fields[0] in tags:
                yield fields[0], fields[1:]


def analyze(path):
    metrics = defaultdict(list)
    frames, views, sessions, visible = {}, set(), set(), []
    start = end = None
    for tag, v in rows(path, {"FRAME", "VIEW", "SESSION", "VISIBLE", "START", "END", "PARSE"}):
        if tag == "START":
            start = float(v[0])
        elif tag == "END":
            end = dict(item.split("=", 1) for item in v[1:])
        elif tag == "PARSE":
            print(f"파싱 {int(v[0])/1e6:.3f} ms")
        elif tag == "SESSION":
            sessions.add(int(v[0]))
            print(f"세션 생성 #{v[0]} {int(v[1])/1e6:.3f} ms")
        elif tag == "VISIBLE":
            visible.append(int(v[1]))
        elif tag == "FRAME":
            i, offset, session, measured, occupied = map(int, v[:5])
            lag, decode, lock, deliver = (int(x)/1e6 for x in v[6:])
            if not measured:
                metrics["준비 구간 디코딩"].append(decode)
                continue
            if i in frames:
                raise ValueError("중복 번호")
            frames[i] = (decode, float(v[5]), offset, session, occupied)
            metrics["디코딩 전체"].append(decode)
            group = "재구성" if i in sessions else "반복 첫 장" if offset == 0 else "일반"
            metrics[group].append(decode)
            metrics["시작 지각"].append(lag)
            metrics["잠금 대기"].append(lock)
            metrics["슬롯 갱신"].append(deliver)
        elif tag == "VIEW":
            views.add(int(v[0]))
            for key, x in zip(("출력→소비", "준비", "출력→제출 반환"), v[1:], strict=True):
                metrics[key].append(int(x)/1e6)
    if not end or start is None or not frames or len(frames) != int(end["decoded"]) or len(views) != int(end["submitted"]):
        raise ValueError("완료 수 불일치 또는 조기 종료")
    peak = max(frames, key=frames.get)
    commands, finished, shown, vt = {}, {}, {}, set()
    calls = {}
    for tag, v in rows(path.with_suffix(".trace"), {"CALL"}):
        i = int(v[0])
        if i in frames:
            calls[i] = tuple(map(float, v[1:]))
    if calls and calls.keys() != frames.keys():
        raise ValueError("콜백 상세 기록 누락")
    for tag, v in rows(path.with_suffix(".trace"), {"VT", "GPU", "METAL", "DISPLAY"}):
        i = int(v[0])
        if i not in frames:
            continue
        values = list(map(float, v[1:]))
        if tag == "VT":
            vt.add(i)
            begin, request, returned, callback, waited, retain, done = values
            stages = {"샘플 생성": request-begin, "요청 API": returned-request,
                      "요청→콜백": callback-request, "대기 API": waited-returned,
                      "버퍼 retain": retain, "대기 후 검사": done-waited}
            if i in calls:
                exit_time, cpu_ns, same_thread, synchronous = calls[i]
                stages["콜백 내부"] = exit_time - callback
                stages["콜백 끝→작업자"] = waited - exit_time
                if synchronous:
                    del stages["대기 API"]
                else:
                    stages["대기 중 작업자 CPU"] = cpu_ns / 1e9
            for name, t in stages.items():
                metrics[name].append(t*1000)
            if i == peak or frames[i][0] >= 100:
                d, epoch, offset, session, occupied = frames[i]
                print(f"#{i} +{epoch-start:.4f}s AU={offset} 세션={session} 이전슬롯={occupied} "
                      f"디코딩={d:.4f} 요청={stages['요청 API']*1000:.4f} 대기={stages.get('대기 API', 0)*1000:.4f} ms")
        elif i in views:
            if tag == "METAL":
                begin, textured, commit, returned = values
                commands[i] = commit
                metrics["평면 준비"].append((textured-begin)*1000)
                metrics["commit 호출"].append((returned-commit)*1000)
            elif tag == "GPU":
                begin, done, observed = values
                finished[i] = done
                metrics["GPU 실행"].append((done-begin)*1000)
                metrics["완료→CPU 확인"].append((observed-done)*1000)
            elif tag == "DISPLAY":
                shown[i], = values
    if vt != frames.keys():
        raise ValueError("디코딩 상세 기록 누락")
    if not path.stem.endswith("-gpui"):
        if commands.keys() != views or finished.keys() != views:
            raise ValueError("GPU 명령 기록 불일치")
        for i in views:
            metrics["commit 시작→GPU 완료"].append((finished[i]-commands[i])*1000)
            if shown.get(i, 0) > 0:
                metrics["GPU 완료→표시"].append((shown[i]-finished[i])*1000)
        print(f"표시 시각 0 {list(shown.values()).count(0)}건, 콜백 미수신 {len(views-shown.keys())}건")
    print(f"창 가시 표본 {sum(visible)}/{len(visible)}, 오류 {end['errors']}, 교체 {end['skips']}\n")
    print("| 구간 | n | 평균 | p50 | p95 | p99 | p99.9 | 최대 | >16.67 | >33.33 | >100 | >500 |")
    print("| --- |" + " ---: |"*11)
    for key, a in metrics.items():
        a.sort()
        n = len(a)
        quantiles = [a[math.ceil(n*q/1000)-1] for q in (500, 950, 990, 999)]
        counts = [sum(x > t for x in a) for t in (16.67, 33.33, 100, 500)]
        print("|", key, "|", n, "|", *(f"{x:.5f} |" for x in (fmean(a), *quantiles, a[-1])),
              *(f"{x} |" for x in counts))


if __name__ == "__main__":
    analyze(Path(sys.argv[1]))
