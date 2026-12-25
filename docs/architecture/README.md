# 세션 아키텍처 설계안

1. 두 기기를 페어링하고 시그널링을 인증합니다. 프로토콜 버전과 지원하는 영상 기능을 협상합니다.
2. WebRTC 연결을 맺고 상대 기기의 신원을 확인합니다. 호스트가 승인할 때까지 화면 캡처를 시작하지 않습니다.
3. 캡처한 프레임을 NVENC로 인코딩해 영상 트랙으로 전송합니다. macOS에서 디코딩한 최신 프레임을 표시합니다.
   대기열 크기를 제한하고 처리가 밀리면 인코딩 전에 오래된 프레임을 버립니다.
4. 입력 제어를 별도로 승인받은 뒤에만 클라이언트에서 호스트로 입력을 보내는 데이터 채널을 활성화합니다.
   Windows 호스트는 각 이벤트를 현재 세션 상태에 따라 검증합니다.
5. 연결이 끊기면 제어 권한을 회수하고 눌린 키와 버튼을 해제한 뒤 캡처를 중단합니다. 재연결 시 새로 승인을 받습니다.

시그널링 배포 방식, NAT 통과 서비스와 라이브러리는 아직 정하지 않았습니다.
결정 사항은 [의사결정 기록](../decisions/README.md)에 남깁니다.

## 로컬 화면 캡처 진단 도구

이 도구는 원격 세션과 분리되어 있습니다. 로컬 사용자가 주 모니터와 제한 시간을 지정해 직접 실행합니다.
향후 원격 연결에 통합할 때는 위의 인증 및 호스트 승인 절차를 먼저 거쳐야 합니다.

### 기술 선택

| 선택지 | 판단 근거 |
| --- | --- |
| Windows Graphics Capture(WGC) | 모니터 단위의 캡처 대상과 프레임 도착·대상 종료 이벤트를 제공합니다. 이번 구현의 기준 API입니다. |
| DXGI Desktop Duplication | 출력 복제와 변경 영역 중심 처리에 적합하지만 WGC 요구 범위를 벗어나므로 별도 백엔드를 추가하지 않았습니다. |
| Microsoft의 Rust `windows` 바인딩 | WinRT와 D3D11을 같은 바인딩으로 사용하고 프레임 풀과 COM 객체의 수명을 직접 관리합니다. Windows에만 의존성을 선언했습니다. |
| `windows-capture` | 상위 수준의 콜백으로 초기 작업을 줄일 수 있습니다. 여기서는 텍스처 획득과 반환, 풀 재생성 시점을 직접 제어하기 위해 공식 바인딩을 선택했습니다. |

