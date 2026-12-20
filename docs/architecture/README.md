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
향후 비동기 NVENC 처리에는 장치 호환성을 확인하고 인코더 소유의 버퍼로 복사하거나 완료 시점까지 수명을 보장하는 별도 설계가 필요합니다.
WebRTC에는 인코딩된 결과만 전달할 계획입니다. 공통 세션 정책과 통신 규격은 기존 크레이트의 책임으로 남겨 둡니다.
