# Mote

**한국어** | [English](README.en.md)

**Your PC, Anywhere.**

## 프로젝트 소개

Mote는 Mac에서 개인용 Windows PC를 낮은 지연 시간으로 조작할 수 있도록 설계 중인 원격 데스크톱 프로젝트입니다.
현재 저장소에는 설계 문서, 개발 도구와 [Windows 로컬 화면 캡처 진단 도구](apps/windows-host/README.md)가 있습니다.
진단 도구는 주 모니터의 해상도, 픽셀 포맷, FPS와 프레임 수집 시간을 보고합니다.
[Windows 성능 진단](docs/testing/host-performance.md)은 고유 WGC 시각과 인코딩 단계를 구분하며 기존 FPS 제한기와 새 방식을 비교합니다. RTX 3050 Quick 시험에서 QHD 출력은 기존 51.99 FPS에서 기본 보정 58.38 FPS로 늘었습니다.
FHD는 58.13 FPS였고 두 해상도 모두 평균 처리 시간 5 ms를 넘었습니다. 추가 완화 모드는 실기 검증 전입니다.
RTX 3050의 [144 Hz·8 ms Phase 시험](docs/testing/nvenc-latency.md)에서 QHD는 48.14 → 59.91 FPS, FHD는 48.34 → 59.96 FPS로 늘었습니다. 각 31초 측정에서 평균 처리 시간은 각각 8.0082 ms와 6.1764 ms였습니다. Phase는 선택 사항이며 5 ms 목표와 장시간 검증은 남아 있습니다.
NVIDIA GeForce RTX 3050에서 NVENC H.264 인코딩과 QHD 파일 저장 및 VLC 재생을 확인했습니다.
이전 #7 시험에서 목표 60 FPS에 대한 실제 출력은 FHD 46.80 FPS, QHD 48.50 FPS, QHD 파일 저장 시 50.53 FPS였습니다.
세 경우 모두 입력이 60 FPS 미만이었고 GPU 입력 준비부터 출력 수신까지 평균 5 ms 이하 목표도 달성하지 못했습니다.
[Windows 실기 테스트](docs/testing/README.md)에서 QHD 프레임 수신과 Ctrl+C 종료를 확인했으며 원격 세션을 실행할 수 있는 클라이언트와 호스트는 아직 없습니다.

[macOS 시제품](apps/macos/README.md)에서 합성 패턴과 로컬 H.264 파일을 시험할 수 있습니다.
Apple M5에서 합성 H.264와 Windows NVENC QHD 원본의 VideoToolbox 하드웨어 디코딩과 Metal 렌더링을 확인했습니다.
[우선 아키텍처](docs/decisions/0003-videotoolbox.md)는 GPUI로 UI와 입력을 처리하고 별도 Metal 렌더러로 영상을 표시합니다.
[단일 창](docs/decisions/0004-integrated-metal.md) 안에 MTKView를 배치했습니다. [통합 실측](docs/testing/integrated-metal.md)과 GPUI 직접 출력 및 독립 창을 비교할 수 있습니다.
기존 [MTKView 30분 시험 두 건](docs/testing/videotoolbox.md)에서
각각 평균 약 60 FPS를 제출했지만 합성 영상에서 108.435 ms의 지연이 한 번 발생해 추가 검증이 필요합니다.
네트워크 재생과 원격 제어는 아직 구현하지 않았습니다.

## 주요 기능

다음 원격 기능은 모두 구현할 예정입니다.

- Mac의 네이티브 앱 창에서 Windows 바탕 화면 보기
- NVIDIA NVENC와 WebRTC를 이용한 H.264 영상 스트리밍
- 호스트가 허용한 경우에만 키보드와 포인터 입력 전송

## 시스템 아키텍처

Windows 호스트가 화면을 캡처해 NVENC로 인코딩하고, macOS 클라이언트가 영상을 디코딩해 표시하는 구조입니다.
호스트가 허용한 입력은 별도의 WebRTC 데이터 채널을 통해 호스트로 전송할 계획입니다.
자세한 흐름은 [세션 설계](docs/architecture/README.md)에서 확인할 수 있습니다.

## 기술 스택

