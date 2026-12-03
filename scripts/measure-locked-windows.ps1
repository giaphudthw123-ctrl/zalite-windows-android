param(
    [Parameter(Mandatory)][string]$Executable,
    [ValidateRange(5, 60)][int]$Seconds = 20,
    [switch]$CheckSecondLaunch
)

# Measure only an isolated, configured lock screen with no stored Session.
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$dir = Join-Path ([IO.Path]::GetTempPath()) ('zalite-pin-metrics-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($dir)
$record = @{
    version = 1
    revision = 1
    verifier = @{version = 1; salt = @(1) * 16; digest = @(2) * 32}
    policy = @{idle_seconds = 300; lock_on_blur = $true}
    failures = 0
    retry_until = 0
}
$bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json $record -Compress -Depth 4))
$sealed = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, 'CurrentUser')
$header = [Text.Encoding]::ASCII.GetBytes('ZALITE-DPAPI-1' + [char]0)
[IO.File]::WriteAllBytes((Join-Path $dir 'app-lock.bin'), [byte[]]($header + $sealed))
$info = [Diagnostics.ProcessStartInfo]::new($exe)
$info.UseShellExecute = $false
$info.WorkingDirectory = $dir
foreach ($arg in @('--gui','--data-dir',$dir,'--proxy','http://127.0.0.1:9')) {
    $info.ArgumentList.Add($arg)
}
$process = [Diagnostics.Process]::Start($info)
try {
    $startup = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if ($process.HasExited) { throw 'Ứng dụng thử đã thoát trước khi mở cửa sổ.' }
    } while ($process.MainWindowHandle -eq 0 -and $startup.Elapsed.TotalSeconds -lt 30)
    if ($process.MainWindowHandle -eq 0) { throw 'Chưa thấy cửa sổ trong 30 giây.' }
    Start-Sleep -Seconds 3
    $process.Refresh()
    $initialCpu = $process.TotalProcessorTime.TotalSeconds
    $sample = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds $Seconds
    $process.Refresh()
    if ($process.HasExited) { throw 'Ứng dụng thử đã thoát khi đang đo.' }
    $cpu = $process.TotalProcessorTime.TotalSeconds - $initialCpu
    $sample.Stop()
    $result = [ordered]@{
        elapsedSeconds = $sample.Elapsed.TotalSeconds
        oneCoreCpuPercent = 100 * $cpu / $sample.Elapsed.TotalSeconds
        workingSetBytes = $process.WorkingSet64
        privateBytes = $process.PrivateMemorySize64
        dataBytes = (Get-ChildItem -LiteralPath $dir -File -Recurse | Measure-Object Length -Sum).Sum
        responsive = $process.Responding
        exeBytes = (Get-Item -LiteralPath $exe).Length
        sha256 = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
    }
    if ($CheckSecondLaunch) {
        $second = [Diagnostics.Process]::Start($info)
        try {
            if (!$second.WaitForExit(5000)) { throw 'Lần mở thứ hai tạo tiến trình thường trú.' }
            $process.Refresh()
            if ($second.ExitCode -ne 0 -or $process.HasExited) { throw 'Lần mở thứ hai không khôi phục đúng phiên cửa sổ.' }
            $result.secondLaunchExit = $second.ExitCode
        } finally {
            if (!$second.HasExited) { $second.Kill(); $second.WaitForExit() }
            $second.Dispose()
        }
    }
    [PSCustomObject]$result | ConvertTo-Json
} finally {
    if (!$process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
    # Preserve the disposable fixture for inspection. Never clean an existing profile.
    Write-Verbose "Thư mục thử tổng hợp: $dir"
}
