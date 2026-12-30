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

## VideoToolbox 실기 검사

최신 macOS SDK와 Clang을 준비합니다. 제품 실행에는 FFmpeg가 필요하지 않습니다.
로컬 합성 파일 생성과 색 검증에는 libx264를 포함한 FFmpeg와 Python 3을 사용합니다.
아래 명령은 저장소 루트에서 실행합니다.

```sh
cargo build --locked --release -p mote-client
bash scripts/generate-h264.sh
cargo test --locked --release -p mote-client -- --include-ignored --test-threads=1
python3 scripts/check-video-colors.py
MOTE_UI_TEST=1 MOTE_FPS=60 MOTE_H264=local/vt/1920-tv.h264 target/release/mote-client
MOTE_DECODE=local/vt/2560-tv.h264 target/release/mote-client
```

- `generate-h264.sh`는 testsrc2에 여덟 가지 색을 추가한 후 BT.709로 변환합니다. FHD와 QHD에서 각각 제한 범위(tv)와 전체 범위(pc)의
  120프레임 영상을 만듭니다. 프레임당 슬라이스 4개, AUD 없음, GOP 60, B 프레임 없음, IDR마다 SPS/PPS 반복을 사용합니다.
  기존 파일은 덮어쓰지 않습니다. 인코더 버전이 달라지면 바이트와 측정값도 달라질 수 있습니다.
