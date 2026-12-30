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
3. WGC 시각(100 ns)에 목표 FPS를 곱해 정수 마감 시각을 관리합니다. 1/4 주기까지 조기 도착을 허용하고 그 이상 늦으면 기준을 새로 잡습니다.
   --legacy는 첫 시각부터 고정 구간별 첫 프레임을 쓰며 한 틱의 절삭만 보정합니다. 두 경로 모두 중복과 역행을 제외합니다.
   비어 있는 구간에는 복제 프레임을 만들지 않습니다. 큐 포화로 버린 알림 수와 수신 후 FPS 제한으로 제외한 프레임 수는 따로 셉니다. WGC 내부 누락 수는 알 수 없습니다.
4. 텍스처 등록과 매핑은 바인딩이 관리합니다. 한 장을 제출한 후 출력 버퍼를 잠그고 `EncodedFrame`으로 압축 바이트, WGC PTS(100 ns), 키프레임 여부를 빌려줍니다.
   출력 콜백이 끝나야 잠금과 매핑이 풀립니다. 이후에만 입력 버퍼를 재사용합니다. 향후 전송이 별도로 진행되면 압축 데이터 소유권을 확보해야 합니다.
5. 종료 시 EOS를 제출하고 잔여 패킷과 출력 수를 확인합니다. 오류 시에도 인코더의 해제 경로에서 매핑, 등록, 버퍼와 세션을 정리하고 D3D11 참조를 해제합니다.
   인코딩 중 입력 해상도가 바뀌면 스트림 혼합을 피하기 위해 종료합니다. 캡처 전용 모드는 기존처럼 풀을 재생성합니다.

시간 통계는 각 구간별 고정 크기 히스토그램을 사용합니다. 파일 쓰기와 소비자는 동기식입니다. 드라이버 호출이 막히면 Ctrl+C 처리가 늦어질 수 있습니다.

### #9 처리 구간과 수명

- [알림 큐](../../apps/windows-host/src/notify.rs)는 잠금 안에서 시각과 준비 여부만 추가·제거합니다.
  풀과 같은 두 칸이며 대기 중에는 잠금을 놓습니다. 콜백은 GPU 작업과 파일 I/O를 하지 않습니다.
  프레임을 풀 외부에 쌓지 않습니다. 가득 찬 큐에서 새 알림을 버리므로 최신 프레임 우선 전달을 보장하지는 않습니다.
  WGC 공급과 장치 대기 결과를 확인한 뒤 오래된 캡처를 선별하거나 작업자를 분리할지 판단합니다.
- 캡처는 풀 호출, SystemRelativeTime 조회, 표면과 텍스처 획득을 구분합니다. 수집 전체 시간은 기존처럼 풀 호출 직전부터
  텍스처 검사까지이며 새 시각 확인도 포함합니다. 프레임 선별은 GPU 복사 전에 끝납니다.
- 같은 크기의 BGRA 경로는 대상 COM 참조를 한 번 확보합니다. 기본 변환 경로는 중간 버퍼와 뷰를 재사용합니다.
  --direct-view는 변환이 필요할 때에만 WGC 텍스처로 현재 프레임 전용 Video Processor 입력 뷰를 시도합니다.
  성공하면 명시적 중간 복사를 생략합니다. 생성 실패 후에는 고정 입력 뷰로 돌아갑니다. Blt 오류는 그대로 반환합니다.
  뷰 생성 비용과 복사 절약의 순효과는 미측정입니다. WGC 프레임은 출력 수신까지 살아 있습니다.
- [D3D11 쿼리](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/ne-d3d11-d3d11_query)는 장치당 한 세트입니다.
  disjoint 범위 안에서 복사 전·후와 Blt 후의 GPU 시각을 기록합니다. GPU 출력 수신 뒤
  [GetData](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-id3d11devicecontext-getdata)를 DONOTFLUSH로 한 번씩 확인합니다.
  대기나 재시도 없이 S_OK, 유효 주파수와 순서만 채택합니다. 미지원·미완료·불연속은 누락 표본입니다.
  명령 사이 유휴·의존성이 포함될 수 있습니다. 크기와 색 변환은 동일 Blt이며 별도 엔진 실행 시간을 추정하지 않습니다.
