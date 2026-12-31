function r($t) { ""; "##### $t"; try { Invoke-Expression $t 2>&1 | Select-Object -First 40 | Out-String -Width 160 } catch { "HATA $_" }; "=> $LASTEXITCODE" }
r 'winget --version'; r 'winget source list'; r 'winget source update --disable-interactivity'
r 'winget pin --help'; r 'winget pin list --disable-interactivity'; r 'winget list --id Git.Git -e --disable-interactivity --accept-source-agreements'
r 'winget pin add -e --id Git.Git -s winget --disable-interactivity'; r 'winget pin list --disable-interactivity'; r 'winget pin remove -e --id Git.Git -s winget --disable-interactivity'
r 'Get-NetAdapter | Format-Table'; r 'Get-DnsClientServerAddress | Format-Table'; r 'Get-NetRoute -DestinationPrefix 0.0.0.0/0'
r 'Get-Service bits,wuauserv,cryptsvc,msiserver,UsoSvc,DoSvc | Format-Table Name,Status,StartType'
r 'Get-ChildItem C:\Windows\SoftwareDistribution | Select Name'; r 'Get-AppxPackage Microsoft.DesktopAppInstaller | Format-List Name,Version,PackageFamilyName,InstallLocation'
r 'npm config get cache'; r 'pip cache dir'; r 'Get-ChildItem $env:USERPROFILE\.cargo'
r 'Get-Command Repair-WinGetPackageManager'
