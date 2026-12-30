# Windows 호스트

현재 실행 대상은 로컬 화면 캡처 진단 도구 `mote-capture`입니다. 원격 호스트 서비스는 아직 없습니다.
선택적으로 NVIDIA NVENC를 사용해 H.264를 생성합니다. Windows 입력 API 연동은 향후 작업입니다.
입력을 전달하기 전에 호스트 승인을 확인하고 세션 종료 시 눌린 키를 모두 해제하는 정책을 유지합니다.

## FPS 제한기 비교

144 Hz에서 8 ms로 수집한 PTS를 재생하면 기본 제한기가 1490장, 위상 유지 후보가 1860장을 선택합니다.
[RTX 3050 실기 비교](../../docs/testing/nvenc-latency.md)에서는 8 ms Phase로 QHD 59.91 FPS, FHD 59.96 FPS를 기록했습니다.
기본 실행 파일은 mote-capture.exe입니다. Candidate의 `-DriverTiming`은 별도 mote-driver-timing.exe로 NVENC 호출별 비용을 측정합니다.
Phase는 `--encode --phase` 또는 벤치마크의 `-Phase`로 선택합니다.
기본 설정은 유지됩니다. [실측과 재현 절차](../../docs/testing/host-performance.md)를 참고하세요.

## 실행

Windows 10 1903 이상 또는 Windows 11의 로그인한 데스크톱에서 D3D11 하드웨어 장치를 사용합니다.
본인 소유의 주 모니터에 민감한 창을 닫고 SDR 테스트 화면을 준비하세요. 압축을 푼 폴더에서 PowerShell로 실행합니다.

```powershell
.\mote-capture.exe --primary 30
$LASTEXITCODE
```

- 주 모니터 캡처를 명시적으로 요청해야 합니다. 제한 시간은 1~600초 또는 장기 시험용 1800초이며 Ctrl+C로 중지할 수 있습니다.
- 첫 유효 프레임과 해상도 변경 시 크기와 실제 DXGI 포맷을 출력합니다. 정상 종료 시 프레임 수, 평균 FPS, 평균·최대 수집 시간을 표시합니다.
- 종료 코드는 0이면 프레임 수신 후 정상 종료, 1이면 캡처 실패 또는 수신 프레임 없음, 2이면 인자 오류, 3이면 인코딩 모드 실패입니다.
- 기본 명령은 인코딩과 저장을 하지 않습니다. 모든 모드에서 네트워크 전송, 입력 제어와 HDR 색 변환을 하지 않습니다. 보호된 콘텐츠의 캡처를 우회하지 않습니다.

## NVENC 진단

Windows x64와 H.264 NVENC 지원 NVIDIA GPU, Windows 드라이버 531.61 이상이 필요합니다.
16:9 SDR 화면을 사용하세요. NVIDIA GeForce RTX 3050에서 기존 WGC 캡처와 FHD·QHD 인코딩, QHD 파일 저장 및 VLC 재생을 확인했습니다.
[실기 측정](../../docs/testing/README.md)에서 지속 60 FPS와 평균 처리 시간 5 ms 이하 목표에는 도달하지 못했습니다.
아래 예제로 저장한 원시 H.264 파일은 VLC에서 Ctrl+O로 열 수 있습니다.

```powershell
.\mote-capture.exe --primary 60 --encode
.\mote-capture.exe --primary 60 --encode --codec h264 --size 1920x1080 --fps 60 --bitrate 12000 --gop 120 --preset p3 --tuning ull --output capture.h264
$LASTEXITCODE
```

첫 명령은 압축 데이터를 검증하고 통계만 남깁니다. 둘째 명령은 현재 폴더에 영상도 저장합니다.
본인만 접근하는 로컬 폴더에서 실행하세요. 공유 드라이브, 동기화 폴더, 저장소는 피하세요. 녹화 전 알림과 민감한 창을 닫으세요.

