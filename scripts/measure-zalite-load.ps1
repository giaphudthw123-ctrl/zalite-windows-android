# Read an existing process only. Do not launch, activate, close or change its settings.
[CmdletBinding(DefaultParameterSetName='Live')]
param(
    [Parameter(Mandatory,ParameterSetName='Live')][int]$ProcessId,
    [Parameter(Mandatory,ParameterSetName='Live')][ValidateSet('OBS','R0','R1','R2','R3','R4','R5')][string]$Scenario,
    [ValidateRange(5,3600)][int]$Seconds = 120,
    [string]$OutputDirectory = 'target/zalite-load',
    [Parameter(Mandatory,ParameterSetName='Test')][switch]$SelfTest
)
$ErrorActionPreference = 'Stop'

function Get-LoadDistribution($Values) {
    $ordered = @($Values | Where-Object { $null -ne $_ } | Sort-Object { [double]$_ })
    if (!$ordered.Count) { return $null }
    return [ordered]@{
        samples = $ordered.Count
        p95 = $ordered[[int][math]::Ceiling(0.95 * $ordered.Count) - 1]
        peak = $ordered[-1]
        last = @($Values | Where-Object { $null -ne $_ })[-1]
    }
}

function Get-LoadDuration($Rows, $Column, $Threshold) {
    $total = $run = $longest = 0.0
    foreach ($sample in $Rows) {
        if ($null -ne $sample.$Column -and $sample.$Column -ge $Threshold) {
            $run += $sample.interval_s
            $total += $sample.interval_s
            $longest = [math]::Max($run, $longest)
        } else { $run = 0.0 }
    }
    return [ordered]@{ seconds = $total; longest_s = $longest }
}

function Get-LoadSummary($Samples, $LogicalCpus, $RamMiB) {
    $anchor = $Samples[0]
    $windows = @(
        foreach ($sample in $Samples) {
            $dt = ($sample.elapsed_ms - $anchor.elapsed_ms) / 1000.0
            if ($dt -lt 1) { continue }
            [pscustomobject]@{
                interval_s = $dt
                cpu_pct = if ($dt -le 1.5) { 100 * ($sample.cpu_s - $anchor.cpu_s) / ($LogicalCpus * $dt) }
                ws_pct = if ($dt -le 1.5) { 100 * $sample.ws_mib / $RamMiB }
                pws_pct = if ($dt -le 1.5 -and $null -ne $sample.pws_mib) { 100 * $sample.pws_mib / $RamMiB }
            }
            $anchor = $sample
        }
    )
    return [ordered]@{
        logical_cpus = $LogicalCpus
        ram_mib = $RamMiB
        elapsed_s = $Samples[-1].elapsed_ms / 1000.0
        ws_mib = Get-LoadDistribution $Samples.ws_mib
        pws_mib = Get-LoadDistribution $Samples.pws_mib
        pb_mib = Get-LoadDistribution $Samples.pb_mib
        cpu_1s_pct = Get-LoadDistribution $windows.cpu_pct
        missing_windows = @($windows | Where-Object { $null -eq $_.cpu_pct }).Count
        cpu_ge_9 = Get-LoadDuration $windows cpu_pct 9
        cpu_ge_12 = Get-LoadDuration $windows cpu_pct 12
        ws_ge_3 = Get-LoadDuration $windows ws_pct 3
        ws_ge_6 = Get-LoadDuration $windows ws_pct 6
        pws_ge_3 = Get-LoadDuration $windows pws_pct 3
        pws_ge_6 = Get-LoadDuration $windows pws_pct 6
    }
}

if ($SelfTest) {
    $fixture = @(0,1,2,3,5 | ForEach-Object {
        [pscustomobject]@{
            elapsed_ms = 1000 * $_
            cpu_s = @(0, 1, 2.5, 3, 4, 5)[$_]
            ws_mib = 500
            pb_mib = 700
            pws_mib = if ($_ -ne 2) { 260 }
        }
    })
    $summary = Get-LoadSummary $fixture 10 8000
    if ($summary.cpu_ge_9.longest_s -ne 2 -or $summary.cpu_ge_12.seconds -ne 1 -or
        $summary.cpu_1s_pct.p95 -ne 15 -or $summary.missing_windows -ne 1 -or
        $summary.pws_mib.samples -ne 4 -or $summary.pws_ge_3.seconds -ne 2 -or
        $summary.ws_ge_6.seconds -ne 3) { throw 'Sai kết quả kiểm tra dữ liệu giả.' }
    Write-Output 'Đạt kiểm tra ngưỡng CPU, RAM, P95 và khoảng mất mẫu.'
    return
}

$app = Get-Process -Id $ProcessId
if ($app.ProcessName -notin 'zalite','ctdozlite') { throw 'PID không thuộc ZaLite.' }
$start = $app.StartTime
$hash = (Get-FileHash -LiteralPath $app.Path -Algorithm SHA256).Hash
$ram = (Get-CimInstance Win32_OperatingSystem).TotalVisibleMemorySize / 1024.0
$samples = [System.Collections.Generic.List[object]]::new()
$clock = [Diagnostics.Stopwatch]::StartNew()
$nextPrivate = 0
do {
    $private = $null
    $readPrivate = $clock.ElapsedMilliseconds -ge $nextPrivate
    if ($readPrivate) {
        $processCounter = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$ProcessId" -Property WorkingSetPrivate -ErrorAction SilentlyContinue
        if ($null -ne $processCounter.WorkingSetPrivate) {
            $private = [double]$processCounter.WorkingSetPrivate / 1MB
        }
    }
    $app.Refresh()
    if ($app.HasExited -or $app.StartTime -ne $start) { break }
    $elapsed = $clock.ElapsedMilliseconds
    if ($readPrivate) { $nextPrivate = $elapsed + 1000 }
    $samples.Add([pscustomobject]@{
        unix_ms = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        elapsed_ms = $elapsed
        cpu_s = $app.TotalProcessorTime.TotalSeconds
        ws_mib = $app.WorkingSet64 / 1MB
        pws_mib = $private
        pb_mib = $app.PrivateMemorySize64 / 1MB
    })
    if ($elapsed -ge $Seconds * 1000) { break }
    Start-Sleep -Milliseconds 245
} while ($true)
if ($samples.Count -lt 2) { throw 'Tiến trình đã dừng trước khi có đủ mẫu.' }
$report = Get-LoadSummary $samples.ToArray() ([Environment]::ProcessorCount) $ram
$report.sha256 = $hash
$report.pid = $ProcessId
$report.scenario = $Scenario
$report.start_utc_ms = ([DateTimeOffset]$start).ToUnixTimeMilliseconds()
New-Item -Path $OutputDirectory -ItemType Directory -Force | Out-Null
$file = Join-Path $OutputDirectory "$Scenario-$ProcessId-$($samples[0].unix_ms)"
$samples | Export-Csv -NoTypeInformation -Encoding utf8 -NoClobber -LiteralPath "$file.csv"
$report | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$file.json" -Encoding utf8
Write-Output "$file.json"
