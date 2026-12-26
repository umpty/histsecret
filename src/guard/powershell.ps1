Set-PSReadLineOption -AddToHistoryHandler {
    param([string]$line)
    if (Get-Command histsecret -CommandType Application -ErrorAction Ignore) {
        $result = $global:LASTEXITCODE
        $message = $line | histsecret check --program powershell 2>&1
        $hasSecret = $LASTEXITCODE -eq 1
        $global:LASTEXITCODE = $result
        if ($hasSecret) {
            [Console]::Error.WriteLine("`n$message")
            return [Microsoft.PowerShell.AddToHistoryOption]::MemoryOnly
        }
    }
    return [Microsoft.PowerShell.PSConsoleReadLine]::GetDefaultAddToHistoryOption($line)
}