[WGC 안내](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture),
[CreateForMonitor](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor),
[Win32 예제](https://github.com/robmikh/Win32CaptureSample),
[windows-rs](https://github.com/microsoft/windows-rs),
[windows-capture](https://docs.rs/windows-capture/latest/windows_capture/)를 참고했습니다.

### 프레임 수명과 오류 처리

1. 호출 스레드에서 WinRT MTA를 초기화하고 주 모니터의 `GraphicsCaptureItem`과 하드웨어 D3D11 장치를 만듭니다.
2. `CreateFreeThreaded`로 버퍼 두 개를 갖는 풀을 만듭니다. UI 메시지 루프 없이 내부 스레드의 `FrameArrived`에서 최대 두 개의 알림만 대기시킵니다. 가득 차면 추가 알림을 버립니다.
3. 수신 스레드가 `TryGetNextFrame`으로 프레임을 가져옵니다. 빈 크기는 건너뛰고 크기가 바뀌면 기존 프레임을 닫은 뒤 풀을 재생성합니다. 전환 중 잘린 프레임은 전달하지 않습니다.
4. 표면에서 `ID3D11Texture2D`를 얻어 실제 크기와 BGRA8 UNORM을 검사합니다. 동기 콜백에 `Frame<'_>`을 빌려주고 반환 직후 프레임을 닫습니다. 소비자는 텍스처 참조를 복제해 보관하면 안 됩니다.
5. 대상 종료, 주 모니터 변경이나 API 오류가 발생하면 실패를 반환합니다. 알림 대기 중에는 100 ms 간격으로 장치 제거 여부를 확인합니다. 종료 시 이벤트를 해제하고 세션과 풀을 닫은 뒤 WinRT를 정리합니다.

### 비용과 한계

SDR BGRA8은 픽셀당 4바이트입니다. 예를 들어 1920×1080을 60 FPS로 CPU에 한 번 복사하면 패딩을 제외하고 초당 약 498 MB를 옮깁니다.
이는 계산 예시입니다. 진단 도구는 GPU 텍스처를 CPU 버퍼로 읽거나 별도 픽셀 배열을 할당하지 않습니다. 드라이버 내부 복사 비용은 측정하지 않았습니다.
HDR 화면은 색이 잘릴 수 있습니다. 콜백이 느리면 프레임이 누락될 수 있습니다.

## 선택적 NVENC 처리 경로

`--encode`를 지정하면 아래 경로를 사용합니다. [기술 선택 기록](../decisions/0001-nvenc-h264.md)에 대안과 제약을 정리했습니다.

```text
WGC BGRA8 → GPU 복사 → [필요 시 크기·색상 변환] → NVENC H.264
         → Annex B 패킷과 PTS, IDR 여부 → 통계 및 선택적 로컬 파일
```

1. 캡처 전용 모드는 기본 어댑터를 유지합니다. 인코딩 시 DXGI에서 첫 NVIDIA 하드웨어 어댑터를 선택하고 WGC와 NVENC가 한 D3D11 장치를 공유합니다.
   내장 GPU가 연결된 화면의 교차 어댑터 비용은 미측정입니다. 매 프레임 장치와 텍스처 형식을 확인합니다.
2. NVENC의 입력 목록에 ARGB가 있으면 리틀 엔디언 BGRA8을 사용합니다. 같은 크기라면 `CopyResource`로 인코더 소유 텍스처 한 장에 복사합니다.
   크기가 다르거나 NV12만 지원하면 고정 BGRA8 중간 텍스처 한 장을 더 사용합니다.
   [D3D11 VideoProcessorBlt](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-id3d11videocontext-videoprocessorblt)가 SDR BT.709 기준으로 크기 조정과 필요한 색 변환을 수행합니다.
   미지원 조합은 실패하며 CPU 폴백은 없습니다. GPU 내부 복사가 있어 완전한 Zero-copy는 아닙니다.
3. 첫 WGC 시각을 기준으로 목표 FPS마다 구간을 나누고 각 구간의 첫 프레임만 선택합니다. 한 틱(100 ns)의 절삭 오차를 보정합니다.
   비어 있는 구간에는 복제 프레임을 만들지 않습니다. 큐 포화로 버린 알림 수와 수신 후 FPS 제한으로 제외한 프레임 수는 따로 셉니다. WGC 내부 누락 수는 알 수 없습니다.
4. 텍스처 등록과 매핑은 바인딩이 관리합니다. 한 장을 제출한 후 출력 버퍼를 잠그고 `EncodedFrame`으로 압축 바이트, WGC PTS(100 ns), 키프레임 여부를 빌려줍니다.
   출력 콜백이 끝나야 잠금과 매핑이 풀립니다. 이후에만 입력 버퍼를 재사용합니다. 향후 전송이 별도로 진행되면 압축 데이터 소유권을 확보해야 합니다.
5. 종료 시 EOS를 제출하고 잔여 패킷과 출력 수를 확인합니다. 오류 시에도 인코더의 해제 경로에서 매핑, 등록, 버퍼와 세션을 정리하고 D3D11 참조를 해제합니다.
   인코딩 중 입력 해상도가 바뀌면 스트림 혼합을 피하기 위해 종료합니다. 캡처 전용 모드는 기존처럼 풀을 재생성합니다.

통계에 쓰는 시간 표본은 실행당 최대 600초, 목표 60 FPS로 제한합니다. 파일 쓰기와 소비자는 동기식입니다. 드라이버 호출이 막히면 Ctrl+C 처리가 늦어질 수 있습니다.
