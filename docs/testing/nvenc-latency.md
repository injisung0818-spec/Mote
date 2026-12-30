# RTX 3050 Phase 실측과 NVENC 지연 비교

[기존 시험](host-performance.md)에 이어 b266edf에서 측정했다. 아래 9회는 새 계측 빌드 이전 결과다.
Windows 10.0.26100.0, 드라이버 32.0.15.9186, GeForce RTX 3050, 2560×1440, 설정 144 Hz(Windows 보고 143 Hz).
WGC 단독은 NVIDIA 지정, 인코딩은 H.264 P3 Bgra8 UltraLowLatency CBR 60 FPS, QHD 12000 / FHD 8000 kbps다.
기본과 Phase는 제한기 이름이다. 두 조건 모두 WGC 간격을 명시했고 재조회 값은 요청과 일치했다.

## 실행별 대조

Refresh 인자, 종료 코드, 오류 로그, 디스플레이 정보와 WGC Trace를 확인했다. 세 Chrome CSV의 같은 Unix 시각 표본은 한 번만 사용했다.
프로세스 시작 후 5~36초에 완전히 포함된 가시·포커스 상태의 29~30개 표본에서 프레임 합계를 시간 합계로 나눴다.
시작은 KST 측정 시작 근삿값이다. 초기화 오차가 있어 개별 rAF와 WGC 프레임의 대응 관계는 알 수 없다.

| 시작 | ms / 제한기 | 대상 | Chrome FPS | WGC FPS | 획득 → 완료 | 제한 제외 | 완료 FPS |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| 16:50:10.849 | 8 기본 | 단독 | 139.70 | 72.19 | 2239 | — | — |
| 16:50:47.610 | 8 기본 | QHD | 140.63 | 72.16 | 2238 → 1493 | 745 | 48.14 |
| 16:51:24.431 | 8 기본 | FHD | 139.33 | 72.33 | 2243 → 1499 | 744 | 48.34 |
| 16:58:42.354 | 8 Phase | 단독 | 140.04 | 72.19 | 2238 | — | — |
| 16:59:19.084 | 8 Phase | QHD | 140.34 | 72.26 | 2241 → 1858 | 383 | 59.91 |
| 16:59:55.873 | 8 Phase | FHD | 139.77 | 72.29 | 2241 → 1859 | 382 | 59.96 |
| 17:06:22.546 | 0 기본 | 단독 | 138.40 | 138.48 | 4293 | — | — |
| 17:06:59.530 | 0 기본 | QHD | 138.80 | 138.29 | 4287 → 1838 | 2448 | 59.29 |
| 17:07:36.565 | 0 기본 | FHD | 137.20 | 137.21 | 4254 → 1822 | 2432 | 58.77 |

9회 모두 종료 코드 0, 역행·큐 포화·알림 누락 0건, 최대 큐 1/2, 인코딩 6회 오류 0건이다.
0 ms 단독 1410번과 QHD 1993번은 각각 직전 PTS와 같았다. 콜백 간격은 2.5833 / 8.3821 ms, 다음 PTS 간격은 13.8892 / 20.8340 ms였다.
고유 PTS는 4292 / 4286개다. QHD는 제한기 전에 중복 1장을 걸러 4287 − 1 − 2448 = 1838장이다.
FHD에는 중복이 없었다. 동일 시각만으로 픽셀 중복, 드라이버 원인이나 WGC 내부 손실을 판정할 수 없다.

## 처리 시간과 실제 제출 간격

단위는 ms다. 짧은 제출은 60 FPS 반 주기(약 8.33 ms) 미만이다.

| ms / 제한기 | 대상 | 준비 시작~출력 평균 / p50 / p95 / p99 / 최대 | 제출 간격 p95 / p99 / 최대 | 짧은 제출 | 실제 kbps |
| --- | --- | --- | --- | ---: | ---: |
| 8 기본 | QHD | 8.0812 / 8.0800 / 8.7900 / 8.9180 / 9.7071 | 28.86 / 30.51 / 32.8326 | 0 | 5346.43 |
| 8 기본 | FHD | 6.3526 / 6.4000 / 7.1090 / 7.3370 / 11.5955 | 29.07 / 31.31 / 33.9180 | 2 | 4108.59 |
| 8 Phase | QHD | 8.0082 / 8.0010 / 8.6380 / 8.8010 / 9.3350 | 27.96 / 29.85 / 35.2600 | 0 | 6433.43 |
| 8 Phase | FHD | 6.1764 / 6.2440 / 6.8930 / 7.0680 / 11.0191 | 28.00 / 29.47 / 32.1202 | 1 | 4810.62 |
| 0 기본 | QHD | 8.0112 / 7.9880 / 8.5760 / 8.7090 / 8.9621 | 21.77 / 24.21 / 28.5189 | 0 | 6324.50 |
| 0 기본 | FHD | 6.0683 / 6.0890 / 6.6820 / 6.8730 / 12.9001 | 22.28 / 28.01 / 29.2181 | 0 | 5449.88 |

