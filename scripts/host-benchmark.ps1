[CmdletBinding()]
param(
    [ValidateSet('Quick','Matrix','LongFhd','LongQhd','File','Overhead','Probe','Refresh','Candidate','TuneQhd','TuneFhd','Verify')]
    [string]$Suite = 'Quick',
    [ValidateSet('Static','Pattern','Development','Motion')]
    [string]$Scene = 'Pattern',
    [ValidateRange(1,3)][int]$Repeat = 1,
    [switch]$PlanOnly,
    [ValidateSet('Qhd','Fhd')][string]$Size = 'Qhd',
    [ValidateSet('p1','p2','p3')][string]$Preset = 'p3',
    [ValidateSet('bgra','nv12')][string]$InputFormat = 'bgra',
    [ValidateSet(30,60)][int]$Fps = 60,
    [ValidateSet(31,600,1800)][int]$Duration = 31,
    [switch]$DirectView,
    [switch]$SaveVideo,
    [switch]$DriverTiming,
    [switch]$NoCounters,
    [switch]$Phase,
    [switch]$IncludeFhd,
    [switch]$NoTrace,
    [ValidateSet(60,120,144)]
    [int]$ExpectedHz,
    [ValidateSet('default','0','8','16')]
    [string]$Interval = 'default'
)
$ErrorActionPreference = 'Stop'
if ($Suite -ne 'Refresh' -and ($IncludeFhd -or $NoTrace)) {
    throw 'IncludeFhd, NoTrace는 Refresh 시험에서만 지원합니다.'
}
if ($Suite -eq 'Verify' -and $Phase) { throw 'Verify는 기본과 Phase를 모두 실행합니다.' }
if ($Suite -ne 'Candidate') {
    foreach ($key in 'Size','Preset','InputFormat','Fps','Duration','DirectView','SaveVideo','DriverTiming') {
        if ($PSBoundParameters.ContainsKey($key)) { throw "$key 옵션은 Candidate에서만 지원합니다." }
    }
}
if ($SaveVideo -and $Duration -ne 31) { throw '파일 저장은 31초 비교 시험에서만 지원합니다.' }
if ($Suite -notin 'Refresh','LongQhd','LongFhd','Candidate','TuneQhd','TuneFhd','Verify' -and ($ExpectedHz -or $Phase -or $PSBoundParameters.ContainsKey('Interval'))) {
    throw 'ExpectedHz, Interval, Phase는 Refresh, Candidate, Verify, TuneQhd, TuneFhd, LongQhd, LongFhd 시험에서만 지원합니다.'
}
function Assert-MoteRefreshRate([object[]]$Displays, [int]$Target) {
    $active = @($Displays | Where-Object { $_.CurrentHorizontalResolution -gt 0 })
    if ($active.Count -ne 1 -or $active[0].CurrentRefreshRate -le 1) {
        throw '활성 어댑터의 주사율을 하나로 확인할 수 없습니다. display.csv와 주 모니터 설정을 확인하세요.'
    }
    $rate = [int]$active[0].CurrentRefreshRate
    # 59.94 Hz 등이 정수로 보고될 수 있다.
    if ([Math]::Abs($rate - $Target) -gt 1) {
        throw "주사율 불일치. 요청 ${Target} Hz, Windows 보고 ${rate} Hz. 설정을 적용한 뒤 다시 실행하세요."
    }
    Write-Host "주사율 확인. 요청 ${Target} Hz, Windows 보고 ${rate} Hz"
}

