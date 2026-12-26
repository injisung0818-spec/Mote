# Mote macOS 클라이언트 시제품

[Issue #10](https://github.com/injisung0818-spec/Mote/issues/10)에서 Rust와 GPUI로 로컬 합성 영상을 표시합니다.
[Issue #12](https://github.com/injisung0818-spec/Mote/issues/12)에서 로컬 Annex B H.264 하드웨어 재생을 추가했습니다.
Windows 연결 및 입력 전송은 제공하지 않으며 시스템 전역에서 키를 수집하지 않습니다.

## 실행

Apple Silicon Mac에서 최신 안정 Rust와 Xcode 개발 도구를 준비하고 저장소 루트에서 실행합니다.

```sh
cargo run --locked --release -p mote-client
# 일반 이미지 경로를 비교할 때
MOTE_IMAGE=1 target/release/mote-client
# 로컬 테스트용 앱을 만들 때
bash scripts/package-macos.sh
open target/release/Mote.app
```

앱은 로컬 파일을 기다리는 상태로 시작합니다. **합성**을 누르면 기본 FHD 30 FPS 패턴이 표시됩니다. MOTE_PATTERN=1로 바로 시작할 수도 있습니다. 상단에서 FHD·QHD 및 30·60 FPS를 선택하면 통계가 초기화됩니다.
밝기 경계와 주사선이 움직이는 컬러 패턴은 Core Video 경로, 흑백 패턴은 일반 이미지 경로입니다.
창 크기를 조절해도 원본 비율을 유지합니다. 하단은 새 프레임의 평균 GPUI 제출률, 평균 준비 시간과 놓친 목표 시점을 보여줍니다.
진단을 켜면 이벤트별 누적 횟수와 영상 안의 현재 상대 좌표가 표시됩니다. 창을 닫으면 종료합니다.

- [app.rs](src/app.rs)에서 창, 컨트롤, 이벤트 및 목표 시점을 관리합니다.
- [render.rs](src/render.rs)에서 프레임을 생성하고 버퍼 수명을 관리합니다.
- [diagnostics.rs](src/diagnostics.rs)에서 측정 구간의 통계를 계산합니다.

[측정 절차와 실측값](../../docs/testing/gpui.md) · [렌더링 구조](../../docs/architecture/README.md) · [기술 판단](../../docs/decisions/0002-gpui.md)

## 로컬 H.264 재생

1. **파일 열기**에서 신뢰하는 로컬 `.h264` 파일을 고릅니다. MP4/MOV 컨테이너는 지원하지 않습니다.
2. 30 또는 60 FPS를 선택합니다. 설정을 변경하면 처음부터 시작합니다. 원본 PTS가 없는 파일에 적용할 재생 속도입니다.
3. **정지**로 처리와 표시를 중단하고 **재생**으로 처음부터 다시 시작합니다. **반복**을 끄면 마지막 프레임에서 멈춥니다.
4. **합성**으로 기존 FHD/QHD 패턴으로 돌아갑니다. **진단**은 두 모드에서 입력 횟수와 좌표를 보여줍니다.

하단에서 실제 하드웨어 확인 결과와 포맷, 해상도, 디코딩 및 제출률, 평균 지연, 준비 시간, 출력 교체와 오류를 확인합니다.
[Issue #15](https://github.com/injisung0818-spec/Mote/issues/15)의 기본 파일 재생은 GPUI 창 안의 MTKView입니다.
영상 안을 클릭하면 키 입력 진단을 시작합니다. 툴바 조작 또는 포커스 상실 시 해제합니다.
진단 영역은 영상 아래에 있습니다. MOTE_VIDEO_RANGE=1은 420v 출력을 요청하며 기본은 420f입니다.
비교용 MOTE_RENDERER=gpui는 420f만 지원하고 BT.709 색 오차가 있습니다. mtk는 별도 창입니다.
지원 범위는 순차 I/P, SPS/PPS와 IDR이 있는 단일 프로그램 스트림이며 입력 상한은 128 MiB입니다.

```sh
# 저장소 루트에서 실행한다. 파일명은 예시이며 원본을 Git에 추가하지 않는다.
MOTE_H264=local/capture.h264 MOTE_FPS=60 target/release/mote-client
MOTE_H264=local/capture.h264 MOTE_FPS=60 MOTE_SECONDS=31 MOTE_RENDERER=mtk MOTE_VIDEO_RANGE=1 target/release/mote-client
```

[파일 생성 및 검사](../../docs/development/README.md) · [디코딩과 렌더링 측정](../../docs/testing/videotoolbox.md) · [후속 기술 제안](../../docs/decisions/0003-videotoolbox.md)

## 안정성 진단

일반 재생에서는 상세 계측을 끕니다. `MOTE_TRACE=1`은 프레임마다 시간과 카운터를 기록하므로
[제한 시간과 출력 폴더를 지정한 절차](../../docs/development/README.md)를 사용합니다.
MTKView는 GPU 완료와 시스템 표시 이벤트를 분리합니다. GPUI 후속 콜백만으로 화면 표시를 판단할 수 없습니다.
[추가 검증 결과](../../docs/testing/videotoolbox.md)에 100 ms 초과와 GPUI 제출 중단을 기록했습니다.
