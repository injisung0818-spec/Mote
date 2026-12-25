# 로컬 개발 환경과 검사

Git과 Python 3.10 이상을 준비합니다. macOS에서는 다음 명령으로 저장소를 복제하고 검사를 실행합니다.

```sh
git clone https://github.com/injisung0818-spec/Mote.git
cd Mote
python3 -m venv .venv
source .venv/bin/activate
python -m pip install PyYAML==6.0.3
python scripts/check.py
```

Windows에서는 저장소 복제 후 해당 디렉터리에서 `py -3 -m venv .venv`로 가상 환경을 만듭니다.
마지막 두 명령의 `python`을 `.venv\Scripts\python.exe`로 바꾸면 가상 환경을 따로 활성화할 필요가 없습니다.

새 파일은 Git이 검사 대상으로 인식하도록 먼저 스테이징합니다. 커밋 전에 `git diff --cached --check`를 실행하고
`git diff --cached`로 변경 내용을 검토합니다. 로컬 설정은 Git이 무시하는 `*.local.*` 파일에 저장합니다.
향후 플랫폼별 검사는 [테스트 계획](../testing/README.md)을 참고하세요.

## Windows 캡처 도구 개발

루트 Cargo 워크스페이스에는 `apps/windows-host`와 `apps/macos`가 포함됩니다. Rust 2024 에디션을 지원하는 최신 안정 Rust와 rustfmt, Clippy를 준비합니다.
Windows x64에서는 Visual Studio Build Tools의 C++ 데스크톱 개발 도구와 Windows SDK를 설치합니다.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

macOS에서는 다음 명령으로 Windows API 바인딩과 플랫폼별 코드를 검사할 수 있습니다. MSVC 링크와 실제 캡처는 수행하지 않습니다.

```sh
rustup target add x86_64-pc-windows-msvc
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
```

Windows x64에서 저장소 루트를 열고 다음 명령을 실행합니다.

```powershell
cargo build --locked --release -p mote-capture
.\target\release\mote-capture.exe --primary 30
```

직접 빌드하지 않는 경우 해당 커밋의 GitHub Actions 실행에서 `mote-capture-windows-x64` 압축 파일을 받아 풉니다.
본인이 검토한 커밋의 결과물인지 확인하세요. CI에서 실행 파일은 14일간 보관합니다.

## NVENC 개발 환경

Windows x64 빌드는 Cargo.lock에 고정한 `rusty_nvenc` 0.7.1을 사용합니다. 빌드에 NVIDIA SDK 설치나 GPU가 필요하지 않습니다.
인코딩 실행 시에만 NVIDIA 어댑터와 API 12.1 호환 드라이버를 확인합니다.
실기 장비에서 프로그램이 인식한 GPU는 NVIDIA GeForce RTX 3050입니다. 사용한 NVENC API는 12.1이고 드라이버의 지원 상한은 13.0이었습니다. 재측정 시 두 값을 구분해 기록하세요. 다른 운영체제에서는 공통 설정과 비트스트림 테스트만 가능합니다.

PR 전 실기 테스트를 위해 `feature/*-nvenc-h264` 푸시도 기존 두 플랫폼 검사를 실행합니다.
Windows CI는 드라이버 부재 오류를 별도 이름의 존재하지 않는 DLL로 검증하고, H.264 설정 조합을 검사합니다.
릴리스 파일을 공유할 때는 `apps/windows-host/third-party` 고지 폴더도 함께 제공하세요.
[CLI 옵션](../../apps/windows-host/README.md)과 [실기 절차](../testing/README.md)를 참고하세요.

## macOS 클라이언트 실험

[실행 안내](../../apps/macos/README.md)와 [측정 절차](../testing/gpui.md)를 따릅니다.
GPUI는 최소 Rust 버전을 보장하지 않고 최신 stable을 추적합니다. Apple Silicon에서 Rust 1.100.1로 검증했습니다.
이 대상의 Cargo 메타데이터 중 가장 높은 명시 요구 버전은 1.89.0이며 전체 빌드의 최소 버전은 검증하지 않았습니다.

창 백엔드는 gpui_platform을 사용합니다. 기본 기능을 끄면 macOS에서 글자가 보이지 않으므로 [font-kit](https://github.com/zed-industries/gpui/blob/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_platform_macos/src/platform.rs#L223)을 명시합니다. 별도 오프라인 Metal 컴파일러가 없는 환경을 고려해 runtime_shaders를 켰습니다.
objc2의 Core Video·Core Foundation 바인딩으로 버퍼를 관리하며 일반 이미지 비교에는 GPUI와 같은 image 버전을 씁니다.
클라이언트 의존성은 macOS 대상으로 한정합니다. Cargo.lock 변경 시 다음 명령으로 Windows 의존성 분리를 재확인합니다.

```sh
cargo tree --locked -p mote-client --target x86_64-pc-windows-msvc
cargo build --locked --release -p mote-client
```

macOS CI는 ARM64 빌드까지 검사합니다. 실제 창과 GPU에 필요한 검증은 로컬에서 따로 실행합니다.
