<#
.SYNOPSIS
    Compares xlr8 against locally installed terminals (Windows Terminal, Alacritty,
    WezTerm) on startup latency, 100 MB PTY throughput, and idle memory (1 tab).

.DESCRIPTION
    Terminals not installed on the current machine are reported as "N/A".
    Requires a release build of xlr8 (cargo build --release).

.EXAMPLE
    .\scripts\bench-compare.ps1
    .\scripts\bench-compare.ps1 -SkipThroughput
#>
[CmdletBinding()]
param(
    [string]$Xlr8Exe = ".\target\release\xlr8.exe",
    [int]$IdleWaitSecs = 5,
    [int]$ThroughputTimeoutSecs = 600,
    [switch]$SkipThroughput,
    [string]$OutJson = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

function Resolve-ExePath {
    param([string[]]$Candidates)
    foreach ($name in $Candidates) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if ($cmd) { return $cmd.Source }
    }
    return $null
}

function Format-MiB {
    param([Nullable[double]]$Bytes)
    if ($null -eq $Bytes -or $Bytes -le 0) { return "N/A" }
    return ("{0:N2} MiB" -f ($Bytes / 1048576.0))
}

function Get-LatestBenchJson {
    param([datetime]$Since)
    $files = Get-ChildItem -Path "." -Filter "xlr8-bench-*.json" -ErrorAction SilentlyContinue |
        Where-Object { $_.LastWriteTime -ge $Since } |
        Sort-Object LastWriteTime -Descending
    if ($files) {
        return Get-Content -Raw -Path $files[0].FullName | ConvertFrom-Json
    }
    return $null
}

function Wait-FileNonEmpty {
    param(
        [string]$Path,
        [int]$TimeoutSecs
    )
    $deadline = (Get-Date).AddSeconds($TimeoutSecs)
    while ((Get-Date) -lt $deadline) {
        if ((Test-Path $Path) -and ((Get-Item $Path).Length -gt 0)) {
            Start-Sleep -Milliseconds 200
            return $true
        }
        Start-Sleep -Milliseconds 100
    }
    return $false
}

