# ADR 0004 · GPUI 창의 영상 영역에 MTKView 삽입

[Issue #15](https://github.com/injisung0818-spec/Mote/issues/15)에서
[GPUI 검토](0002-gpui.md)와 [VideoToolbox 결정 B](0003-videotoolbox.md)를 로컬 재생에 적용합니다.

## 선택 근거

GPUI 0.3.0의 Window는 HasWindowHandle을 구현하며 플랫폼 창에 위임합니다.
같은 버전 gpui_platform_macos의 src/window.rs에서 MacWindow는 native_view를
[AppKitWindowHandle.ns_view](https://docs.rs/raw-window-handle/0.6.2/raw_window_handle/struct.AppKitWindowHandle.html)로 반환합니다.
내부 구조체에 접근할 필요가 없습니다. 메인 스레드에서 빌린 NSView의 window와 bounds를 사용합니다.

| 후보 | 검토 |
| --- | --- |
| A · [MTKView](https://developer.apple.com/documentation/metalkit/mtkview) 자식 뷰 | 채택. 기존 delegate와 셰이더, drawable, 캐시, 측정 코드 재사용. GPUI 창 한 개로 동작 |
| B · CAMetalLayer 기반 NSView | 같은 부모에 삽입 가능하지만 drawable 확보·크기 변경·render pass 관리를 직접 구현해야 합니다. 별도 실행 비교는 하지 않았습니다 |
| C · GPUI 플랫폼 확장 | 공개 핸들은 A에 사용합니다. 일반 창의 Metal pass와 명령 큐를 빌려 임의 셰이더를 그리는 공개 경로는 확인하지 못했습니다. 기존 surface의 색 변환 한계는 ADR 0003에 남깁니다 |

최소 구현에서 [addSubview](https://developer.apple.com/documentation/appkit/nsview/addsubview%28_%3A%29) 후
부모와 자식의 NSWindow 객체가 같았고 1024×577pt에서 2048×1154px drawable과 표시 콜백을 확인했습니다.
GPUI 레이어를 교체하거나 별도 창을 겹치지 않습니다. Metal 장치는 시스템 기본값이며 영상 큐와 캐시는 독립적입니다.
GPUI와 장치 객체 공유를 전제하지 않으며 드라이버 내부 복사 여부는 확인하지 않았습니다.

## 경계와 제약

- GPUI가 창과 이벤트 루프를 소유합니다. 자식 뷰는 GPUI가 그린 콘텐츠보다 앞에 있으므로
  같은 영역에 GPUI 팝오버를 그리면 가릴 수 있습니다. 툴바와 진단은 영상 바깥에 배치합니다.
  향후 메뉴를 추가하면 영역을 분리하거나 영상 뷰를 숨겨야 합니다.
- 상단 56pt와 하단 40pt 및 선택적 진단 48pt를 GPUI와 브리지가 공유합니다. 부모 bounds에서
  flipped이면 위쪽, 아니면 아래쪽 여백을 원점에 더합니다. convertSizeToBacking으로 drawable을 맞춥니다.
  자유 배치나 스크롤 화면으로 확장할 때는 실제 요소의 클리핑 영역도 전달해야 합니다.
- 영상은 drawable에 맞춰 비율을 유지하고 남는 부분을 검게 지웁니다. GPUI는 좌상단 기준 포인트에서
  같은 비율의 영상 사각형을 구하고 그 안에서만 0~1로 정규화합니다. 포인터 좌표에 Retina 배율을 중복 적용하지 않습니다.
- MTKView는 hitTest에서 nil을 반환하며 first responder가 되지 않습니다. 영상 클릭 후 GPUI가 키를 처리합니다.
  도구 조작과 포커스 변경은 눌림을 초기화하고 드래그 이탈은 버튼을 취소합니다. 외부로 입력을 보내지 않습니다.
- [통합 실측과 미검증 범위](../testing/integrated-metal.md)를 참조하세요.