8 ms의 약 13.89 ms 입력 간격에서 기본 제한기는 늦게 선택한 프레임의 시간 보정을 목표 주기의 25%로 제한한다.
Phase는 목표 시각을 유지해 같은 공급률에서 QHD +11.77, FHD +11.62 FPS를 얻었다.
평균 처리 시간 차이는 −0.0730 / −0.1762 ms다. 조건별 1회여서 GPU 실행 시간이 줄었다고 결론 내릴 수 없다.

준비 구간 없이 첫 측정 PTS부터 제한기를 재생했다. Phase QHD 1858장 중 810→812번의 PTS 차이는 34.7241 ms, 획득 차이는 35.1800 ms였다.
35.26 ms 제출 공백의 후보지만 기존 로그에 제출 쌍 번호가 없다. FHD 1859장의 최소 선택 PTS 차이는 13.8887 ms, 최소 획득 차이는 9.7013 ms다.
짧은 제출 1건은 PTS만으로 설명되지 않는다. 새 profile 로그에서 최단·최장 쌍의 번호와 PTS 차이, 준비 시간 및 직전 대기를 대조한다.

0 ms에 Phase를 적용한 오프라인 선택은 QHD 1859장(약 59.97 FPS), FHD 1860장(약 59.99 FPS)이다.
QHD 선택 PTS 간격 p99는 20.8345 → 27.7782 ms, 최대는 27.7785 → 34.7231 ms로 늘었다.
입력 부하와 간격 편차까지 실기로 비교한다. 31초 합성 지터 시험에서 59.94 Hz는 1859장, 75·90·100·120·144·165 Hz는 1860장, 240 Hz는 1861장을 선택했다.

## 대기 구간 분석

8 ms Phase에서 준비 / 제출 / 완료 대기와 잠금은 QHD 0.0938 / 0.1676 / 7.7468 ms(대기 96.7%), FHD 0.2178 / 0.1370 / 5.8217 ms(94.3%)다.
rusty_nvenc 0.7.1은 B 프레임과 출력 지연 없이 등록된 D3D11 입력을 매핑하고 EncodePicture 후 즉시 receive_packet_with에서 nvEncLockBitstream(doNotWait=0)을 호출한다.
출력 콜백 진입까지의 CPU 경과 시간에는 앞선 GPU 작업, 드라이버 동기화와 스케줄링이 섞인다. 이후 파일 기록과 잠금 해제는 제외된다.
별도 DriverTiming 빌드에서 map, encode, lock, unlock, unmap별 호출 수와 평균을 비교한다. 이 값도 순수 GPU 실행 시간이 아니다.