function Measure-ExternalTerminal {
    param(
        [string]$Name,
        [string]$Exe,
        [string]$ProcessName,
        [string]$DumpScript,
        [int]$IdleSecs,
        [int]$TimeoutSecs,
        [bool]$MeasureThroughput
    )

    if (-not $Exe) {
        return [PSCustomObject]@{
            Terminal       = $Name
            Status         = "N/A (not installed)"
            StartupMs      = $null
            IdleRssBytes   = $null
            IdlePrivBytes  = $null
            ThroughputSecs = $null
            ThroughputMBs  = $null
        }
    }

    Write-Host "Measuring $Name ($Exe)..." -ForegroundColor Cyan

    # 1. Startup (launch -> shell writes marker file)
    $marker = Join-Path $env:TEMP ("xlr8-cmp-start-" + [guid]::NewGuid().ToString("N") + ".txt")
    $sw = [Diagnostics.Stopwatch]::StartNew()
    switch ($Name) {
        "Windows Terminal" {
            Start-Process -FilePath $Exe -ArgumentList @("-w", "new", "cmd.exe", "/c", "echo ok > `"$marker`"") | Out-Null
        }
        "Alacritty" {
            Start-Process -FilePath $Exe -ArgumentList @("-e", "cmd.exe", "/c", "echo ok > `"$marker`"") | Out-Null
        }
        "WezTerm" {
            Start-Process -FilePath $Exe -ArgumentList @("start", "--", "cmd.exe", "/c", "echo ok > `"$marker`"") | Out-Null
        }
    }
    $startupMs = $null
    if (Wait-FileNonEmpty -Path $marker -TimeoutSecs 30) {
        $sw.Stop()
        $startupMs = [math]::Round($sw.Elapsed.TotalMilliseconds, 1)
    }
    Remove-Item -Path $marker -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1

    # 2. Idle memory (1 tab)
    $beforePids = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
    $launched = $null
    switch ($Name) {
        "Windows Terminal" {
            $launched = Start-Process -FilePath $Exe -ArgumentList @("-w", "new", "cmd.exe", "/k", "title xlr8-idle-probe") -PassThru
        }
        "Alacritty" {
            $launched = Start-Process -FilePath $Exe -ArgumentList @("-e", "cmd.exe", "/k", "title xlr8-idle-probe") -PassThru
        }
        "WezTerm" {
            $launched = Start-Process -FilePath $Exe -ArgumentList @("start", "--", "cmd.exe", "/k", "title xlr8-idle-probe") -PassThru
        }
    }
    Start-Sleep -Seconds $IdleSecs
    $afterProcs = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue)
    $newProcs = @($afterProcs | Where-Object { $beforePids -notcontains $_.Id })
    $targetProc = if ($newProcs.Count -gt 0) {
        $newProcs | Sort-Object StartTime -Descending | Select-Object -First 1
    } elseif ($afterProcs.Count -gt 0) {
        $afterProcs | Sort-Object StartTime -Descending | Select-Object -First 1
    } else {
        $null
    }

    $rss = if ($targetProc) { [double]$targetProc.WorkingSet64 } else { $null }
    $priv = if ($targetProc) { [double]$targetProc.PrivateMemorySize64 } else { $null }

    # Clean up only processes we newly spawned
    foreach ($p in $newProcs) {
        try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
    }
    if ($launched -and (-not $launched.HasExited) -and ($beforePids -notcontains $launched.Id)) {
        try { Stop-Process -Id $launched.Id -Force -ErrorAction SilentlyContinue } catch {}
    }
    Start-Sleep -Seconds 1

    # 3. 100 MB throughput
    $tpSecs = $null
    $tpMBs = $null
    if ($MeasureThroughput) {
        $outFile = Join-Path $env:TEMP ("xlr8-cmp-tp-" + [guid]::NewGuid().ToString("N") + ".txt")
        switch ($Name) {
            "Windows Terminal" {
                Start-Process -FilePath $Exe -ArgumentList @("-w", "new", "powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $DumpScript, $outFile) | Out-Null
            }
            "Alacritty" {
                Start-Process -FilePath $Exe -ArgumentList @("-e", "powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $DumpScript, $outFile) | Out-Null
            }
            "WezTerm" {
                Start-Process -FilePath $Exe -ArgumentList @("start", "--", "powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $DumpScript, $outFile) | Out-Null
            }
        }
        if (Wait-FileNonEmpty -Path $outFile -TimeoutSecs $TimeoutSecs) {
            $raw = (Get-Content -Raw -Path $outFile).Trim()
            $parsed = 0.0
            if ([double]::TryParse($raw, [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$parsed) -and $parsed -gt 0) {
                $tpSecs = [math]::Round($parsed, 2)
                $tpMBs = [math]::Round(100.0 / $parsed, 3)
            }
        }
        Remove-Item -Path $outFile -Force -ErrorAction SilentlyContinue
    }

    return [PSCustomObject]@{
        Terminal       = $Name
        Status         = "OK"
        StartupMs      = $startupMs
        IdleRssBytes   = $rss
        IdlePrivBytes  = $priv
        ThroughputSecs = $tpSecs
        ThroughputMBs  = $tpMBs
    }
}

if (-not (Test-Path $Xlr8Exe)) {
    throw "xlr8 release binary not found at '$Xlr8Exe'. Run 'cargo build --release' first."
}
$Xlr8Full = (Resolve-Path $Xlr8Exe).Path

# Prepare helper dump script in %TEMP%
$dumpScript = Join-Path $env:TEMP "xlr8-bench-dump-timed.ps1"
@'
param([string]$OutFile)
$file = Join-Path $env:TEMP 'xlr8-bench-100mb.txt'
$sw = [Diagnostics.Stopwatch]::StartNew()
cmd.exe /c type "$file"
$sw.Stop()
[string]::Format([Globalization.CultureInfo]::InvariantCulture, "{0:F4}", $sw.Elapsed.TotalSeconds) |
    Out-File -Encoding ascii -FilePath $OutFile
'@ | Set-Content -Encoding ascii -Path $dumpScript

$results = @()

# Measure xlr8 via built-in --bench perf and --bench
Write-Host "Measuring xlr8 ($Xlr8Full)..." -ForegroundColor Cyan
$tPerf = Get-Date
Start-Process -FilePath $Xlr8Full -ArgumentList @("--bench", "perf") -Wait | Out-Null
$perfReport = Get-LatestBenchJson -Since $tPerf

$tpSecsXlr8 = $null
$tpMBsXlr8 = $null
if (-not $SkipThroughput) {
    $tTp = Get-Date
    Start-Process -FilePath $Xlr8Full -ArgumentList @("--bench") -Wait | Out-Null
    $tpReport = Get-LatestBenchJson -Since $tTp
    if ($tpReport) {
        $tpSecsXlr8 = [math]::Round([double]$tpReport.seconds, 2)
        $tpMBsXlr8 = [math]::Round([double]$tpReport.mb_per_s, 3)
    }
}

$results += [PSCustomObject]@{
    Terminal       = "xlr8"
    Status         = "OK"
    StartupMs      = if ($perfReport -and $perfReport.perf) { [math]::Round([double]$perfReport.perf.first_frame_ms, 1) } else { $null }
    IdleRssBytes   = if ($perfReport -and $perfReport.perf) { [double]$perfReport.perf.idle_rss_bytes } else { $null }
    IdlePrivBytes  = if ($perfReport -and $perfReport.perf) { [double]$perfReport.perf.idle_private_bytes } else { $null }
    ThroughputSecs = $tpSecsXlr8
    ThroughputMBs  = $tpMBsXlr8
}

# Measure external terminals if installed
$wtExe = Resolve-ExePath @("wt.exe", "wt")
$alacrittyExe = Resolve-ExePath @("alacritty.exe", "alacritty")
$weztermExe = Resolve-ExePath @("wezterm.exe", "wezterm")

$results += Measure-ExternalTerminal -Name "Windows Terminal" -Exe $wtExe -ProcessName "WindowsTerminal" `
    -DumpScript $dumpScript -IdleSecs $IdleWaitSecs -TimeoutSecs $ThroughputTimeoutSecs -MeasureThroughput (-not $SkipThroughput)
$results += Measure-ExternalTerminal -Name "Alacritty" -Exe $alacrittyExe -ProcessName "alacritty" `
    -DumpScript $dumpScript -IdleSecs $IdleWaitSecs -TimeoutSecs $ThroughputTimeoutSecs -MeasureThroughput (-not $SkipThroughput)
$results += Measure-ExternalTerminal -Name "WezTerm" -Exe $weztermExe -ProcessName "wezterm-gui" `
    -DumpScript $dumpScript -IdleSecs $IdleWaitSecs -TimeoutSecs $ThroughputTimeoutSecs -MeasureThroughput (-not $SkipThroughput)

Remove-Item -Path $dumpScript -Force -ErrorAction SilentlyContinue

Write-Host ""
Write-Host "| Terminal | Startup | Idle RSS (1 tab) | Idle Private (1 tab) | 100 MB Throughput |"
Write-Host "| -------- | ------- | ---------------- | -------------------- | ----------------- |"
foreach ($r in $results) {
    if ($r.Status -ne "OK") {
        Write-Host ("| {0} | N/A | N/A | N/A | {1} |" -f $r.Terminal, $r.Status)
    } else {
        $startStr = if ($null -ne $r.StartupMs) { "{0:N1} ms" -f $r.StartupMs } else { "N/A" }
        $rssStr = Format-MiB $r.IdleRssBytes
        $privStr = Format-MiB $r.IdlePrivBytes
        $tpStr = if ($null -ne $r.ThroughputSecs) { "{0:N3} MB/s ({1:N1} s)" -f $r.ThroughputMBs, $r.ThroughputSecs } else { "N/A" }
        Write-Host ("| {0} | {1} | {2} | {3} | {4} |" -f $r.Terminal, $startStr, $rssStr, $privStr, $tpStr)
    }
}

if ($OutJson) {
    $results | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 -Path $OutJson
    Write-Host "`nSaved JSON to $OutJson" -ForegroundColor Green
}
