# 테스트 결과와 검증 계획

macOS와 Windows CI에서 Markdown 경로, 텍스트 형식, Issue 양식, 설정, Rust 포맷, Clippy와 단위 테스트를 검사합니다.
Windows에서는 추가로 릴리스 실행 파일을 빌드합니다. CI에서는 화면을 캡처하지 않습니다.
워크플로 변경 시 로컬에서 `actionlint`도 실행합니다.

## Windows 캡처 실기 테스트

1. [빌드 또는 다운로드](../development/README.md)한 실행 파일이 있는 폴더에서 PowerShell을 엽니다.
   `winver`로 버전을 확인하고 주 모니터 해상도, 주사율, GPU 드라이버 버전과 HDR 여부를 기록합니다.
2. 개인정보가 없는 SDR 주 모니터에 로컬 테스트 애니메이션을 재생합니다. 아래 명령으로 60초간 측정합니다.
   CPU는 전체 논리 프로세서 기준 프로세스 평균이며 메모리는 약 0.5초마다 관측한 최대 작업 집합입니다. GPU 메모리는 포함하지 않습니다.

```powershell
$timer = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath .\mote-capture.exe -ArgumentList '--primary','60' -NoNewWindow -PassThru
$peak = 0
$cpu = 0
$sampleTime = 0
while (-not $p.WaitForExit(500)) {
    $p.Refresh()
    if ($p.HasExited) { break }
    $peak = [Math]::Max([long]$peak, $p.WorkingSet64)
    $cpu = $p.TotalProcessorTime.TotalSeconds
    $sampleTime = $timer.Elapsed.TotalSeconds
}
$p.WaitForExit()
if ($sampleTime -gt 0) {
    'CPU {0:N2}% | RAM {1:N1} MiB' -f (100 * $cpu / $sampleTime / [Environment]::ProcessorCount), ($peak / 1MB)
}
"ExitCode $($p.ExitCode)"
$p.Dispose()
```

3. 종료 코드 0, 예상 해상도, BGRA8_UNORM, 양수인 프레임 수와 FPS를 확인합니다. 동일 조건에서 세 번 반복하고 정지 화면과 비교합니다.
   평균 FPS는 유효 프레임 수를 세션 경과 시간으로 나눈 값입니다. 정지 화면에서는 프레임 공급 빈도가 다를 수 있습니다.
   수집 시간은 `TryGetNextFrame` 호출 직전부터 텍스처 정보 검증까지입니다. 대기, 소비자 실행, 인코딩과 전송 시간은 제외합니다.
4. `.\mote-capture.exe --primary 120` 실행 중 해상도를 바꿔 새 크기가 출력되는지 확인합니다. 원래 설정으로 복원합니다.
   여러 모니터가 있다면 주 모니터를 변경하거나 캡처 대상을 분리한 뒤 오류 종료와 자동 전환 방지를 확인합니다.
5. 유효 프레임을 받은 후 Ctrl+C로 중지하고 재실행합니다. 인자 없이 실행하면 코드 2로 종료되어야 합니다.
   캡처가 정책상 제한된 환경에서는 오류 메시지와 코드 1을 확인합니다. 보안 정책은 변경하지 않습니다.
6. `--primary 600`으로 장시간 실행해 작업 관리자에서 작업 집합, 핸들 수와 GPU 메모리의 지속 증가 여부를 확인합니다.
   종료 후 프로세스와 캡처 표시가 사라지는지, 재실행이 가능한지 확인합니다. 오류는 민감정보를 지우고 기록합니다.

### WGC 실기 기록