재사용 입력 텍스처의 GPU 복사 평균은 QHD 0.2638 / FHD 0.2491 ms, FHD 변환은 0.0160 ms다. CPU 시간과 합산하지 않는다.
Flush와 장치 확인은 평균 0.0793 / 0.1980 ms, FHD 최대 5.6720 ms다.
[Flush](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-id3d11devicecontext-flush)는 명령 제출 후 GPU 완료를 보장하지 않는다. 장치 간 인계 경로를 유지한다.
변환이 있는 FHD나 NV12에서만 DirectView로 중간 복사 생략을 비교하고 실제 적용·대체 횟수를 확인한다.
[NVIDIA 비동기 지침](https://docs.nvidia.com/video-technologies/video-codec-sdk/13.1/nvenc-video-encoder-api-prog-guide/index.html)에 따라 이벤트와 별도 출력 버퍼(권장 4+B개)를 쓴다면 입력도 unmap까지 재사용을 금지해야 한다.
대기열에 한 장 밀릴 때마다 60 FPS에서 약 16.67 ms가 추가될 수 있다. 미완료 수 제한, 순서 보장, 종료 시 회수와 지연 비교 전까지 동기 방식을 유지한다.

## Windows 비교 순서

최신 Windows Artifact를 새 폴더에 풀고 그 폴더에서 PowerShell을 연다. 주 모니터를 QHD 144 Hz로 설정하고 Chrome에서 host-pattern.html을 연다.
각 명령을 한 줄씩 실행하고 8초 안에 Chrome F11로 복귀한다. 전원 조건과 창 상태를 유지한다. 각 케이스는 준비 5초, 측정 31초다.
명령 하나가 끝날 때마다 Chrome에서 S를 눌러 CSV를 해당 results-Pattern-시험명-시각 폴더에 넣고 다음 명령 전에 패턴을 새로 고친다.
다음 두 명령은 Trace를 켜고 간격만 바꾼다.

```powershell
.\host-benchmark.ps1 -Suite Refresh -Phase -Interval 8 -ExpectedHz 144 -IncludeFhd -NoCounters
.\host-benchmark.ps1 -Suite Refresh -Phase -Interval 0 -ExpectedHz 144 -IncludeFhd -NoCounters
```

아래는 Trace 없이 각 6회다. BGRA8 P3 → P2 → P1 → NV12 P1 → P2 → P3 순서다.
같은 해상도·간격·포맷에서 프리셋을, 같은 프리셋에서 포맷을 비교한다. 유력 후보는 순서를 바꿔 재측정한다.

```powershell
.\host-benchmark.ps1 -Suite TuneQhd -ExpectedHz 144 -Phase -Interval 8 -NoCounters
.\host-benchmark.ps1 -Suite TuneQhd -ExpectedHz 144 -Phase -Interval 0 -NoCounters
.\host-benchmark.ps1 -Suite TuneFhd -ExpectedHz 144 -Phase -Interval 8 -NoCounters
.\host-benchmark.ps1 -Suite TuneFhd -ExpectedHz 144 -Phase -Interval 0 -NoCounters
```

후보별로 아래 표본을 분리한다. 기본 비교, 별도 계측 실행 파일, 카운터 켬, 화질 저장 순이다.
카운터 CSV에서 CPU·GPU 엔진·RAM·VRAM을 확인하고 빈 표본은 미측정으로 둔다. 저장 실행은 준비 구간도 포함한다.
결과 폴더에서 FFmpeg로 전체 디코딩을 검사하고 같은 패턴의 문자 경계·색·움직임을 비교한다. 오류가 없어도 화질 동등성을 보장하지 않는다.
사적 화면은 캡처하지 않고 영상은 로컬에서만 확인한다.

```powershell
$c = @{ Suite='Candidate'; Size='Qhd'; Phase=$true; Interval='8'; ExpectedHz=144; InputFormat='bgra'; Preset='p3' }
.\host-benchmark.ps1 @c -NoCounters
.\host-benchmark.ps1 @c -NoCounters -DriverTiming
.\host-benchmark.ps1 @c
.\host-benchmark.ps1 @c -NoCounters -SaveVideo
ffmpeg -v error -xerror -f h264 -i .\quality-1.h264 -f null -
```

아래는 다시 스크립트 폴더에서 실행한다. FHD에서는 직접 뷰를 별도로 비교한다.

```powershell
$c.Size = 'Fhd'
.\host-benchmark.ps1 @c -NoCounters
.\host-benchmark.ps1 @c -NoCounters -DirectView
.\host-benchmark.ps1 @c -NoCounters -Fps 30
```

실제 비트레이트, 제출 간격과 처리 시간 분포, 중복·역행, 큐와 오류를 함께 평가한다.
두 해상도에서 60 FPS 지속 가능성과 평균 5 ms 이하, 100 ms 초과·오류·큐 포화·중복·역행 0건을 단기로 확인한 후에만
선정 조건으로 각 해상도에서 `.\host-benchmark.ps1 @c -Duration 600 -Repeat 2`와 필요 시 `.\host-benchmark.ps1 @c -Duration 1800`을 실행한다.
D3D11 리소스 증가, 해상도 변경, 대상 종료, 직접 실행 중 Ctrl+C, 종료와 재시작을 확인한다.
실제 저장 파일로 macOS VideoToolbox·Metal 재생과 최소화·복원을 확인한다. 기존 9회에는 카운터와 영상이 없어 이 항목들은 미검증이다.