$binary = if ($DriverTiming) { 'mote-driver-timing.exe' } else { 'mote-capture.exe' }
$exe = Join-Path $PSScriptRoot $binary
$folder = Join-Path $PSScriptRoot ("results-{0}-{1}-{2}" -f $Scene,$Suite,(Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
if (!$PlanOnly) {
    if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw "$binary 파일이 필요합니다." }
    New-Item -ItemType Directory -Path $folder | Out-Null
    Write-Host "결과 폴더 $folder"
    $binary | Set-Content (Join-Path $folder 'binary.txt')
    (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash | Set-Content (Join-Path $folder 'sha256.txt')
    "NoCounters=$NoCounters" | Set-Content (Join-Path $folder 'counters.txt')
    $displays = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
        Select-Object Name,DriverVersion,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate)
    $displays | Export-Csv (Join-Path $folder 'display.csv') -Encoding UTF8 -NoTypeInformation
    if ($ExpectedHz) {
        $ExpectedHz | Set-Content (Join-Path $folder 'expected-hz.txt')
        Assert-MoteRefreshRate $displays $ExpectedHz
    }
    if ($Suite -in 'Refresh','Candidate','TuneQhd','TuneFhd','Verify') {
        Write-Host '8초 안에 주 모니터의 Chrome 패턴으로 복귀하고 F11 전체 화면을 유지하세요.'
        Start-Sleep -Seconds 8
    }
    [Environment]::OSVersion.Version.ToString() | Set-Content (Join-Path $folder 'windows.txt')
}

function Get-EngineUsage($Engines, $Type) {
    $rows = @($Engines | Where-Object { $_.Name -like "*engtype_$Type*" })
    if ($rows.Count) { return ($rows | Measure-Object UtilizationPercentage -Sum).Sum }
}

function Save-Samples($Process, $Path) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $prev = 0.0
    $cpu = 0.0
    while (!$Process.WaitForExit(1000)) {
        $Process.Refresh()
        if ($Process.HasExited) { break }
        $now = $timer.Elapsed.TotalSeconds
        $used = $Process.TotalProcessorTime.TotalSeconds
        # WQL의 밑줄은 단일 문자 와일드카드다. PID 뒤 구분자도 문자 그대로 비교한다.
        $filter = "Name LIKE 'pid[_]$($Process.Id)[_]%'"
        $engines = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Filter $filter -ErrorAction SilentlyContinue
        $memory = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter $filter -ErrorAction SilentlyContinue
        $dedicated = if ($memory) { [math]::Round(($memory | Measure-Object DedicatedUsage -Sum).Sum / 1MB,2) }
        [pscustomobject]@{
            ProcessId = $Process.Id
            UnixMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            Seconds = [math]::Round($now,2)
            CpuOneCorePct = [math]::Round(100*($used-$cpu)/($now-$prev),2)
            WorkingSetMiB = [math]::Round($Process.WorkingSet64/1MB,2)
            PrivateMiB = [math]::Round($Process.PrivateMemorySize64/1MB,2)
            Handles = $Process.HandleCount
            VideoEncodePct = Get-EngineUsage $engines 'VideoEncode'
            CopyPct = Get-EngineUsage $engines 'Copy'
            GraphicsPct = Get-EngineUsage $engines '3D'
            DedicatedMiB = $dedicated
        } | Export-Csv -Path $Path -Append -NoTypeInformation -Encoding UTF8
        $prev = $now
        $cpu = $used
    }
}

function Save-DeviceMemory($Path, $Stage) {
    # 전체 어댑터 합계는 종료 후 회복 여부를 위한 보조 지표다.
    $adapters = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUAdapterMemory -ErrorAction SilentlyContinue)
    $used = if ($adapters.Count) { [math]::Round(($adapters | Measure-Object DedicatedUsage -Sum).Sum / 1MB,2) }
    [pscustomobject]@{
        Stage = $Stage
        UnixMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        AdapterCount = $adapters.Count
        TotalDedicatedMiB = $used
    } | Export-Csv -Path $Path -Append -NoTypeInformation -Encoding UTF8
}

