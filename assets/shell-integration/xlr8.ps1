# xlr8 shell integration for PowerShell 7 (pwsh) and Windows PowerShell 5.1.
#
# xlr8 dot-sources this file with `-NoExit -Command` after $PROFILE, so the
# user's prompt (oh-my-posh, starship, a custom one) and PSReadLine are
# already loaded. It wraps them, it does not replace them, and emits:
#
#   OSC 133;A / 133;B      prompt start / input start
#   OSC 633;E;<cmd>;<nonce> command text (from PSConsoleHostReadLine)
#   OSC 133;C              command output starts
#   OSC 133;D;<exit>       command finished
#   OSC 7;file://host/path current directory
#
# To integrate by hand: copy this file and dot-source it at the end of
# $PROFILE (without XLR8_NONCE no command text is sent).

# Written to work under Set-StrictMode too: no undefined variables.
if (Test-Path Variable:global:__xlr8_loaded) { return }
$global:__xlr8_loaded = $true

# The nonce and blocks flag move to shell variables: child processes do not inherit them.
$global:__xlr8_nonce = $env:XLR8_NONCE
Remove-Item Env:XLR8_NONCE -ErrorAction SilentlyContinue
$global:__xlr8_blocks = ($env:XLR8_BLOCKS -eq '1')
Remove-Item Env:XLR8_BLOCKS -ErrorAction SilentlyContinue

$global:__xlr8_esc = [char]0x1b
$global:__xlr8_bel = [char]0x07
# A command line was accepted and its C mark sent; D is due.
$global:__xlr8_running = $false
# Newest error when the command started: a new one means a cmdlet failed.
$global:__xlr8_last_error = $null
if ($PSVersionTable.PSVersion.Major -ge 6 -and -not $IsWindows) {
    $global:__xlr8_host = [System.Net.Dns]::GetHostName()
} else {
    $global:__xlr8_host = $env:COMPUTERNAME
}

function global:__xlr8_osc([string]$payload) {
    "$global:__xlr8_esc]$payload$global:__xlr8_bel"
}

# VS Code escaping: `\` -> `\\`, `;` and characters below 0x20 -> `\xHH`.
function global:__xlr8_escape([string]$text) {
    $sb = New-Object System.Text.StringBuilder
    foreach ($c in $text.ToCharArray()) {
        if ($c -eq '\') {
            [void]$sb.Append('\\')
        } elseif ($c -eq ';' -or [int]$c -lt 0x20) {
            [void]$sb.Append(('\x{0:x2}' -f [int]$c))
        } else {
            [void]$sb.Append($c)
        }
    }
    $sb.ToString()
}

# OSC 7 for the current location, only on the file system.
function global:__xlr8_cwd {
    if ($PWD.Provider.Name -ne 'FileSystem') { return '' }
    $path = $PWD.ProviderPath -replace '\\', '/'
    if (-not $path.StartsWith('/')) { $path = '/' + $path }
    $segments = foreach ($segment in $path.Split('/')) {
        [System.Uri]::EscapeDataString($segment)
    }
    __xlr8_osc ("7;file://" + $global:__xlr8_host + ($segments -join '/'))
}

# Exit code of the command that just ran: 0 if $? was true; a native
# command's $LASTEXITCODE (Ctrl+C, 0xC000013A, becomes 130); 1 otherwise.
function global:__xlr8_exit_code([bool]$ok, $exit, $lastError) {
    if ($ok) { return 0 }
    $cmdletFailed = $null -ne $lastError -and
        -not [object]::ReferenceEquals($lastError, $global:__xlr8_last_error)
    if (-not $cmdletFailed -and $exit -is [int] -and $exit -ne 0) {
        if ($exit -eq -1073741510) { return 130 }
        return $exit
    }
    return 1
}

$global:__xlr8_prompt = $function:prompt

function global:prompt {
    # First statements: read the status of the user's command.
    $ok = $global:?
    $exit = Get-Variable LASTEXITCODE -Scope Global -ValueOnly -ErrorAction Ignore
    $lastError = $null
    if ($global:Error.Count -gt 0) { $lastError = $global:Error[0] }

    $marks = ''
    if ($global:__xlr8_running) {
        $code = __xlr8_exit_code $ok $exit $lastError
        $marks += __xlr8_osc "133;D;$code"
        $global:__xlr8_running = $false
    }
    $marks += __xlr8_cwd
    $marks += __xlr8_osc '133;A'

    if ($global:__xlr8_blocks) {
        return $marks + (__xlr8_osc '133;B')
    }

    # Give the user's prompt the same $? it would have seen.
    if (-not $ok) { Write-Error 'xlr8' -ErrorAction Ignore }
    $text = & $global:__xlr8_prompt
    $marks + ($text -join '') + (__xlr8_osc '133;B')
}

if (Get-Command PSConsoleHostReadLine -ErrorAction SilentlyContinue) {
    $global:__xlr8_readline = $function:PSConsoleHostReadLine

    function global:PSConsoleHostReadLine {
        $line = & $global:__xlr8_readline
        # An empty line runs nothing: no E, no C (and no D).
        if ($null -ne $line -and $line.Trim().Length -gt 0) {
            $global:__xlr8_last_error = $null
            if ($global:Error.Count -gt 0) { $global:__xlr8_last_error = $global:Error[0] }
            $marks = ''
            if ($global:__xlr8_nonce) {
                $text = __xlr8_escape $line
                $marks += __xlr8_osc "633;E;$text;$global:__xlr8_nonce"
            }
            $marks += __xlr8_osc '133;C'
            [Console]::Write($marks)
            $global:__xlr8_running = $true
        }
        $line
    }
}
