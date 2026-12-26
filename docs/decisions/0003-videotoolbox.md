# 0003. VideoToolbox와 별도 Metal 영상 렌더러

[Issue #12](https://github.com/injisung0818-spec/Mote/issues/12) · 상태 **제안** · 권장안 **B. GPUI UI와 별도 Metal 영상 렌더러 결합**

[ADR 0002](0002-gpui.md)의 채택 보류를 재검토한 후속 제안입니다. 승인 전에는 기존 기록과 클라이언트 구성을 유지합니다.
현재 GPUI 창과 MTKView 창은 비교용으로 분리되어 있습니다.

## 판단 근거

[측정 결과](../testing/videotoolbox.md)에서 Apple M5는 Windows NVENC QHD 원본과 합성 H.264 모두에서 하드웨어 디코딩을 실제로 사용했습니다.
두 화면 밖 경로 모두 QHD 60에 근접했지만 기본 GPUI의 420f 전용 셰이더에서 BT.709 기준 대비 채널 오차가 최대 21단계였습니다.
별도 셰이더는 같은 디코딩 버퍼의 표본에서 기준값과 일치했고 420v도 처리했습니다.
NVENC 원본의 624채널 표본에서도 최대 오차는 GPUI 18, 별도 Metal 0이었습니다. 원본의 색 행렬은 명시되지 않아 BT.709를 가정했습니다.
합성 QHD 장시간 시험에서 최대 디코딩 지연 745 ms가 관측되어 두 경로 모두 일정한 표시 간격을 보장하기 어렵습니다.
따라서 기존 Rust UI와 입력을 유지하되 색 변환과 영상 표시 시점은 별도의 Metal 뷰에서 관리하는 방안을 우선합니다.

| 후보 | 이점 | 비용 및 판단 |
| --- | --- | --- |
| A. GPUI만 사용 | Rust로 UI, 입력과 영상 관리 가능 | 420v 직접 지원 부재와 고정 행렬의 색 오차로 보류 |
| B. GPUI + Metal | Rust 파서와 세션 및 기존 UI 재사용, NV12 두 범위와 외부 텍스처 제어 | 뷰 배치, 포커스, GPUI 오버레이, 장치와 명령 완료 수명 조정이 필요해 통합 실험 후 확정 |
| C. SwiftUI/AppKit + Metal | 네이티브 뷰 통합과 SDK 접근 편리 | UI와 입력 재작성 및 Rust 경계 추가. MTKView 실험만으로 SwiftUI 전체 성능 우위를 판단할 수 없음 |
| D. 판단 유보 | 인코딩 전 기준 화면과 표시 시각을 확보한 뒤 비교 가능 | 기본 색 행렬의 한계가 실측되어 다음 실험은 B로 좁힐 수 있음 |

## 의존성과 운영

GPUI 0.3.0은 Apache-2.0이며 1.0 이전 API 변경과 Apple 렌더러의 bench-support 의존성을 추적합니다.
[H.264 판독기](https://github.com/dholroyd/h264-reader) 0.10.0은 MIT 또는 Apache-2.0입니다. SPS/PPS와 RBSP를 읽는 데 쓰고
지원하는 AU 경계는 별도로 제한합니다. 작은 0.x 의존성이므로 버전을 고정하고 업데이트마다 손상 입력과 실제 스트림 회귀 검사를 반복합니다.
[objc2-video-toolbox](https://docs.rs/objc2-video-toolbox/0.3.2/objc2_video_toolbox/struct.VTDecompressionSession.html) 바인딩도 검토했습니다.
세션과 콜백 소유권, MTKView delegate 및 Objective-C ARC를 SDK로 함께 검사하기 위해 두 네이티브 파일에 Apple 호출을 모았습니다.
Rust 쪽은 objc2 Core Video 참조와 명시적인 FFI 경계를 사용합니다. 브리지 ABI 유지와 SDK 버전별 빌드 검사가 추가 비용입니다.
제품에 FFmpeg를 링크하지 않습니다. 배포 전 Apple SDK 조건, 전이 의존성 고지 및 서명·공증을 확인합니다.

## 채택 전 확인

1. 명시적인 BT.709 색상표를 Windows NVENC로 인코딩하고 원본·디코딩·표시 결과를 비교합니다. 호스트와 색 메타데이터 전달 규약을 정합니다.
2. 잠금 해제 상태에서 GPUI 컨트롤과 Metal 뷰를 같은 창에 배치해 입력, 가림, 크기와 배율 변경, 디스플레이 동기화를 시험합니다.
3. 실제 표시 시각, 지연 분포, 절전 복귀와 장시간 GPU 리소스 추이를 확인합니다. 표시 통합 비용이 크면 C와 다시 비교합니다.