[Issue #5의 사용자 측정](https://github.com/injisung0818-spec/Mote/issues/5#issuecomment-8067124335)은
10세대 Core i5, NVIDIA GeForce RTX 3050, RAM 16GB에서 진행했습니다. GPU 모델은 이후 프로그램에서 인식한 이름으로 정정했습니다. Windows 버전, 주사율과 드라이버 버전은 기록되지 않았습니다.

| 항목 | 1차 | 2차 |
| --- | --- | --- |
| 해상도 | 2560×1440 | 2560×1440 |
| 포맷 | BGRA8_UNORM (DXGI 87) | BGRA8_UNORM (DXGI 87) |
| 경과 시간 | 30.010초 | 10.505초 |
| 프레임 수 | 933 | 203 |
| 평균 FPS | 31.09 | 19.32 |
| 평균 수집 시간 | 0.004 ms | 0.004 ms |
| 최대 수집 시간 | 0.013 ms | 0.013 ms |
| 종료 코드 | 미확인 | 사용자 Ctrl+C 종료, 0 |

두 차례의 짧은 실행에서 기본 캡처와 Rust 수신, QHD 크기와 포맷, FPS 측정 및 수동 종료를 확인했습니다.
FPS 차이의 원인은 확인하지 못했습니다. 수집 시간은 전체 화면 캡처 지연이나 인코딩 지연을 나타내지 않습니다.
지속 60 FPS, CPU·GPU 부하, RAM·GPU 메모리 사용량, 장시간 안정성, 해상도 변경, 리소스 누수와 전체 처리 지연은 미검증입니다.

## 향후 통합 테스트

Swift 기반 앱을 도입하면 Xcode 빌드와 XCTest를 추가합니다. 두 플랫폼에서 같은 프로토콜 테스트 데이터를 사용합니다.
잘못된 인증서, 지문 바꿔치기, 만료된 초대, 보기 전용 세션의 입력 거부와 키를 누른 상태에서의 연결 중단을 검증합니다.

NVENC를 지원하는 전용 Windows 장비와 가상 화면으로 해상도, 프레임률, 코덱 설정, 패킷 손실과 네트워크 지연을 기록합니다.
동기화된 시계나 외부 카메라로 캡처부터 화면 표시까지의 지연 시간 중앙값과 95백분위수(p95)를 구합니다.
누락된 프레임 수와 표본 수도 함께 보고합니다. 성능 저하 판정 기준은 기준 성능을 측정한 뒤 정합니다.

## RTX 3050 NVENC 실기 결과

[Issue #7](https://github.com/injisung0818-spec/Mote/issues/7)에서 사용자가 Windows PC로 확인한 결과입니다.
WGC 회귀 테스트, NVENC 초기화, FHD·QHD H.264 하드웨어 인코딩, QHD 파일 저장과 VLC 재생에 성공했습니다.
세 인코딩 실행 모두 정상 종료했지만 지속 60 FPS와 평균 처리 시간 5 ms 이하 목표에는 도달하지 못했습니다.

| 환경 | 프로그램에서 확인한 값 |
| --- | --- |
| GPU | NVIDIA GeForce RTX 3050 |
| NVENC API | 사용 12.1 / 드라이버 지원 최대 13.0 |
| WGC 입력 | 2560×1440, BGRA8_UNORM (DXGI 87) |
| 인코더 | H.264, Bgra8 입력, P3, UltraLowLatency |
| 비트레이트 제어 및 GOP | CBR, 120프레임 |

### 캡처 전용 회귀 테스트

```powershell
.\mote-capture.exe --primary 30
```

NVENC 추가 후에도 기존 명령으로 2560×1440 화면을 30.003초 동안 정상 수집했습니다.
총 1409프레임, 평균 46.96 FPS였으며 수집 시간은 평균 0.009 ms, 최대 0.653 ms였습니다.

### 인코딩과 파일 저장

아래 세 명령은 결과 표의 열 순서와 같습니다. 마지막 실행만 파일을 저장했습니다.

```powershell
.\mote-capture.exe --primary 30 --encode --size 1920x1080 --fps 60 --bitrate 8000
.\mote-capture.exe --primary 30 --encode --size 2560x1440 --fps 60 --bitrate 12000
.\mote-capture.exe --primary 30 --encode --size 2560x1440 --fps 60 --bitrate 12000 --output capture.h264
```

| 지표 | FHD 출력 | QHD 출력 | QHD 파일 저장 |
| --- | ---: | ---: | ---: |
| 경과 시간(초) | 30.001 | 30.000 | 30.004 |
| 목표 FPS | 60 | 60 | 60 |
| 입력 프레임 | 1484 | 1562 | 1594 |
| 입력 FPS | 49.46 | 52.07 | 53.13 |
| 인코딩 프레임 | 1404 | 1455 | 1516 |
| 인코딩 FPS | 46.80 | 48.50 | 50.53 |
| IDR 수 | 12 | 13 | 13 |
| FPS 제한으로 제외한 프레임 | 80 | 107 | 78 |
| 큐 포화 알림 누락 | 0 | 0 | 0 |
| 압축 데이터(바이트) | 23330273 | 36153093 | 파일 크기로 기록 |
| 출력 파일 크기(바이트) | 저장 안 함 | 저장 안 함 | 37466893 |
| 목표 비트레이트(kbps) | 8000 | 12000 | 12000 |
| 실제 평균 비트레이트(kbps) | 6221.10 | 9640.68 | 9989.97 |
| 종료 코드 | 0 | 0 | 0 |

| 측정 구간 | 실행 | 평균(ms) | p50(ms) | p95(ms) | 최대(ms) |
| --- | --- | ---: | ---: | ---: | ---: |
| 제출 API | FHD | 0.156 | 0.140 | 0.221 | 7.038 |
| 제출 API | QHD | 0.171 | 0.158 | 0.233 | 2.312 |
| 제출 API | QHD 파일 저장 | 0.171 | 0.155 | 0.261 | 2.928 |
| GPU 입력 준비부터 출력 수신까지 | FHD | 5.474 | 5.532 | 6.764 | 14.255 |
| GPU 입력 준비부터 출력 수신까지 | QHD | 8.210 | 8.212 | 9.265 | 12.491 |
| GPU 입력 준비부터 출력 수신까지 | QHD 파일 저장 | 7.866 | 8.014 | 9.107 | 12.911 |

### VLC 재생과 결과 해석

사용자가 VLC Media Player에서 실제 NVENC 출력 파일 `capture.h264`를 열어 디코딩과 재생을 확인했습니다.
원시 H.264 스트림을 지원하지 않는 플레이어에서는 파일이 열리지 않을 수 있습니다.
VLC를 실행하고 Ctrl+O로 `capture.h264`를 선택하거나 파일을 VLC 창에 끌어 놓으세요.

- 세 실행 모두 입력부터 60 FPS 미만이었고 FPS 제한 로직이 일부 프레임을 제외했습니다. 큐 포화 알림은 한 건도 누락되지 않았습니다. 이 결과로 NVENC의 최대 처리량이나 병목 원인을 확정할 수 없습니다.
- 세 실행 모두 실제 평균 비트레이트가 목표보다 낮았습니다. QHD 두 실행의 입력 조건이 달라 파일 쓰기가 성능에 미친 영향을 분리할 수 없습니다.
- GPU 입력 준비부터 출력 수신까지의 시간은 네트워크와 클라이언트 표시를 포함한 전체 지연 시간이 아닙니다.
- 30 FPS 설정, CPU·GPU 사용률, RAM·VRAM 사용량, 장시간 안정성, 해상도 변경, 리소스 누수와 네트워크 포함 전체 지연은 미검증입니다. 실제 파일의 FFmpeg 전체 프레임 오류 검사와 정밀 화질 검증도 남아 있습니다.

## NVENC 후속 검증 절차

아래 명령은 반복 측정용 계획입니다. 위의 30초 실측과 실행 시간 및 비트레이트가 다릅니다.

개인정보가 없는 로컬 테스트 화면을 준비합니다. Windows 빌드, GPU 드라이버, 모니터 모드, 주사율, HDR 상태를 기록합니다.
작업 관리자의 GPU별 Video Encode, 3D, 전용 GPU 메모리, 프로세스 CPU, RAM과 핸들 수를 관찰합니다.
위 PowerShell 측정 코드의 ArgumentList에 인코딩 옵션을 추가해도 됩니다. 화면과 원본 로그는 공유하지 않습니다.

### 정상 경로와 성능

먼저 기존 캡처를 다시 실행합니다. 같은 QHD 주 모니터에서 아래 네 조합을 정지 장면과 지속적으로 움직이는 장면에서 각각 세 번 측정합니다.
각 실행 후 종료 코드와 지표를 따로 기록합니다. 마지막 코드만 기록하지 마세요.

```powershell
.\mote-capture.exe --primary 30
$LASTEXITCODE
foreach ($size in '1920x1080','2560x1440') {
    foreach ($fps in 30,60) {
        .\mote-capture.exe --primary 60 --encode --size $size --fps $fps --bitrate 12000
        "size=$size fps=$fps exit=$LASTEXITCODE"
    }
}
```

- 입력 FPS는 유효 WGC 수신 수, 인코딩 FPS는 출력 패킷 수를 각각 실행 시간으로 나눈 값입니다. 실제 kbps는 출력 바이트 수 × 8 ÷ 경과 초 ÷ 1000입니다.
- 프레임 수, FPS 제한으로 제외한 수, 큐 포화 알림 누락 수와 IDR 수를 기록합니다. 알림 누락을 실제 손실 프레임 수에 더하지 않습니다.
- 제출 API 시간은 `send_texture` 호출만 포함합니다. 입력 준비부터 압축 데이터 접근까지의 시간은 GPU 복사·변환, 등록, 제출과 결과 대기를 포함하며 NAL 검사와 파일 쓰기는 제외합니다.
  후자의 평균 5 ms 이하와 1080p/1440p 60 FPS는 검토할 목표입니다. 인코더 하드웨어 단독 시간이나 화면 간 지연은 아닙니다.
- 기존 WGC 결과는 인코딩 성능과 비교할 수 없습니다. 목표 미달을 포함해 표본 수와 실제 입력 빈도를 함께 기록합니다.

### 파일과 재생 추가 검사

로컬의 비공개 폴더에서 새 파일명을 사용합니다. 아래 예는 QHD 60 FPS입니다. 다른 세 조합도 각각 해상도, FPS와 파일명을 바꿔 확인합니다.
FFmpeg 도구는 검증용이며 진단 도구 실행에는 필요하지 않습니다.

```powershell
.\mote-capture.exe --primary 60 --encode --codec h264 --size 2560x1440 --fps 60 --bitrate 12000 --output test.h264
$LASTEXITCODE
(Get-Item test.h264).Length
ffprobe -v error -f h264 -count_frames -show_entries stream=codec_name,width,height,nb_read_frames -of default=nw=1 test.h264
ffmpeg -v error -xerror -f h264 -i test.h264 -f null -
$LASTEXITCODE
ffplay -f h264 -i test.h264
```

프로그램의 NAL 검사는 Annex B 시작 코드, 첫 IDR 앞의 SPS/PPS, 슬라이스와 키프레임 일치 여부만 확인합니다.
외부 디코더의 오류 여부와 종료 코드, 프레임 수, 파일 크기, 출력 해상도와 실제 영상의 색상·왜곡·깨짐을 확인합니다.

### 실패와 종료

- 같은 이름으로 다시 저장할 때 기존 파일이 그대로인지 확인합니다. 쓰기 불가 폴더에서도 오류를 확인합니다.
- 인코딩 중 해상도 변경, 대상 종료, 장치 제거 시 오류 종료와 재시작을 확인합니다. 캡처 전용은 해상도 변경 후 계속 동작해야 합니다.
- 정상 수신 중 Ctrl+C 종료 후 파일을 디코딩합니다. 600초 실행을 반복하며 리소스가 계속 증가하는지 확인합니다.
- NVIDIA 미탐지, 드라이버 부재·버전 불일치, 미지원 포맷은 해당 환경에서 확인합니다. 실행 실패를 소프트웨어 인코딩으로 대체하지 않습니다.

## macOS 로컬 합성 영상

[GPUI 측정 기록](gpui.md)에 두 표시 경로의 준비 시간, 제출률, 자원 표본과 입력 검증 범위를 정리했습니다.
Windows 실기 결과와 독립적으로 측정했습니다.

## macOS H.264 하드웨어 디코딩

[VideoToolbox 실기 검사](videotoolbox.md)는 합성 H.264를 디코딩해 Metal 경로를 비교합니다.
기존 합성 패턴과 Windows 캡처·인코딩 기록은 별도 실험으로 유지합니다.

[단일 창 Metal 통합 결과](integrated-metal.md)에서 창 전환, 입력과 장시간 검사를 확인합니다.

## Windows 후속 성능 진단

[Issue #9 실기 절차](host-performance.md)에서 동적 장면, 기존 제한기 대조, GPU 계측 및 장시간 실행을 구분합니다.
