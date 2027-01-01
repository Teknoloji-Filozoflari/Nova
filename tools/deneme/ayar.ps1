if (Get-Module PSReadLine) {
  Set-PSReadLineOption -MaximumHistoryCount 50000 -HistoryNoDuplicates -HistorySearchCursorMovesToEnd
  Set-PSReadLineKeyHandler -Key UpArrow -Function HistorySearchBackward
  Set-PSReadLineKeyHandler -Key DownArrow -Function HistorySearchForward
  Set-PSReadLineKeyHandler -Key Tab -Function MenuComplete
  if (-not (Get-PSReadLineKeyHandler -Bound | Where-Object { $_.Key -eq 'Ctrl+g' -and $_.Function -ne 'Abort' })) {
    Set-PSReadLineKeyHandler -Key Ctrl+g -ScriptBlock {
      $file = [IO.Path]::GetTempFileName()
      Start-Process nova -ArgumentList 'pick', ('"' + $file + '"') -NoNewWindow -Wait
      $picked = [IO.File]::ReadAllText($file)
      Remove-Item -LiteralPath $file
      [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt()
      if ($picked) { [Microsoft.PowerShell.PSConsoleReadLine]::Insert($picked) }
    }
  }
}
function .. { Set-Location .. }
function ... { Set-Location ../.. }
function ll { Get-ChildItem @args }
function la { Get-ChildItem -Force @args }
function mkcd($Path) { New-Item -ItemType Directory -Force $Path | Out-Null; Set-Location $Path }