- [rusty_nvenc 0.7.1](https://docs.rs/crate/rusty_nvenc/0.7.1/source/src/encoder.rs)의 send_texture는 첫 등록 또는 재사용,
  매핑과 EncodePicture를 묶습니다. receive_packet_with 진입부터 콜백까지는 완료 대기·Lock·타임스탬프 조회,
  콜백은 AU 검사와 선택적 파일 쓰기, 반환까지는 Unlock·매핑 정리 등입니다. 내부 단일 API 비용은 분리할 수 없습니다.
  P3 ULL CBR, B-frame과 출력 지연 0을 유지합니다. 별도 lookahead를 켜지 않으며 즉시 출력이 없으면 실패합니다.
- 한 장씩 처리하며 바인딩의 등록과 비트스트림 슬롯을 재사용합니다. 비동기 다중 슬롯은 대기 중첩 가능성이 있지만
  인코딩 지연과 메모리 비용을 확인하기 전까지 보류합니다. 도입 시 슬롯별 완료 후에만 재사용하고 제출 순서로
  회수하며 종료·재구성 전 잔여 출력을 비워야 합니다.
- 소비자는 Annex B AU, 제출 번호, 해상도, WGC PTS, 출력 획득 단조 시각, IDR 정보를 받습니다.
  번호·시각·크기 불일치와 쓰기 오류는 즉시 전파합니다. 느린 소비자는 동기 경로를 지연시키지만 압축 큐를 만들지 않습니다.
  향후 WebRTC에서는 과부하 시 제출 전 캡처를 선별하고 참조 손실 후에는 다음 입력의 force_keyframe과 SPS/PPS로 복구합니다.
  현재 첫 입력에서만 강제 요청하며 PLI 처리나 네트워크 전송은 없습니다.

### Quick 이후 비교 경로

기본 허용 폭은 25%입니다. 실험용 --tolerant는 45%로 넓혀 60 FPS에서 144 Hz 한 주기(6.944 ms) 수준의
위상 차이를 흡수할 수 있도록 합니다. 입력 간격이 목표 반 주기 이내(한 틱 오차 허용)인 경우에는 조기 선점을
한 틱으로 제한합니다. 최소 제출 간격을 보장하는 정책은 아니므로 실제 제출 간격의 반 주기 미만 횟수도 비교합니다.
세 제한기를 동시에 모의 실행하는 --profile은 준비 구간부터 상태를 반영합니다. 선택에서 제외된 프레임은
직전 고유 입력과의 PTS 차이를 기록합니다. 기본 대비 추가 선택과 누락을 별도 집계합니다.

[SystemRelativeTime](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.direct3d11captureframe.systemrelativetime?view=winrt-28000)은
합성기의 QPC 기준 시각입니다. 프레임을 받은 직후의 QPC를 100 ns로 바꾸어 합성 이후 경과 시간을 구합니다.
음수 차이 또는 유효하지 않은 주파수는 표본에서 제외합니다. 알림과 풀이 일대일 대응하지 않을 수 있습니다.
최대 PTS 간격, 최대 준비→출력 지연과 최대 제출의 표본을 각각 보관합니다. 최대 제출과 최대 전체 처리가 같은 프레임이면 한 번만 출력합니다.
호스트의 상대 시각과 브라우저의 벽시계는 직접 빼지 않습니다.

[NVENC 비동기 방식](https://docs.nvidia.com/video-technologies/video-codec-sdk/13.0/nvenc-video-encoder-api-prog-guide/)은
Windows WDDM 지원 확인과 슬롯별 이벤트 등록이 필요합니다. 이 안내는 설계 참고용이며 실제 바인딩은 API 12.1입니다.
rusty_nvenc의 output_delay를 늘리면 이후 제출까지 출력을 보류할 수 있습니다. 이는 별도 완료 이벤트 처리와 다릅니다.
현재 입력 한 장을 덮어쓰지 않는 계약에서는 바로 적용할 수 없습니다. Quick에서 알림 포화가 없고 평균 처리가
한 프레임 주기보다 짧아 다중 버퍼의 추가 지연과 수명 비용을 정당화할 근거가 부족합니다.
향후에는 입력·출력·이벤트를 슬롯 단위로 묶고, 완료 후 순서대로 소비·해제해야 합니다. GPU 완료 이벤트까지의
벽시계에도 큐 대기가 포함됩니다. 순수 엔진 시간은 별도 GPU 추적이 필요합니다.

### 실기 검증 범위

[RTX 3050 측정 결과](../testing/README.md)에서 QHD BGRA8 입력을 FHD로 축소하거나 QHD로 유지한 두 경로 모두 Bgra8 입력으로 인코딩했습니다.
NV12 대체 경로는 이번 실행에서 검증하지 않았습니다. 큐 포화 알림 누락은 0건이었지만 입력 평균이 목표 60 FPS보다 낮았고 프레임 선별 단계에서도 제외가 발생했습니다.
후속 분석에서는 WGC 도착 간격과 선별 결과를 대조하고, GPU 복사·크기 조정, 제출과 출력 대기를 구분해 측정합니다.

## macOS 로컬 영상 실험

[시제품](../../apps/macos/README.md)은 GPUI의 `application().run`에서 창을 열고 포커스를 가진 뷰에 창 내부 이벤트를 연결합니다.
`request_animation_frame`으로 갱신을 예약합니다. 단조 시계의 경과 시간과 목표 FPS로 현재 프레임 번호를 정하고, 밀린 번호는 건너뜁니다.
뷰는 최신 프레임 한 장만 보유합니다. 영상 위치는 툴바 56pt와 상태 영역 40pt를 제외하고 16:9로 중앙 정렬합니다.
포인터에서 영상 원점을 뺀 뒤 표시 폭과 높이로 나눕니다. 여백은 무시하며 활성 창이 바뀌면 좌표를 지웁니다.

### 두 경로의 비용

- A — CPU가 행 단위 밝기 패턴을 4채널 흑백 픽셀로 확장합니다. 완성된 버퍼를 소유권 이동으로
  `RenderImage`에 넘기고 `img`로 표시합니다. 새 이미지마다 [paint_image](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/src/window.rs#L5917)가 바이트를 빌리고
  [Metal 아틀라스](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_apple/src/metal_atlas.rs#L456)의 `replaceRegion`으로 CPU 메모리에서 텍스처로 한 번 복사합니다.
  교체 시 `drop_image`로 이전 항목을 제거합니다.
- B — Metal 호환 IOSurface 속성으로 만든 Core Video 풀에서 420f 버퍼를 얻습니다. 잠근 두 평면에 행 간격을 고려해
  CPU가 직접 쓰고 잠금을 풉니다. 별도 전체 프레임 CPU 복사는 앱 코드에 없습니다.
  풀별 할당 임계값은 4장입니다. 획득에 실패하면 해당 시점을 버리고 이전 영상을 유지합니다.
  해상도 전환 시 이전 풀이 보유하던 처리 중 리소스는 잠시 공존할 수 있습니다.
- [surface](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui/src/elements/surface.rs)는 보유 참조를 장면에 전달합니다.
  [Metal 렌더러](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_apple/src/metal_renderer.rs#L1214)가 자체 장치의 CVMetalTextureCache에서 Y와 CbCr을 R8Unorm과 RG8Unorm으로 매핑합니다.
  [완료 핸들러](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_apple/src/metal_renderer.rs#L545)가 실행될 때까지 두 CVMetalTexture를 유지합니다.
  표시 경로에서 별도 전체 영상 blit은 확인되지 않았습니다. GPU 샘플링과 렌더 타깃 쓰기가 있으며 드라이버 내부 복사와 동기화 비용은 미측정입니다.

### VideoToolbox 연결 가설

향후 H.264를 [VTDecompressionSessionCreate](https://developer.apple.com/documentation/videotoolbox/vtdecompressionsessioncreate%28allocator%3Aformatdescription%3Adecoderspecification%3Aimagebufferattributes%3Aoutputcallback%3Adecompressionsessionout%3A%29)로 만든 세션에서 디코딩하고
출력 속성으로 IOSurface, Metal 호환성, 420f를 요청합니다. 콜백에서 실제 형식과 색 정보를 확인하고 참조를 유지해 최신 완료 프레임 한 장만 UI에 전달하는 방안을 검토합니다.
B에서 [CVMetalTextureCacheCreateTextureFromImage](https://developer.apple.com/documentation/corevideo/cvmetaltexturecachecreatetexturefromimage%28_%3A_%3A_%3A_%3A_%3A_%3A_%3A_%3A%29) 이후 경로를 합성 데이터로 시험했습니다.

고정 버전의 surface는 full-range NV12(420f)만 허용합니다. video-range NV12(420v), BGRA 또는 외부 MTLTexture를 그대로 넘길 수 없습니다.
[프래그먼트 셰이더](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_apple/src/shaders.metal#L953)는 YCbCr을 고정 행렬로 RGB로 변환합니다.
BT.709 등 원본 색 정보와의 일치 여부, 디코더 자체 변환 비용과 별도 GPU 변환 시 장치 및 완료 동기화를 검증해야 합니다.
이번 실험은 디코더와 네트워크를 포함하지 않습니다.

## 로컬 H.264 재생 실험

위 연결 가설의 후속 작업으로 [Issue #12](https://github.com/injisung0818-spec/Mote/issues/12)에서 다음 경로를 구현했습니다.

1. [Annex B 파서](../../apps/macos/src/annex.rs)가 3·4바이트 시작 코드를 분리하고 SPS와 PPS를 읽습니다.
   AUD·SEI는 다음 영상 앞에 보존합니다. 순차 I/P에 한해 first_mb_in_slice가 0이면 새 AU를 시작하고 증가하는 나머지 슬라이스를 결합합니다.
   IDR 이전은 버리고 변경된 파라미터는 다음 IDR에서 활성화합니다. 동일한 SPS/PPS 반복은 세션을 유지합니다.
   파라미터 한 쌍만 활성화하며 B 프레임, 필드 영상, FMO, 임의 슬라이스 순서와 다중 프로그램은 지원하지 않습니다.
   프레임 경계 전체를 판정하는 범용 H.264 파서는 아닙니다. 정상 헤더 뒤의 손실은 디코더가 은폐할 수 있습니다.
2. NAL마다 4바이트 big-endian 길이를 붙여 AVCC 샘플을 만듭니다. 파일 128 MiB, 10만 NAL, 18,000 AU, AU당 8 MiB,
   파라미터 각각 65,535바이트 및 누적 8 MiB로 한정합니다. 압축 데이터를 파일 단위로 읽어 변환 중 원본과 출력이 공존합니다.
3. [디코더](../../apps/macos/src/decoder.rs)는 [Apple SDK 브리지](../../apps/macos/native/video.m)에서
   CMVideoFormatDescriptionCreateFromH264ParameterSets로 포맷을 생성하고 CMBlockBuffer에 압축 데이터를 한 번 복사해 CMSampleBuffer를 구성합니다.
   VTDecompressionSessionCreate에 하드웨어 필수 조건을 전달하고 첫 콜백 후
   [UsingHardwareAcceleratedVideoDecoder](https://developer.apple.com/documentation/videotoolbox/kvtdecompressionpropertykey_usinghardwareacceleratedvideodecoder)를 조회합니다.
   미확인 시 실패하며 소프트웨어 fallback은 없습니다.
4. [작업 스레드](../../apps/macos/src/player.rs)가 한 번에 AU 하나를 제출합니다.
   [비동기 디코딩](https://developer.apple.com/documentation/videotoolbox/vtdecompressionsessiondecodeframe%28_%3Asamplebuffer%3Aflags%3Aframerefcon%3Ainfoflagsout%3A%29) 콜백에서 CVPixelBuffer를 retain하고
   VTDecompressionSessionWaitForAsynchronousFrames 이후에만 결과를 읽습니다. 전달한 PTS와 출력 PTS 일치, 두 평면, IOSurface, 크기와 실제 포맷을 검사합니다.
   호출 간 병렬성보다 수명과 순서를 우선했습니다. 출력 한 장을 덮어쓰고 UI가 보유한 참조와 GPU 처리 중 참조는 별도로 유지됩니다.
   세션 종료 시 대기, invalidate, release 순으로 정리합니다. 비 IDR 오류 후 다음 IDR까지 기다리고 세션을 다시 엽니다.
   IDR 오류나 누적 오류 5건이면 중단합니다. 이전 합성 경로의 4장 제한은 VideoToolbox 내부 풀에는 적용되지 않습니다.
5. GPUI 직접 비교 창은 420f를 surface로 넘깁니다. 화면 밖 비교는 [같은 Metal 백엔드](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_apple/src/metal_renderer.rs#L662)의 PaintSurface와 render_scene을 씁니다.
   [MTKView 비교 구현](../../apps/macos/native/metal.m)은 자체 장치에서 CVMetalTextureCache로 Y와 CbCr 텍스처를 만들고 BT.709 변환을 수행합니다.
   창에서는 중앙 정렬과 비율 유지를 적용하고 같은 셰이더를 화면 밖에서도 사용합니다. 명령 완료까지 원본과 두 CVMetalTexture 참조를 보유합니다.
   색상 검사 외에는 디코딩된 픽셀을 CPU로 읽지 않습니다. 샘플링과 타깃 쓰기, 요청 범위가 다른 경우의 변환 비용이 있으며 드라이버 내부 복사 횟수는 미측정입니다.

WebRTC 연동 시 RTP 역패킷화와 유실 복구를 파일 파서 앞단과 분리하고 프레임별 미디어 시각을 현재 합성 PTS 자리에 전달합니다.
지연 시 참조가 필요한 압축 P 프레임을 무작정 버리지 않고 디코딩된 최신 출력만 유지합니다. 참조 손실 시 키 프레임을 요청합니다.

### PR #13 수명과 동기화 검토

- Rust의 Decoder와 Metal은 소유 핸들을 복제하지 않습니다. Decoder는 작업자 한 곳에서만 사용합니다.
  슬라이스 포인터는 포맷 생성 또는 압축 데이터 복사 호출 중에만 유효합니다. 콜백 컨텍스트는 힙의 Decoder이며
  Objective-C 콜백이 Rust 함수를 호출하지 않아 콜백에서 Rust panic이 전파되는 경로가 없습니다.
- 단일 AU 요청과 비동기 완료 대기를 직렬화합니다. 콜백은 성공한 출력 한 장을 retain하며 대기 성공 후에만
  출력 참조를 Rust로 이전하고 C 슬롯을 비웁니다. 실패 시 호출자는 해당 세션을 재사용하지 않습니다.
  종료 시 대기와 무효화 이후 세션, 포맷, 미이전 버퍼와 컨텍스트를 정리합니다. 샘플과 블록은 오류 경로에서도 해제합니다.
- Rust의 Buffer는 완료된 버퍼를 읽기 전용으로 이동할 때만 Send를 사용합니다. UI가 들고 있는 참조는 작업자 슬롯과 별개입니다.
  교체 시 이전 참조를 반납합니다. 정지 시 작업자를 join하고 화면 참조를 비웁니다. EOF는 마지막 장을 의도적으로 보유합니다.
  색 검사에서만 잠근 두 평면의 주소와 행 크기를 확인하고 읽은 후 잠금을 풉니다. 기존 합성 풀은 새로 빌린 버퍼에만 씁니다.
- MTKView는 메인 스레드에서 제출합니다. CVMetalTextureCache는 뷰당 하나이며 새 입력의 두 평면 래퍼와 원본은
  MTLCommandBuffer 완료 확인까지 유지합니다. MTLTexture는 래퍼에서 빌리며 별도 소유 참조로 해제하지 않습니다.
  실패 도중 생성된 평면도 Metal 핸들 파기 시 정리합니다. 표시 콜백은 번호만 복사하며 뷰나 Rust 포인터를 보유하지 않습니다.
  생성과 프레임 처리에 autoreleasepool을 적용하고 창의 자동 해제를 끈 상태에서 브리지 소유권을 한 번 반환합니다.
- GPUI 0.3.0의 MetalRenderer는 surface_textures를 완료 핸들러가 소유하도록 합니다. 일반 창의 명령 버퍼는 공개되지 않아
  완료 수나 실제 캐시 내부 참조 수는 미측정입니다. VideoToolbox 내부 풀과 합성 패턴용 CVPixelBufferPool도 구분합니다.
  관측한 객체 수는 retain 횟수가 아닙니다. 매 프레임 캐시를 비우는 변경은 하지 않았습니다.

## 단일 창 로컬 재생

[ADR 0004](../decisions/0004-integrated-metal.md)에 따라 앱의 Viewer가 재생 세대와 GPUI 창 상태를 관리합니다.
파일 작업자는 Annex B를 AU로 분리하고 SPS/PPS 변경에 따라 VideoToolbox 세션을 재구성합니다.
향후 WebRTC 수신부는 순서와 시간 정보를 갖춘 AU를 디코더에 공급하는 지점에서 연결합니다.
현재의 파일 재생 속도 제어는 네트워크 시계로 사용하지 않습니다.

1. 작업자는 디코딩 완료 후 IOSurface 기반 버퍼 한 장을 최신 슬롯에 넣고 용량 1의 채널로 깨웁니다.
   알림에는 영상 참조가 없습니다. 이전 세대 알림은 폐기합니다.
2. GPUI 메인 스레드에서 알림 또는 레이아웃 갱신 시 가시성을 확인합니다. 가려진 동안 최신 슬롯을
   교체하고 복원되면 최신 장부터 제출합니다. 영상 업데이트 주기는 GPUI 직접 그리기와 분리합니다.
3. Rust Metal 핸들이 Objective-C 객체를 소유합니다. 브리지는 부모 포인터를 저장하지 않고 자식만
   유지합니다. MTKView는 수동 draw 방식으로 NV12 두 평면을 BT.709로 변환합니다. 캐시 보관 시간은
   0.15초입니다. 명령 하나의 GPU 완료를 메인 스레드에서 기다린 뒤 평면과 입력 retain을 해제하므로
   GPU 지연이 UI에 영향을 줄 수 있습니다. EOF와 크기 변경을 위해 마지막 출력 한 장은 별도로 보존합니다.
4. 정지와 파일 변경 시 뷰 delegate를 끊고 자식을 제거합니다. 작업자에게 중단을 요청한 후 UI는
   파일 I/O를 기다리지 않습니다. 작업자는 독립된 공유 상태를 소유하므로 이전 파일을 읽는 동안 잠시 겹칠 수 있습니다.
   창 종료 시 활성 작업자를 정리합니다. 표시 콜백은 번호만 복사합니다. 창 소유권은 GPUI에 남습니다.