- 입력은 자체 생성한 색상 및 움직임 패턴이며 외부 영상과 오디오를 사용하지 않습니다. 생성 스크립트만 저장소에서 관리하고 영상과 FFmpeg 바이너리는 배포하지 않습니다.
  별도 배포 시 [FFmpeg 라이선스](https://ffmpeg.org/legal.html), 사용한 외부 코덱 구성과 해당 지역의 H.264 배포 조건을 검토합니다.
  실제 화면 파일은 `local/`에만 보관합니다. 로그, 화면, 경로를 외부에 공유하지 않습니다.
- `MOTE_DECODE`는 대기 없는 순차 처리량 검사입니다. `MOTE_H264`는 환경 변수 `MOTE_FPS`를 30 또는 60으로 명시합니다.
  앱에서 직접 여는 경우 툴바의 FPS를 사용합니다. `MOTE_VIDEO_RANGE=1`은 디코딩 전용 검사와 MTK 경로에서 420v를 요청합니다.
- `MOTE_UI_TEST`는 위 120프레임 합성 파일을 대상으로 GPUI 이벤트 루프에서 뷰 그리기와 제어 로직을 호출합니다. 시스템 파일 선택 창은 직접 확인합니다.
  `MOTE_BARS`는 색 검사 스크립트가 사용합니다. 두 변수 모두 평상시에는 설정하지 않습니다.
- macOS CI는 네이티브 브리지 빌드와 일반 테스트까지 수행합니다. 하드웨어와 로컬 합성 파일이 필요한 두 테스트는 위 명령으로 실기에서 실행합니다.
  Windows 빌드에는 Apple 프레임워크가 필요하지 않습니다.

### 측정 재현

```sh
for width in 1920 2560; do
  for fps in 30 60; do
    for mode in gpui-metal mtk-metal mtk gpui; do
      name="local/vt/$width-$fps-$mode"
      bash scripts/measure-video.sh "local/vt/$width-tv.h264" "$fps" 31 "$mode" >"$name.log" 2>"$name.samples"
    done
    name="local/vt/$width-$fps-video"
    MOTE_VIDEO_RANGE=1 bash scripts/measure-video.sh "local/vt/$width-tv.h264" "$fps" 31 mtk-metal >"$name.log" 2>"$name.samples"
  done
done
python3 scripts/summarize-video.py local/vt/*-metal.log
python3 scripts/summarize-video.py local/vt/*-gpui.log
python3 scripts/summarize-video.py local/vt/*-mtk.log local/vt/*-video.log
caffeinate -i bash scripts/measure-video.sh local/vt/2560-tv.h264 60 1801 gpui-metal >local/vt/steady.log 2>local/vt/steady.samples
python3 scripts/summarize-video.py local/vt/steady.log
```

`gpui-metal`과 `mtk-metal`은 원본 해상도의 화면 밖 텍스처를, `mtk`는 MTKView 창을 사용합니다.
세 경로는 GPU 완료 후 다음 장을 제출합니다. 별도 `gpui` 모드는 일반 GPUI 창의 제출 및 다음 갱신 콜백만 세므로 로그 이름 끝을 `-gpui.log`로 지정하면 요약 스크립트에서 GPU 완료와 구분합니다.
창을 노출한 채 실행하고 표시 갱신 중단 경고가 있으면 결과를 제외합니다.

### Windows 원본 재검증

```sh
wc -c local/capture.h264
ffprobe -v error -select_streams v:0 -count_frames -show_entries stream=width,height,nb_read_frames,color_space,color_range,color_transfer,color_primaries local/capture.h264
MOTE_DECODE=local/capture.h264 target/release/mote-client
MOTE_VIDEO_RANGE=1 MOTE_DECODE=local/capture.h264 target/release/mote-client
MOTE_COMPARE=local/capture.h264 target/release/mote-client
for mode in gpui mtk gpui-metal mtk-metal; do
  bash scripts/measure-video.sh local/capture.h264 60 31 "$mode" >"local/nvenc-$mode.log" 2>"local/nvenc-$mode.samples"
done
```

원본은 37,466,893바이트와 1,516개 AU, QHD를 대조합니다. 30 FPS도 같은 절차로 별도 측정하고 서로 다른 파일명으로 저장합니다.
실제 화면을 담은 원본을 합성 색상 파일 대신 사용하지 않습니다. 원본의 녹화 시각과 프레임 간격은 복원할 수 없습니다.

### PR #13 장시간 진단 재현

ARM64 release 빌드와 위 합성 파일을 준비합니다. AC 전원에서 창이 가려지지 않도록 하고 약 91분간 Mac을 사용하지 않습니다.
실제 녹화가 화면에 표시되므로 주변 공개에 주의합니다. 아래 명령은 로컬 전용 새 폴더에 기록합니다.

```sh
cargo build --locked --release -p mote-client
caffeinate -di bash scripts/stability-video.sh local/capture.h264 local/vt/2560-tv.h264 local/run12
python3 scripts/summarize-video.py local/run12/*.log
for file in local/run12/*.log; do
  python3 scripts/analyze-stability.py "$file"
done
```

[실행 스크립트](../../scripts/stability-video.sh)는 MOTE_TRACE를 켜고 5초 준비 후 각 1,801초 동안 실행합니다.
MOTE_DURATION으로 짧게 점검할 수 있으나 30분 결과로 사용하지 않습니다. 표준 출력에는 단조 시계로 계산한 ns 구간과
프레임 번호, AU 위치, 세션 번호, 준비 여부, 직전 슬롯 상태, 전달 직후 Unix 시간이 남습니다.
표준 오류에는 같은 번호와 Core Animation 호스트 시계(초)로 센 VT, METAL, GPU, DISPLAY 이벤트가 기록됩니다.
파일 하나당 한 번 실행하고 서로 다른 세션이나 프로세스의 로그를 합치지 않습니다.

[분석 스크립트](../../scripts/analyze-stability.py)는 메모리에 전체 기록을 읽고 상위 꼬리 지연과 임계값 초과 횟수를 계산합니다.
정상 종료, 하드웨어 확인과 제출 수 일치 여부는 기존 요약 스크립트로 함께 검증합니다. 잠금은 .lock의 두 번째 열(1이면 잠김),
가시성은 .log의 VISIBLE 마지막 열(1이면 보임)을 확인합니다. 제출이 끊기면 가시성 표본도 중단됩니다.
.vm에는 vmmap과 heap의 대상 프로세스 스냅샷 요약만 남깁니다. 직접 검사와 스냅샷 검사 모두 측정에 영향을 줄 수 있습니다.
실행 중 메모리 덤프나 영상, Instruments 원본 추적 파일을 공개 저장소에 올리지 않습니다.

실제 창 자동 검사에는 다른 앱이 가리지 않는 환경이 필요합니다. 이 명령은 로컬 재생 중 창 크기, 전체 화면, 최소화와 복원,
30·60 FPS 재시작과 정지 상태를 확인합니다. 일반 MOTE_UI_TEST의 짧은 합성 파일 EOF 검사와 별도로 실행합니다.

```sh
MOTE_UI_TEST=1 MOTE_WINDOW_TEST=1 MOTE_H264=local/capture.h264 MOTE_FPS=60 target/release/mote-client
```

파일 선택과 종횡비는 직접 확인합니다. 앱의 **파일 열기**를 눌러 취소한 뒤 다시 열고 신뢰하는 Annex B 원본을 선택합니다.
재생 중 창을 세로로 늘리거나 전체 화면으로 전환합니다. 영상이 16:9로 중앙 정렬되고 원형 요소가 늘어나지 않는지,
검은 여백과 화면 가장자리, 최소화 후 복원 시 최신 장면 및 포커스가 정상인지 확인합니다.
다른 창으로 1분간 완전히 가린 뒤 복귀하여 제출률과 누락 수 변화를 기록합니다. 화면이나 경로는 공유하지 않습니다.

### 창 가시성 및 메모리 예산 재검사

실제 창 전환을 제어하므로 시험 중 해당 Mac의 창을 조작하지 않습니다. 원본을 포함한 두 장시간 시험에서는 첫 창에 개인 영상이 표시됩니다.
아래 명령은 저장소 루트에서 실행합니다. 결과 폴더는 매번 새 이름을 사용합니다.

```sh
cargo build --locked --release -p mote-client
MOTE_SUITE=visibility caffeinate -di bash scripts/stability-video.sh local/vt/2560-tv.h264 local/vt/2560-tv.h264 local/windows-test
python3 scripts/visibility-report.py local/windows-test/V-gpui.log
python3 scripts/visibility-report.py local/windows-test/V-mtk.log

MOTE_TRACE=1 MOTE_OCCLUSION_TEST=hold MOTE_H264=local/vt/2560-tv.h264 MOTE_FPS=60 MOTE_RENDERER=gpui MOTE_SECONDS=76 target/release/mote-client >local/hold-gpui.log 2>local/hold-gpui.trace

MOTE_SUITE=metal caffeinate -di bash scripts/stability-video.sh local/capture.h264 local/vt/2560-tv.h264 local/metal-test
python3 scripts/summarize-video.py local/metal-test/*.log
for file in local/metal-test/*.log; do
  python3 scripts/analyze-stability.py "$file"
done
```

[창 상태 분석](../../scripts/visibility-report.py)은 STEP 기준 첫 1.5초 전환을 분리하며 전체 합계에는 포함합니다.
STATE는 첫 측정 제출 때 타이머를 등록한 뒤 수집합니다. DRAW는 그리기 콜백, DELIVER는 제출 반환 직후 시각입니다.
MEM은 GPU 완료 후 반납 직전의 번호, 호스트 시각, 장치 할당량, 디코더 버퍼 크기, Y와 CbCr 텍스처 할당량,
출력 타깃 할당량 순이며 크기는 바이트입니다. 같은 IOSurface를 가리키는 수치를 합산하지 않습니다.
CALL은 프레임 번호, 콜백 종료 직전 시각, 대기 구간 작업자 CPU ns, 같은 스레드 여부, 동기 대조 여부 순입니다.
동기 대조는 MOTE_TRACE=1과 MOTE_SYNC_TEST=1을 함께 설정합니다. 실제 재생은 두 변수를 해제합니다.

## 단일 창 회귀 검사

기본 파일 출력은 integrated입니다. GPUI 직접 비교에는 MOTE_RENDERER=gpui를 명시합니다.
테스트 중 화면을 잠그지 말고 실제 영상은 신뢰할 수 있는 로컬 환경에서만 재생합니다.
각 실행은 존재하지 않는 local 하위 경로를 지정합니다. 120 AU 합성 파일 준비 방법은 위 절차를 따릅니다.

```sh
cargo build --locked --release -p mote-client
MOTE_UI_TEST=1 MOTE_H264=local/vt/1920-tv.h264 MOTE_SWITCH_FILE=local/vt/2560-tv.h264 MOTE_FPS=60 target/release/mote-client
MOTE_UI_TEST=1 MOTE_WINDOW_TEST=1 MOTE_H264=local/vt/1920-tv.h264 MOTE_FPS=60 target/release/mote-client
MOTE_SUITE=matrix caffeinate -di bash scripts/stability-video.sh local/capture.h264 local/vt/1920-tv.h264 local/matrix
MOTE_SUITE=integrated-visibility caffeinate -di bash scripts/stability-video.sh local/capture.h264 local/vt/2560-tv.h264 local/visibility
MOTE_SUITE=integrated caffeinate -di bash scripts/stability-video.sh local/capture.h264 local/vt/2560-tv.h264 local/long
python3 scripts/analyze-stability.py local/long/A-integrated.log
python3 scripts/visibility-report.py local/visibility/V-integrated.log
```

matrix는 각 31초, integrated는 1,801초이며 준비 5초를 제외합니다. 가시성 시험은 합성 영상만 쓰며
시험용 가림 창을 만들어 포커스, Space, 전체 화면과 최소화를 변경합니다. 결과 해석은
[통합 측정 문서](../testing/integrated-metal.md)를 따릅니다.

## Windows 호스트 벤치마크

Windows x64에서 `cargo build --locked --release -p mote-capture` 후 아래 두 도구를 실행 파일 옆으로 복사합니다.
CI Artifact에는 두 도구가 들어 있습니다. 계획 확인 모드는 캡처하지 않습니다.

```powershell
Copy-Item scripts/host-benchmark.ps1,scripts/host-pattern.html target/release/
.\target\release\host-benchmark.ps1 -Suite Quick -PlanOnly
```

[단기 진단 및 로그 해석](../testing/host-performance.md)을 먼저 읽습니다. 결과 폴더와 개인 영상은 Git에 추가하지 않습니다.
