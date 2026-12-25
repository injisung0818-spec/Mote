# Mote macOS 클라이언트 시제품

[Issue #10](https://github.com/injisung0818-spec/Mote/issues/10)에서 Rust와 GPUI로 로컬 합성 영상을 표시합니다.
Windows 연결, 디코딩, 입력 전송이 없으며 시스템 전역에서 키를 수집하지 않습니다.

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

앱은 기본적으로 FHD 30 FPS로 시작합니다. 상단에서 FHD·QHD 및 30·60 FPS를 선택하면 통계가 초기화됩니다.
밝기 경계와 주사선이 움직이는 컬러 패턴은 Core Video 경로, 흑백 패턴은 일반 이미지 경로입니다.
창 크기를 조절해도 원본 비율을 유지합니다. 하단은 새 프레임의 평균 GPUI 제출률, 평균 준비 시간과 놓친 목표 시점을 보여줍니다.
진단을 켜면 이벤트별 누적 횟수와 영상 안의 현재 상대 좌표가 표시됩니다. 창을 닫으면 종료합니다.

- [app.rs](src/app.rs)에서 창, 컨트롤, 이벤트 및 목표 시점을 관리합니다.
- [render.rs](src/render.rs)에서 프레임을 생성하고 버퍼 수명을 관리합니다.
- [diagnostics.rs](src/diagnostics.rs)에서 측정 구간의 통계를 계산합니다.

[측정 절차와 실측값](../../docs/testing/gpui.md) · [렌더링 구조](../../docs/architecture/README.md) · [기술 판단](../../docs/decisions/0002-gpui.md)
