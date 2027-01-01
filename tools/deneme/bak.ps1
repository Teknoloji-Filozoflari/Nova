"== $args"
Get-Service bits,wuauserv,cryptsvc | Format-Table -AutoSize | Out-String
Get-ChildItem C:\Windows -Filter SoftwareDistribution* -Force | Select-Object Name,CreationTime | Out-String
Get-ChildItem C:\Windows\System32 -Filter catroot2* -Force | Select-Object Name,CreationTime | Out-String
if ($args -contains "once") { New-Item C:\Windows\SoftwareDistribution\isaret.txt -Force | Out-Null }
Get-ChildItem C:\Windows\SoftwareDistribution*\isaret.txt -ErrorAction SilentlyContinue | ForEach-Object FullName
