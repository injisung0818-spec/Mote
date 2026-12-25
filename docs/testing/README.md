# 검증 계획

macOS와 Windows CI에서 Markdown 경로, 텍스트 형식, Issue 양식, 설정, Rust 포맷, Clippy와 단위 테스트를 검사합니다.
Windows에서는 추가로 릴리스 실행 파일을 빌드합니다. CI에서는 화면을 캡처하지 않습니다.
워크플로 변경 시 로컬에서 `actionlint`도 실행합니다.

## Windows 캡처 실기 테스트

1. [빌드 또는 다운로드](../development/README.md)한 실행 파일이 있는 폴더에서 PowerShell을 엽니다.
   `winver`로 버전을 확인하고 주 모니터 해상도, 주사율, GPU 드라이버 버전과 HDR 여부를 기록합니다.
2. 개인정보가 없는 SDR 주 모니터에 로컬 테스트 애니메이션을 재생합니다. 아래 명령으로 60초간 측정합니다.
   CPU는 전체 논리 프로세서 기준 프로세스 평균이며 메모리는 약 0.5초마다 관측한 최대 작업 집합입니다. GPU 메모리는 포함하지 않습니다.

```powershell
$timer = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath .\mote-capture.exe -ArgumentList '--primary','60' -NoNewWindow -PassThru
$peak = 0
$cpu = 0
$sampleTime = 0
while (-not $p.WaitForExit(500)) {
    $p.Refresh()
    if ($p.HasExited) { break }
    $peak = [Math]::Max([long]$peak, $p.WorkingSet64)
    $cpu = $p.TotalProcessorTime.TotalSeconds
    $sampleTime = $timer.Elapsed.TotalSeconds
}
$p.WaitForExit()
if ($sampleTime -gt 0) {
    'CPU {0:N2}% | RAM {1:N1} MiB' -f (100 * $cpu / $sampleTime / [Environment]::ProcessorCount), ($peak / 1MB)
}
"ExitCode $($p.ExitCode)"
$p.Dispose()
```

3. 종료 코드 0, 예상 해상도, BGRA8_UNORM, 양수인 프레임 수와 FPS를 확인합니다. 동일 조건에서 세 번 반복하고 정지 화면과 비교합니다.
   평균 FPS는 유효 프레임 수를 세션 경과 시간으로 나눈 값입니다. 정지 화면에서는 프레임 공급 빈도가 다를 수 있습니다.
   수집 시간은 `TryGetNextFrame` 호출 직전부터 텍스처 정보 검증까지입니다. 대기, 소비자 실행, 인코딩과 전송 시간은 제외합니다.
4. `.\mote-capture.exe --primary 120` 실행 중 해상도를 바꿔 새 크기가 출력되는지 확인합니다. 원래 설정으로 복원합니다.
   여러 모니터가 있다면 주 모니터를 변경하거나 캡처 대상을 분리한 뒤 오류 종료와 자동 전환 방지를 확인합니다.
5. 유효 프레임을 받은 후 Ctrl+C로 중지하고 재실행합니다. 인자 없이 실행하면 코드 2로 종료되어야 합니다.
   캡처가 정책상 제한된 환경에서는 오류 메시지와 코드 1을 확인합니다. 보안 정책은 변경하지 않습니다.
6. `--primary 600`으로 장시간 실행해 작업 관리자에서 작업 집합, 핸들 수와 GPU 메모리의 지속 증가 여부를 확인합니다.
   종료 후 프로세스와 캡처 표시가 사라지는지, 재실행이 가능한지 확인합니다. 오류는 민감정보를 지우고 기록합니다.

### WGC 실기 기록

[Issue #5의 사용자 측정](https://github.com/injisung0818-spec/Mote/issues/5#issuecomment-8067124335)은
10세대 Core i5, RTX 3060, RAM 16GB에서 진행했습니다. Windows 버전, 주사율과 드라이버 버전은 기록되지 않았습니다.

| 항목 | 1차 | 2차 |
| --- | --- | --- |
| 해상도 | 2560×1440 | 2560×1440 |
| 포맷 | BGRA8_UNORM (DXGI 87) | BGRA8_UNORM (DXGI 87) |
| 경과 시간 | 30.010초 | 10.505초 |
| 프레임 수 | 933 | 203 |
| 평균 FPS | 31.09 | 19.32 |
| 평균 수집 시간 | 0.004 ms | 0.004 ms |
| 최대 수집 시간 | 0.013 ms | 0.013 ms |
| 종료 코드 | 미확인 | 사용자 Ctrl+C 종료, 0 |

두 차례의 짧은 실행에서 기본 캡처와 Rust 수신, QHD 크기와 포맷, FPS 측정 및 수동 종료를 확인했습니다.
FPS 차이의 원인은 확인하지 못했습니다. 수집 시간은 전체 화면 캡처 지연이나 인코딩 지연을 나타내지 않습니다.
지속 60 FPS, CPU·GPU 부하, RAM·GPU 메모리 사용량, 장시간 안정성, 해상도 변경, 리소스 누수와 전체 처리 지연은 미검증입니다.

## 향후 통합 테스트

macOS 앱이 생기면 Xcode 빌드와 XCTest를 추가합니다. 두 플랫폼에서 같은 프로토콜 테스트 데이터를 사용합니다.
잘못된 인증서, 지문 바꿔치기, 만료된 초대, 보기 전용 세션의 입력 거부와 키를 누른 상태에서의 연결 중단을 검증합니다.

NVENC를 지원하는 전용 Windows 장비와 가상 화면으로 해상도, 프레임률, 코덱 설정, 패킷 손실과 네트워크 지연을 기록합니다.
동기화된 시계나 외부 카메라로 캡처부터 화면 표시까지의 지연 시간 중앙값과 95백분위수(p95)를 구합니다.
누락된 프레임 수와 표본 수도 함께 보고합니다. 성능 저하 판정 기준은 기준 성능을 측정한 뒤 정합니다.