| 옵션 | 값과 기본 동작 |
| --- | --- |
| `--codec` | h264만 지원 |
| `--size` | 1920x1080 또는 2560x1440. 생략하면 둘 중 입력과 같은 크기 |
| `--fps` | 30 또는 기본 60. 목표 상한이며 프레임을 복제하지 않음 |
| `--bitrate` | 100~200000 kbps. 기본 12000. 1 kbps는 1000 bit/s |
| `--gop` | 1~600 프레임. 기본은 목표 FPS의 두 배 |
| `--preset` | p1~p4. 기본 p3 |
| `--tuning` | ll(저지연) 또는 기본 ull(초저지연) |
| `--output` | 선택 항목. 경로 없이 새 파일명과 .h264 확장자만 지정 |

파일은 Annex B 원시 영상이며 소리를 포함하지 않습니다. 파일에는 WGC 시각을 따로 저장하지 않으므로 재생 시간과 실제 실행 시간은 다를 수 있습니다.
파일 생성 후 오류가 나면 빈 파일 또는 일부 영상이 남을 수 있습니다. 테스트 후 직접 삭제하세요.
실제 출력 비트레이트는 입력 빈도와 장면에 따라 CBR 목표와 다를 수 있습니다.

## 처리 단계 진단

공통 옵션은 --encode 앞에 넣습니다. --warmup 5로 5초간 준비합니다(생략 시 0초, 지정 시 1~60초).
--profile은 단계별 호출과 D3D11 타임스탬프를 추가합니다. 다음 예시는 영상 파일을 만들지 않습니다.

```powershell
.\mote-capture.exe --primary 31 --warmup 5 --profile --encode --size 1920x1080 --fps 60 --bitrate 8000 --input bgra --direct-view
```

- --input auto는 기존 BGRA 우선 정책입니다. bgra 또는 nv12로 고정하면 미지원 시 실패합니다.
- --legacy는 기존 슬롯 기반 FPS 제한기를 선택합니다. 기본값은 도착 시각의 경계 흔들림을 허용합니다.
- --direct-view는 축소 또는 색 변환 시 WGC 입력 뷰를 직접 생성해 봅니다. 생성 실패 시 기존 중간 복사를 사용합니다.
- --nvidia는 --encode 앞의 공통 옵션입니다. WGC 단독에서도 인코딩과 동일한 장치 선택 방식을 씁니다.
- --tolerant는 --encode 뒤에 지정하는 실험용 45% 허용 모드입니다. --legacy와 함께 쓸 수 없습니다.
  --profile 사용 시 같은 PTS에서 세 방식이 선택한 수를 출력합니다. 실제 제출은 한 방식만 수행합니다.
- [실기 절차](../../docs/testing/host-performance.md)에 따라 Refresh로 WGC 단독과 QHD 인코딩을 비교합니다. `--wgc-trace`는 종료 후 프레임별 시각을 출력하며 `--min-update-ms 0|8|16`을 지정한 경우에만 세션 간격을 변경합니다. 지원되지 않는 GPU 표본은 미측정으로 남깁니다.

## 문제 해결

인코딩이 시작되지 않으면 GPU, 드라이버 API와 H.264 지원을 확인하세요. 출력 파일이 이미 있으면 다른 이름을 지정합니다.
인코딩 중 해상도가 변경되면 종료 코드 3으로 중단합니다. 모니터 설정을 확인한 뒤 새 파일명으로 다시 실행하세요.


지원 여부나 시작 오류가 나오면 Windows 버전, 캡처 정책, 대화형 로그인과 디스플레이 드라이버를 확인하세요.
주 모니터가 바뀌거나 대상이 닫히면 다른 화면으로 자동 전환하지 않습니다. 대상을 확인한 뒤 다시 실행하세요.
장치가 제거되면 그래픽 장치를 복구한 뒤 다시 실행합니다. 오류를 공유할 때는 개인 환경 정보와 원본 로그를 제외하세요.

[빌드 방법](../../docs/development/README.md) · [캡처 설계](../../docs/architecture/README.md) · [실기 검증](../../docs/testing/README.md)