function Invoke-MoteCase([string]$Name, [string]$Options, [int]$Seconds=31, [switch]$Plain, [switch]$Nvidia) {
    $tag = "$trial-$Name"
    $flags = "--primary $Seconds --warmup 5"
    if (!$Plain) { $flags += ' --profile' }
    if ($Nvidia) { $flags += ' --nvidia' }
    if ($Suite -eq 'Refresh') {
        if (!$NoTrace) { $flags += ' --wgc-trace' }
    }
    if ($Interval -ne 'default') { $flags += " --min-update-ms $Interval" }
    if ($Options) {
        $flags += " --encode $Options"
        if ($Phase) { $flags += ' --phase' }
    }
    Write-Host "$tag $binary $flags"
    if ($PlanOnly) { return }
    $prefix = Join-Path $folder $tag
    if (!$NoCounters -and $Suite -in 'Verify','Candidate') {
        try { Save-DeviceMemory "$prefix.device.csv" 'before' }
        catch { Write-Warning '시작 전 장치 메모리 미측정' }
    }
    $flags | Set-Content "$prefix.args.txt"
    [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() | Set-Content "$prefix.start-ms.txt"
    $p = Start-Process -FilePath $exe -ArgumentList $flags -WorkingDirectory $folder -NoNewWindow -PassThru -RedirectStandardOutput "$prefix.log" -RedirectStandardError "$prefix.err"
    try {
        # Windows PowerShell에서도 종료 코드 조회까지 프로세스 핸들을 유지한다.
        $null = $p.Handle
        if (!$NoCounters) {
            try { Save-Samples $p "$prefix.csv" }
            catch { Write-Warning '일부 시스템 표본을 수집하지 못했습니다.' }
        }
    } finally {
        $p.WaitForExit()
        $code = $p.ExitCode
        if ($null -eq $code) { throw "종료 코드 미확인 $tag" }
        $p.Dispose()
    }
    $code | Set-Content "$prefix.exit.txt"
    if (!$NoCounters -and $Suite -in 'Verify','Candidate') {
        try {
            Save-DeviceMemory "$prefix.device.csv" 'exit'
            Start-Sleep -Seconds 5
            Save-DeviceMemory "$prefix.device.csv" 'after5s'
        } catch { Write-Warning '종료 후 장치 메모리 미측정' }
    }
    Get-Content -Encoding UTF8 "$prefix.log" | Where-Object { $_ -notlike 'WGC_TRACE,*' }
    if ($code -ne 0) {
        Get-Content -Encoding UTF8 "$prefix.err"
        throw "$tag 종료 코드 $code"
    }
}
$fhd = '--size 1920x1080 --bitrate 8000'
$qhd = '--size 2560x1440 --bitrate 12000'
for ($trial=1; $trial -le $Repeat; $trial++) {
    switch ($Suite) {
        'Refresh' {
            Invoke-MoteCase "wgc-$Interval" '' -Nvidia
            Invoke-MoteCase "q60-$Interval" "$qhd --fps 60"
            if ($IncludeFhd) { Invoke-MoteCase "f60-$Interval" "$fhd --fps 60" }
        }
        'Probe' {
            Invoke-MoteCase 'wgc-before' ''
            Invoke-MoteCase 'wgc-nvidia' '' -Nvidia
            Invoke-MoteCase 'q60-default' "$qhd --fps 60"
            Invoke-MoteCase 'q60-tolerant' "$qhd --fps 60 --tolerant"
            Invoke-MoteCase 'f60-default' "$fhd --fps 60"
            Invoke-MoteCase 'wgc-after' ''
        }
        'Verify' {
            # 짝수 반복에서는 실행 순서를 뒤집어 첫 실행과 발열 영향을 대조한다.
            $policies = if ($trial % 2) { 'default','phase' } else { 'phase','default' }
            foreach ($resolution in 'Qhd','Fhd') {
                $dimensions = if ($resolution -eq 'Qhd') { $qhd } else { $fhd }
                foreach ($rate in 60,30) {
                    foreach ($policy in $policies) {
                        $opts = "$dimensions --fps $rate --input bgra --preset p3"
                        if ($policy -eq 'phase') { $opts += ' --phase' }
                        Invoke-MoteCase "$resolution-$rate-$policy" $opts
                    }
                }
            }
        }
        'Candidate' {
            $dimensions = if ($Size -eq 'Qhd') { $qhd } else { $fhd }
            $opts = "$dimensions --fps $Fps --input $InputFormat --preset $Preset"
            if ($DirectView) { $opts += ' --direct-view' }
            if ($SaveVideo) { $opts += " --output quality-$trial.h264" }
            Invoke-MoteCase "$Size-$InputFormat-$Preset" $opts $Duration
        }
        { $_ -in 'TuneQhd','TuneFhd' } {
            $dimensions = if ($Suite -eq 'TuneQhd') { $qhd } else { $fhd }
            # 포맷 전환 전후는 같은 프리셋을 사용한다.
            foreach ($format in 'bgra','nv12') {
                $order = if ($format -eq 'bgra') { 'p3','p2','p1' } else { 'p1','p2','p3' }
                foreach ($level in $order) {
                    Invoke-MoteCase "$format-$level" "$dimensions --fps 60 --input $format --preset $level"
                }
            }
        }
        'Quick' {
            Invoke-MoteCase 'wgc' ''
            Invoke-MoteCase 'q60-old' "$qhd --fps 60 --legacy"
            Invoke-MoteCase 'q60' "$qhd --fps 60"
            Invoke-MoteCase 'f60' "$fhd --fps 60"
        }
        'Overhead' {
            Invoke-MoteCase 'plain' "$qhd --fps 60" -Plain
            Invoke-MoteCase 'profile' "$qhd --fps 60"
        }
        'Matrix' {
            foreach ($fps in 30,60) {
                foreach ($format in 'bgra','nv12') {
                    Invoke-MoteCase "f$fps-$format" "$fhd --fps $fps --input $format"
                    Invoke-MoteCase "q$fps-$format" "$qhd --fps $fps --input $format"
                }
            }
            Invoke-MoteCase 'f60-old' "$fhd --fps 60 --legacy"
            Invoke-MoteCase 'f60-direct' "$fhd --fps 60 --direct-view"
            Invoke-MoteCase 'q60-nv12-direct' "$qhd --fps 60 --input nv12 --direct-view"
        }
        'LongFhd' { Invoke-MoteCase 'f60' "$fhd --fps 60" 1800 }
        'LongQhd' { Invoke-MoteCase 'q60' "$qhd --fps 60" 1800 }
        'File' {
            Invoke-MoteCase 'no-file' "$qhd --fps 60"
            Invoke-MoteCase 'file' "$qhd --fps 60 --output capture-optimized-$trial.h264"
        }
    }
}
if ($Suite -in 'Refresh','Candidate','TuneQhd','TuneFhd','Verify' -and !$PlanOnly) {
    Write-Host 'Chrome에서 S를 눌러 저장한 mote-refresh.csv를 이번 결과 폴더에 넣으세요.'
}