| 구성 요소 | 사용 또는 도입 예정 기술 |
| --- | --- |
| macOS 클라이언트 | Rust, GPUI 0.3.0, VideoToolbox, Metal, MTKView |
| Windows 호스트 | Rust, Windows Graphics Capture, D3D11 |
| 영상 | NVIDIA NVENC 기반 H.264 |
| 전송 | WebRTC |

## 프로젝트 구조

| 경로 | 역할 |
| --- | --- |
| [apps/macos](apps/macos/README.md) | 클라이언트 UI, 영상 재생 및 로컬 입력 |
| [apps/windows-host](apps/windows-host/README.md) | 화면 캡처, 인코딩 및 호스트 권한 관리 |
| [crates/mote-core](crates/mote-core/README.md) | 플랫폼에 독립적인 Rust 세션 규칙 |
| [crates/mote-protocol](crates/mote-protocol/README.md) | Rust 메시지 타입과 유효성 검사 |
| [protocols](protocols/README.md) | 언어에 독립적인 통신 규격과 테스트 데이터 |
| [docs/architecture](docs/architecture/README.md) | 구성 요소와 데이터 흐름 |
| [docs/decisions](docs/decisions/README.md) | 아키텍처 의사결정 기록 |
| [docs/development](docs/development/README.md) | 로컬 개발 환경 설정 |
| [docs/security](docs/security/README.md) | 위협 분석과 전송 보안 대책 |
| [docs/testing](docs/testing/README.md) | 검증 및 성능 측정 계획 |
| [scripts](scripts/check.py) | 저장소 검사 |
| [.github/ISSUE_TEMPLATE](.github/ISSUE_TEMPLATE) | Issue 작성 양식 8종 |
| [.github/workflows](.github/workflows/ci.yml) | 플랫폼별 CI |

## 개발 환경 설정

저장소를 복제한 뒤 [로컬 검증 안내](docs/development/README.md)에 따라 환경을 설정하세요.
모든 작업은 관련 Issue를 먼저 등록한 뒤 시작합니다.

## 요구 사항

저장소 검사에는 Git, Python 3.10 이상과 PyYAML이 필요합니다. 주 개발 장비는 MacBook Pro M5입니다.
시제품은 Apple Silicon Mac에서 최신 안정 Rust와 Xcode 개발 도구로 `cargo run --locked --release -p mote-client`를 실행합니다. 진단 도구 빌드에는 Rust가 필요하며 인코딩에는 Windows x64, H.264 NVENC 지원 NVIDIA GPU와 531.61 이상 드라이버가 필요합니다.
캡처 전용 모드는 Windows 10 1903 이상에서 D3D11을 사용하며 NVENC가 필요 없습니다. 최종 제품의 최소 지원 OS 버전은 미정입니다.

## 개발 로드맵

1. 기기 페어링, 권한, 버전별 세션 규격을 정의합니다.
2. WGC 프레임 공급과 FPS 제한을 분석하고 GPU 처리 시간을 줄여 FHD·QHD 지속 60 FPS를 목표로 합니다. 30 FPS 설정과 장시간 안정성을 검증하고 자동화 테스트를 확장합니다.
3. 보기 전용 시제품에서 통합 Metal 뷰에 수신 영상을 연결하고 색 재현과 캡처부터 표시까지의 지연 시간을 측정합니다.
4. 입력 제어 권한을 부여하고 회수하는 기능을 추가한 뒤 연결 중단 시 복구 동작을 검증합니다.

## 보안

진단 정보를 공유하기 전에 [제보 정책](SECURITY.md)과 [보안 설계안](docs/security/README.md)을 확인하세요.

## 기여하기

문서, 주석, Issue, PR, 커밋 설명과 개발 논의는 한국어로 작성합니다.
식별자, 파일명, 디렉터리명과 API 필드명은 영어로 작성합니다. 기술 용어는 영어로 표기해도 됩니다.
루트 README 두 언어판은 함께 갱신하며 나머지 문서는 한국어로 작성합니다.

[Issue 작성 및 리뷰 절차](CONTRIBUTING.md)와 [행동 강령](CODE_OF_CONDUCT.md)을 따라 주세요.

## 라이선스

아직 라이선스를 결정하지 않았습니다. MIT 라이선스를 검토하고 있습니다.
