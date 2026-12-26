# WGC 및 NVENC 성능 검증

[Issue #9](https://github.com/injisung0818-spec/Mote/issues/9)는 #7 성능 목표와 #12 Windows 회귀를 함께 추적합니다.
[이전 결과](README.md)를 보존합니다. 새 Windows 실측은 대기 중입니다.

## 지금 실행할 단기 진단

1. 최신 작업 브랜치의 Actions 성공 실행에서 mote-capture-windows-x64를 받아 개인용 로컬 폴더에 압축을 풉니다.
   실행 파일과 third-party, host-pattern.html, host-benchmark.ps1을 함께 둡니다. 민감한 창과 알림을 닫습니다.
2. Windows 설정 → 시스템 → 디스플레이 → 고급 디스플레이에서 주 모니터를 확인합니다.
   원래 조건인 2560×1440 SDR, 60 Hz 이상으로 설정하고 실제 값(예: 59.94 Hz), 배율, GPU와 드라이버를 기록합니다.
3. host-pattern.html을 로컬 브라우저로 열고 F11을 누릅니다. 움직이는 줄과 평균 FPS를 확인합니다.
   아래 명령을 압축 해제 폴더의 PowerShell에서 실행하고 준비 시간 안에 다시 브라우저로 돌아갑니다.
   측정 중 같은 창을 계속 보이게 하고 시계가 멈추거나 잠금·절전이 발생하면 다시 측정합니다.

```powershell
.\host-benchmark.ps1 -Suite Quick -Scene Pattern
```

네 조건을 각각 5초 준비하고 31초 측정합니다. 프로그램 시작 시간 외 약 144초입니다. 녹화 파일은 생성하지 않습니다.
WGC 단독 → QHD 기존 제한기 → QHD 새 제한기 → FHD 새 제한기 순입니다. 모두 같은 빌드이며 두 QHD 실행은 제한기만 다릅니다.
브라우저 숫자는 requestAnimationFrame 호출률입니다. 패널 표시율과 동일하다고 단정할 수 없습니다.
60 미만인 장면은 공급 제약 분석에는 쓰되 지속 60 FPS 성공 근거로 쓰지 않습니다.

results-Pattern-Quick-… 폴더에서 .log, .err, .exit.txt, .args.txt, .csv와 Windows 버전을 확인합니다.
개인 정보가 없는지 확인한 뒤 텍스트·CSV와 화면에 나온 평균 FPS 및 주사율을 전달합니다.
오류가 발생하면 해당 케이스에서 멈춥니다. 빈 .err는 정상일 수 있습니다. 원본 화면, 영상과 전체 시스템 정보는 공유하지 않습니다.

스크립트 실행이 제한된 경우 정책을 변경할 필요 없이 같은 폴더에서 다음 명령을 각각 실행합니다.
매번 종료 직후 `$LASTEXITCODE`를 확인합니다. 이 경로는 보조 카운터를 자동으로 수집하지 않습니다.

```powershell
.\mote-capture.exe --primary 31 --warmup 5 --profile *> wgc.log
.\mote-capture.exe --primary 31 --warmup 5 --profile --encode --size 2560x1440 --fps 60 --bitrate 12000 --legacy *> old.log
.\mote-capture.exe --primary 31 --warmup 5 --profile --encode --size 2560x1440 --fps 60 --bitrate 12000 *> qhd.log
.\mote-capture.exe --primary 31 --warmup 5 --profile --encode --size 1920x1080 --fps 60 --bitrate 8000 *> fhd.log
```

## 측정 해석

- 콜백 수, 실제 풀 획득 수, 이전 최대값보다 새로운 PTS 수, 유효한 텍스처 수, 제출·출력 잠금·소비 수를 경과 시간으로 나눕니다.
  새 시각은 픽셀 차이의 증거가 아닙니다. 동일 시각과 역행은 분리합니다. 정적 화면에서는 프레임 공급이 낮거나 없을 수 있습니다.
- WGC 시각 차이는 100 ns 단위입니다. 콜백 간격은 큐에 들어온 알림 기준입니다. 풀과 알림은 일대일 대응이 보장되지 않습니다.
  포화 1회는 거절된 알림 1건입니다. 종료 시 남은 알림, 빈 풀, 크기 제외와 구분합니다. 앱은 프레임을 별도 큐에서 교체하지 않습니다.
  WGC 내부 손실과 처리 지연에 의한 실제 손실은 알 수 없습니다. 목표 FPS와의 차이를 손실 수로 쓰지 않습니다.
- 도착과 고유 PTS부터 낮으면 화면 공급과 WGC부터 비교합니다. 단독은 빠른데 인코딩 중 알림 대기와 포화가 커지면
  동기 소비가 밀리는지 확인합니다. PTS 공급이 같은데 제한 제외가 많으면 두 QHD 로그를 비교합니다.
- 5 ms 목표는 입력 준비 직전부터 압축 데이터 콜백 진입까지입니다. CPU API와 GPU 구간의 중복 시간을 더하지 않습니다.
  평균과 최대, 16.67/33.33/100 ms 엄격 초과 건수는 실제 구간에서 구합니다. p50/p95/p99는 가까운 순위의 히스토그램 하한입니다.
  10 ms 미만은 1 μs, 100 ms 미만은 10 μs, 이후는 1 ms 단위이며 마지막 구간은 1초 이상입니다.
- CSV의 CPU는 한 코어 100% 기준입니다. 메모리는 프로세스 작업 집합과 private bytes, 핸들 수, 전용 GPU 메모리입니다.
  VideoEncode, Copy, 3D는 해당 PID의 엔진별 합계로 시스템 GPU 전체와 다릅니다. 다중 엔진 합계는 100%를 넘을 수 있습니다.
  초기화와 준비 시간도 포함하므로 추세와 안정 구간을 분리합니다. 빈 칸이나 지원되지 않는 카운터는 미측정입니다.
  별도 창에서 다음 명령으로 GPU 전체, 인코더, 사용 메모리의 장치 합계를 기록할 수 있습니다. 종료는 Ctrl+C입니다.

```powershell
nvidia-smi --query-gpu=timestamp,index,utilization.gpu,utilization.encoder,memory.used --format=csv -l 1 > gpu.csv
```

## 단기 로그 분석 후 진행할 검증

같은 장면에서 가능하면 세 차례 반복하고 각 결과와 최소·최대·평균을 남깁니다. Scene은 기록용 분류입니다.
Static은 정적인 바탕화면, Pattern은 합성, Development는 개발 중 스크롤, Motion은 지속적인 영상이나 게임을 직접 준비합니다.
설정이 바뀌지 않도록 주사율과 전원 상태를 유지합니다. 각 실행은 새 폴더에 기록됩니다.

```powershell
.\host-benchmark.ps1 -Suite Quick -Scene Static
.\host-benchmark.ps1 -Suite Quick -Scene Pattern -Repeat 3
.\host-benchmark.ps1 -Suite Quick -Scene Development
.\host-benchmark.ps1 -Suite Quick -Scene Motion
.\host-benchmark.ps1 -Suite Overhead -NoCounters -Repeat 3
.\host-benchmark.ps1 -Suite Matrix
```

Overhead는 기본 통계와 상세 GPU 계측을 비교합니다. 같은 명령에서 -NoCounters를 빼면 시스템 표본 수집 비용도 비교할 수 있습니다.
Matrix는 FHD/QHD × 30/60 × BGRA/NV12, 기존 FHD 제한기, FHD와 QHD NV12 직접 뷰를 실행합니다.
드라이버 미지원으로 중단되면 -PlanOnly로 나머지 명령을 확인합니다. 직접 뷰 건수가 0이면 복사 생략에 성공한 시험으로 분류하지 않습니다.
P1/P2/P3는 같은 장면과 비트레이트로 --preset p1 등을 지정하고 지원 확인을 통과한 경우에만 비교합니다.
평균·꼬리 지연, 처리량, 실제 kbps와 작은 글자·경계 화질을 함께 기록합니다. 기본 P3를 유지합니다.

### 파일과 회귀

File만 영상이 저장됩니다. 비공개 로컬 폴더에서 합성 장면으로 실행합니다.
파일은 준비 시간의 첫 IDR부터 포함하고 요약 통계와 실제 kbps는 준비 구간을 제외합니다.
VLC에서 Ctrl+O로 열고 처음과 끝을 확인합니다. 아래 FFmpeg 명령은 새 결과 폴더에서 실행합니다.

```powershell
.\host-benchmark.ps1 -Suite File
```

```powershell
ffmpeg -v error -xerror -f h264 -i capture-optimized-1.h264 -f null -
$LASTEXITCODE
```

FFmpeg가 없으면 미검증으로 둡니다. 전체 디코딩 성공은 정밀 화질 검사와 구분합니다. 동일한 기준 영상과 시간 정렬 없이 PSNR이나 SSIM을 추정하지 않습니다.
새 파일을 Mac의 local 폴더로 옮겨 [클라이언트](../../apps/macos/README.md)로 반복·종료와 색을 다시 확인합니다.

```sh
MOTE_H264=local/capture-optimized-1.h264 MOTE_FPS=60 MOTE_SECONDS=31 target/release/mote-client
MOTE_VIDEO_RANGE=1 MOTE_H264=local/capture-optimized-1.h264 MOTE_FPS=60 MOTE_SECONDS=31 target/release/mote-client
```

### 장시간과 오류 경로

단기 결과에서 병목을 판정하고 필요한 수정 이후 각각 따로 실행합니다.

```powershell
.\host-benchmark.ps1 -Suite LongFhd
.\host-benchmark.ps1 -Suite LongQhd
```

- 5분 간격으로 작업 집합·private bytes·핸들·전용 GPU 메모리·NVENC 사용률을 비교하고 프로세스 종료 후 장치 메모리가 회복되는지 확인합니다.
  순간 증가나 짧은 안정 구간만으로 누수 여부를 확정하지 않습니다.
- 기존 CLI `.\mote-capture.exe --primary 30`과 600초 반복도 확인합니다. 직접 실행해 프레임 수신 후 Ctrl+C로 종료하고 정리와 종료 코드 0을 확인합니다.
- 캡처 전용에서 해상도 변경 후 새 크기로 재개되는지 확인합니다. 인코딩 중에는 크기 변경으로 코드 3 종료 후 새 파일로 재시작합니다.
  대상 제거·주 모니터 변경 시 다른 화면이 저장되지 않는지 확인합니다. 미지원 GPU나 드라이버가 없는 환경에서는 오류 메시지와 종료 코드 3을 확인합니다.
- 드라이버 호출 중에는 종료가 지연될 수 있습니다. 강제 종료는 정상 종료 시험에 포함하지 않습니다.

## 비교 기준 및 현재 상태

| 조건 | 기존 입력 / 출력 FPS | 기존 평균 / p95 ms | 새 RTX 3050 결과 |
| --- | --- | --- | --- |
| WGC 단독 | 31.09 이후 46.96 / 해당 없음 | 해당 없음 | 미측정 |
| FHD 60 | 49.46 / 46.80 | 5.474 / 6.764 | 미측정 |
| QHD 60 | 52.07 / 48.50 | 8.210 / 9.265 | 미측정 |
| QHD 60 파일 | 53.13 / 50.53 | 7.866 / 9.107 | 미측정 |
| FHD·QHD 30 | 미측정 | 미측정 | 미측정 |

기존 시험은 모니터 주사율과 실제 화면 갱신률이 불명확했습니다. 새 빌드의 --legacy는 과거 제한기만 재현합니다.
정확한 이전 바이너리 비교가 필요하면 [PR #16 병합 기준](https://github.com/injisung0818-spec/Mote/commit/94e3d3c) 빌드를 별도 폴더에 두고
양쪽 모두 기존 CLI로 같은 장면에서 사전 실행 후 31초씩 측정합니다. 이전 빌드에는 세션 내 준비 구간 제외가 없습니다.

Mac의 합성 PTS 단위 검사에서는 30/60 FPS 각각 600개를 0.8 ms씩 번갈아 늦췄을 때 기존 300개, 새 방식 600개를 선택했습니다.
설계한 경계 조건에 대한 검사입니다. 기존 RTX 3050 파일은 Apple M5에서 420f와 420v 각각 5초 준비 후 6초씩
360장 디코딩·제출·GPU 완료, 오류와 교체 0건을 확인했습니다. 새 Windows 출력 회귀와 #14 장기 안정성은 별도입니다.
