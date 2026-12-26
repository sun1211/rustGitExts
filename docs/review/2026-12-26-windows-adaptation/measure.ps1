# Measures the released GitExt on Windows. Not part of the build. Run from the repository root:
#   cargo build --release -p gitext; cargo xtask resource fixtures
#   powershell -NoProfile -ExecutionPolicy Bypass -File docs\review\2026-12-26-windows-adaptation\measure.ps1
# Times come from the app's GITEXT_PERF_LOG marks, counted from the process start. The app gets a settings folder of its own.
param(
    [int]$Runs = 3,
    [int]$SettleSeconds = 30,
    [int]$WindowSeconds = 30,
    [string]$Exe = "target\release\gitext.exe",
    [string]$Fixtures = "target\resource\fixtures",
    [string]$Out = "docs\review\2026-12-26-windows-adaptation\measurements.csv"
)
$ErrorActionPreference = 'Stop'
$exePath = (Resolve-Path $Exe).Path
$scenarios = [ordered]@{ dashboard = $null; demo = 'demo'; 'linear-10k' = 'linear-10k'; 'linear-100k' = 'linear-100k'; 'wide-10k-files' = 'wide-10k-files' }
$rows = foreach ($name in $scenarios.Keys) {
    foreach ($run in 1..$Runs) {
        $work = Join-Path $env:TEMP "gitext-measure-$PID-$name-$run"
        New-Item -ItemType Directory -Force $work | Out-Null
        $env:GITEXT_CONFIG_DIR = $work
        $env:GITEXT_PERF_LOG = Join-Path $work 'perf.txt'
        $start = @{ FilePath = $exePath; PassThru = $true }
        if ($scenarios[$name]) { $start.ArgumentList = '"' + (Resolve-Path (Join-Path $Fixtures $scenarios[$name])).Path + '"' }
        $process = Start-Process @start
        try {
            Start-Sleep -Seconds $SettleSeconds
            $process.Refresh()
            $cpuBefore = $process.TotalProcessorTime.TotalMilliseconds
            Start-Sleep -Seconds $WindowSeconds
            $process.Refresh()
            $counters = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($process.Id)"
            $git = @(Get-CimInstance Win32_Process -Filter "Name='git.exe' AND ParentProcessId=$($process.Id)").Count
            $startedMs = ([DateTimeOffset]$process.StartTime.ToUniversalTime()).ToUnixTimeMilliseconds()
            $marks = @{}
            if (Test-Path $env:GITEXT_PERF_LOG) {
                foreach ($line in Get-Content $env:GITEXT_PERF_LOG) {
                    $mark, $at = $line -split ' '
                    if (-not $marks.ContainsKey($mark)) { $marks[$mark] = [math]::Round([double]$at - $startedMs) }
                }
            }
            [pscustomobject]@{
                scenario        = $name
                run             = $run
                first_frame_ms  = $marks['first_frame']
                repo_opened_ms  = $marks['repo_opened']
                first_rows_ms   = $marks['first_rows']
                status_ready_ms = $marks['status_ready']
                private_ws_mb   = [math]::Round($counters.WorkingSetPrivate / 1MB, 1)
                working_set_mb  = [math]::Round($process.WorkingSet64 / 1MB, 1)
                commit_mb       = [math]::Round($process.PrivateMemorySize64 / 1MB, 1)
                idle_cpu_pct    = [math]::Round(($process.TotalProcessorTime.TotalMilliseconds - $cpuBefore) / ($WindowSeconds * 10), 3)
                threads         = $process.Threads.Count
                handles         = $process.HandleCount
                git_running     = $git
            }
        }
        finally {
            # Only the app this script started.
            Stop-Process -Id $process.Id -ErrorAction SilentlyContinue
            $process.WaitForExit()
            Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
        }
    }
}
$rows | Export-Csv -NoTypeInformation -Encoding utf8 $Out
$rows | Format-Table -AutoSize
"exe_bytes $((Get-Item $exePath).Length)"
