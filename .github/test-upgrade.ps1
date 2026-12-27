# Installs the last version with the old name, updates it the way the app does, and checks that
# exactly one app is left, with its data, shortcuts and "Start with Windows". For CI only.
param([Parameter(Mandatory)][string]$Old, [Parameter(Mandatory)][string]$New)
$ErrorActionPreference = "Stop"
$oldName = "Screen Time Tracker"
$name = "Hourtide"
$exe = "screen-time-tracker.exe"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$uninstall = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall"
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$desktop = [Environment]::GetFolderPath("Desktop")
$data = "$env:APPDATA\dev.screentime.tracker"
$script:failed = 0

function Install-App([string]$Setup, [string]$Options) {
  $p = Start-Process $Setup -ArgumentList $Options -PassThru
  if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$Setup did not finish" }
  if ($p.ExitCode -ne 0) { throw "$Setup ended with code $($p.ExitCode)" }
}
function Assert-True([string]$What, [bool]$Ok) {
  Write-Host $(if ($Ok) { "ok    $What" } else { "WRONG $What" })
  if (-not $Ok) { $script:failed++ }
}
function Get-RunValue([string]$Name) { (Get-Item $run).GetValue($Name) }
function Assert-OnlyNewApp {
  Assert-True "the new app is installed" (Test-Path "$env:LOCALAPPDATA\$name\$exe")
  Assert-True "the new app is listed" (Test-Path "$uninstall\$name")
  Assert-True "the old app is gone" (-not (Test-Path "$env:LOCALAPPDATA\$oldName"))
  Assert-True "the old app is not listed" (-not (Test-Path "$uninstall\$oldName"))
  foreach ($folder in $menu, $desktop) {
    Assert-True "one shortcut in $folder" ((Test-Path "$folder\$name.lnk") -and -not (Test-Path "$folder\$oldName.lnk"))
  }
  Assert-True "the data is kept" ((Get-Content "$data\marker.txt") -eq "keep me")
  Assert-True "the old start entry is gone" ($null -eq (Get-RunValue $oldName))
}

Install-App $Old "/S"
Assert-True "the old app was installed" (Test-Path "$env:LOCALAPPDATA\$oldName\$exe")
Assert-True "the old app had a desktop shortcut" (Test-Path "$desktop\$oldName.lnk")
New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\marker.txt" "keep me"
Set-ItemProperty $run $oldName "`"$env:LOCALAPPDATA\$oldName\$exe`" --minimized"
Start-Process "$env:LOCALAPPDATA\$oldName\$exe" -ArgumentList "--minimized"
Start-Sleep 5

Write-Host "`nUpdate while the old app runs"
Install-App $New "/P /UPDATE /R /ARGS"
Start-Sleep 5
Assert-OnlyNewApp
$wanted = "`"$env:LOCALAPPDATA\$name\$exe`" --minimized"
Assert-True "it starts with Windows" ((Get-RunValue $name) -eq $wanted)
$running = @(Get-Process screen-time-tracker -ErrorAction SilentlyContinue)
Assert-True "one copy runs, the new one" ($running.Count -eq 1 -and $running[0].Path -like "*\$name\*")
Assert-True "its version text has the new name" ($running[0].Description -eq $name)
$running | Stop-Process -Force

Write-Host "`nThe next update"
Install-App $New "/P /UPDATE"
Assert-OnlyNewApp
Assert-True "it still starts with Windows" ((Get-RunValue $name) -eq $wanted)

Write-Host "`nTurned off in Task Manager before the update"
Install-App $Old "/S"
Remove-ItemProperty $run $name
Set-ItemProperty $run $oldName "`"$env:LOCALAPPDATA\$oldName\$exe`" --minimized"
$approved = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
New-Item -Force $approved | Out-Null
Set-ItemProperty $approved $oldName ([byte[]](3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)) -Type Binary
Install-App $New "/P /UPDATE"
Assert-OnlyNewApp
Assert-True "it stays off" ($null -eq (Get-RunValue $name))

if ($script:failed) { throw "$($script:failed) checks failed" }
