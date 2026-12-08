param(
    [Parameter(Mandatory)][string]$Executable,
    [ValidateSet('Default', 'On', 'Off')][string]$BackgroundMode = 'Default'
)

# Exercise the OS close path on a disposable profile. The marker cannot authenticate.
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$dir = Join-Path ([IO.Path]::GetTempPath()) ('zalite-close-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($dir)
$settingsFile = Join-Path $dir 'app_settings.json'
if ($BackgroundMode -ne 'Default') {
    @{ run_in_background_on_close = ($BackgroundMode -eq 'On') } |
        ConvertTo-Json | Set-Content -LiteralPath $settingsFile -Encoding utf8NoBOM
}
$sessionFile = Join-Path $dir 'session.json'
$fixture = [Text.Encoding]::UTF8.GetBytes('{"fixture":"close-restore","login":null}')
$sealed = [Security.Cryptography.ProtectedData]::Protect($fixture, $null, 'CurrentUser')
$magic = [Text.Encoding]::ASCII.GetBytes('ZALITE-DPAPI-1' + [char]0)
[IO.File]::WriteAllBytes($sessionFile, [byte[]]($magic + $sealed))
$before = (Get-FileHash -LiteralPath $sessionFile).Hash
$info = [Diagnostics.ProcessStartInfo]::new($exe)
$info.WorkingDirectory = $dir
$info.UseShellExecute = $false
foreach ($arg in @('--gui', '--data-dir', $dir, '--proxy', 'http://127.0.0.1:9')) {
    $info.ArgumentList.Add($arg)
}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ZaliteCloseWindowProbe {
    private delegate bool VisitWindow(IntPtr hwnd, IntPtr parameter);
    [DllImport("user32.dll")] private static extern bool EnumWindows(VisitWindow visit, IntPtr parameter);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr hwnd, System.Text.StringBuilder text, int count);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);
    public static IntPtr MainWindow(uint pid) {
        var found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hwnd, IntPtr unused) {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid || !IsWindowVisible(hwnd)) return true;
            var name = new System.Text.StringBuilder(256);
            GetClassName(hwnd, name, name.Capacity);
            if (name.ToString() != "Window Class") return true;
            var title = new System.Text.StringBuilder(256);
            GetWindowText(hwnd, title, title.Capacity);
            if (title.ToString() != "ctdozlite-next") return true;
            found = hwnd;
            return false;
        }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hwnd, System.Text.StringBuilder name, int count);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
}
'@
function Wait-Condition([scriptblock]$Condition, [string]$Failure) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $process.Refresh()
        if ($process.HasExited) { throw 'The fixture process exited unexpectedly.' }
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 100
    } while ($timer.Elapsed.TotalSeconds -lt 20)
    throw $Failure
}
$process = [Diagnostics.Process]::Start($info)
try {
    Wait-Condition { [ZaliteCloseWindowProbe]::MainWindow($process.Id) -ne 0 } 'No visible Zalite root window appeared.'
    $hwnd = [ZaliteCloseWindowProbe]::MainWindow($process.Id)
    $className = [Text.StringBuilder]::new(256)
    [void][ZaliteCloseWindowProbe]::GetClassName($hwnd, $className, $className.Capacity)
    Write-Host "Fixture window class: $className"
    if (![ZaliteCloseWindowProbe]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'OS close request failed.' }
    if ($BackgroundMode -eq 'Off') {
        if (!$process.WaitForExit(10000) -or $process.ExitCode -ne 0) { throw 'Close did not exit cleanly with background disabled.' }
        if ((Get-FileHash -LiteralPath $sessionFile).Hash -ne $before) { throw 'Exit changed the Session marker.' }
        if ((Get-Content -Raw -LiteralPath $settingsFile | ConvertFrom-Json).run_in_background_on_close -ne $false) { throw 'Disabled background setting was lost.' }
        $process.Dispose()
        $process = [Diagnostics.Process]::Start($info)
        Wait-Condition { [ZaliteCloseWindowProbe]::MainWindow($process.Id) -ne 0 } 'Reopening did not create a visible root window.'
        $reopened = [ZaliteCloseWindowProbe]::MainWindow($process.Id)
        if (![ZaliteCloseWindowProbe]::PostMessage($reopened, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)) { throw 'Second OS close request failed.' }
        if (!$process.WaitForExit(10000) -or $process.ExitCode -ne 0) { throw 'Background preference did not survive restart.' }
        if ((Get-FileHash -LiteralPath $sessionFile).Hash -ne $before) { throw 'Reopen/exit changed the Session marker.' }
        [PSCustomObject]@{
            backgroundMode = $BackgroundMode
            closeExited = $true
            preferenceSurvivedRestart = $true
            protectedMarkerPreserved = $true
            sha256 = (Get-FileHash -LiteralPath $exe).Hash
        } | ConvertTo-Json
        return
    }
    Wait-Condition { ![ZaliteCloseWindowProbe]::IsWindowVisible($hwnd) -or [ZaliteCloseWindowProbe]::IsIconic($hwnd) } 'Close did not hide or minimize the window.'
    if ((Get-FileHash -LiteralPath $sessionFile).Hash -ne $before) { throw 'Close changed the Session file.' }
    $process.Refresh()
    $hiddenCpu = $process.TotalProcessorTime.TotalSeconds
    $hiddenSample = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 10
    $process.Refresh()
    $hiddenSample.Stop()
    if ($process.HasExited -or ([ZaliteCloseWindowProbe]::IsWindowVisible($hwnd) -and ![ZaliteCloseWindowProbe]::IsIconic($hwnd))) {
        throw 'The fixture did not remain running in the background.'
    }
    $hiddenCpuPercent = 100 * ($process.TotalProcessorTime.TotalSeconds - $hiddenCpu) / $hiddenSample.Elapsed.TotalSeconds
    $hiddenWorkingSet = $process.WorkingSet64
    $hiddenPrivate = $process.PrivateMemorySize64
    $restoreTimer = [Diagnostics.Stopwatch]::StartNew()
    $secondary = [Diagnostics.Process]::Start($info)
    try {
        if (!$secondary.WaitForExit(5000) -or $secondary.ExitCode -ne 0) { throw 'Second launch did not delegate to the first instance.' }
    } finally {
        if (!$secondary.HasExited) { $secondary.Kill(); $secondary.WaitForExit() }
        $secondary.Dispose()
    }
    Wait-Condition { [ZaliteCloseWindowProbe]::IsWindowVisible($hwnd) -and ![ZaliteCloseWindowProbe]::IsIconic($hwnd) } 'Second launch did not restore the original window.'
    $restoreTimer.Stop()
    if ((Get-FileHash -LiteralPath $sessionFile).Hash -ne $before) { throw 'Restore changed the Session file.' }
    $initialCpu = $process.TotalProcessorTime.TotalSeconds
    $sample = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Seconds 10
    $process.Refresh()
    $sample.Stop()
    if ($process.HasExited -or !$process.Responding) { throw 'The restored process did not stay responsive.' }
    [PSCustomObject]@{
        backgroundMode = $BackgroundMode
        sha256 = (Get-FileHash -LiteralPath $exe).Hash
        originalWindowRestored = $true
        protectedMarkerPreserved = $true
        restoreMilliseconds = $restoreTimer.ElapsedMilliseconds
        backgroundSeconds = $hiddenSample.Elapsed.TotalSeconds
        backgroundOneCoreCpuPercent = $hiddenCpuPercent
        backgroundWorkingSetBytes = $hiddenWorkingSet
        backgroundPrivateBytes = $hiddenPrivate
        elapsedSeconds = $sample.Elapsed.TotalSeconds
        oneCoreCpuPercent = 100 * ($process.TotalProcessorTime.TotalSeconds - $initialCpu) / $sample.Elapsed.TotalSeconds
        workingSetBytes = $process.WorkingSet64
        privateBytes = $process.PrivateMemorySize64
        dataBytes = (Get-ChildItem -LiteralPath $dir -Recurse -File | Measure-Object Length -Sum).Sum
    } | ConvertTo-Json
} finally {
    if (!$process.HasExited) { $process.Kill(); $process.WaitForExit() }
    $process.Dispose()
}
