[CmdletBinding()]
param(
    [ValidateSet('Quick','Matrix','LongFhd','LongQhd','File','Overhead','Probe','Refresh','TuneQhd','TuneFhd')]
    [string]$Suite = 'Quick',
    [ValidateSet('Static','Pattern','Development','Motion')]
    [string]$Scene = 'Pattern',
    [ValidateRange(1,3)][int]$Repeat = 1,
    [switch]$PlanOnly,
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
if ($Suite -notin 'Refresh','LongQhd','LongFhd' -and ($ExpectedHz -or $Phase -or $PSBoundParameters.ContainsKey('Interval'))) {
    throw 'ExpectedHz, Interval, Phase는 Refresh와 LongQhd, LongFhd 시험에서만 지원합니다.'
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

$exe = Join-Path $PSScriptRoot 'mote-capture.exe'
$folder = Join-Path $PSScriptRoot ("results-{0}-{1}-{2}" -f $Scene,$Suite,(Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
if (!$PlanOnly) {
    if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'mote-capture.exe 파일이 필요합니다.' }
    New-Item -ItemType Directory -Path $folder | Out-Null
    Write-Host "결과 폴더 $folder"
    $displays = @(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue |
        Select-Object Name,DriverVersion,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate)
    $displays | Export-Csv (Join-Path $folder 'display.csv') -Encoding UTF8 -NoTypeInformation
    if ($ExpectedHz) {
        $ExpectedHz | Set-Content (Join-Path $folder 'expected-hz.txt')
        Assert-MoteRefreshRate $displays $ExpectedHz
    }
    if ($Suite -eq 'Refresh') {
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
        $filter = "Name LIKE 'pid_$($Process.Id)_%'"
        $engines = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Filter $filter -ErrorAction SilentlyContinue
        $memory = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter $filter -ErrorAction SilentlyContinue
        $dedicated = if ($memory) { [math]::Round(($memory | Measure-Object DedicatedUsage -Sum).Sum / 1MB,2) }
        [pscustomobject]@{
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
    Write-Host "$tag mote-capture.exe $flags"
    if ($PlanOnly) { return }
    $prefix = Join-Path $folder $tag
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
        { $_ -in 'TuneQhd','TuneFhd' } {
            $size = if ($Suite -eq 'TuneQhd') { $qhd } else { $fhd }
            foreach ($format in 'bgra','nv12') {
                foreach ($preset in 'p3','p2','p1') {
                    Invoke-MoteCase "$format-$preset" "$size --fps 60 --input $format --preset $preset"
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
if ($Suite -eq 'Refresh' -and !$PlanOnly) {
    Write-Host 'Chrome에서 S를 눌러 저장한 mote-refresh.csv를 이번 결과 폴더에 넣으세요.'
}
