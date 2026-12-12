# poocha shell integration for PowerShell. Sourced with -NoExit -Command.
if (-not $env:POOCHA_SHELL_INTEGRATION) { return }

function global:__poocha_osc7 { [Console]::Write("`e]7;file://$([System.Net.Dns]::GetHostName())$($PWD.Path)`e\") }

$global:__poocha_cmd_running = $false
$global:__poocha_last_id = $null

# The Enter key sends the C mark before the line runs. The mark
# carries the input line (percent-encoded for the cmdline option: `%`
# first, then `;`, CR, LF, and ESC; the core decodes all `%XX`
# pairs). GetBufferState gives the current input line.
Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
    $buffer = ''
    $cursor = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$buffer, [ref]$cursor)
    $cmd = $buffer -replace '%', '%25' -replace ';', '%3B' -replace "`r", '%0D' -replace "`n", '%0A' -replace "`e", '%1B'
    [Console]::Write("`e]133;C;cmdline=$cmd`e\")
    $global:__poocha_cmd_running = $true
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
}

# prompt runs before each prompt: D for the last command, then A, OSC 7, B.
function global:prompt {
    if ($global:__poocha_cmd_running) {
        $code = if ($global:?) { 0 } else { if ($LASTEXITCODE) { $LASTEXITCODE } else { 1 } }
        [Console]::Write("`e]133;D;$code`e\")
        $global:__poocha_cmd_running = $false
    }
    [Console]::Write("`e]133;A;cl=line`e\")
    __poocha_osc7
    [Console]::Write("`e]133;B`e\")
    "PS $($PWD.Path)> "
}
