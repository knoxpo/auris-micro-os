# Tests install.ps1 with the files that scripts/release.py has packed: install, install again, update
# a command that runs, refuse a damaged file, and uninstall. Uses no network.
#
# It replaces the PATH of the user who runs it. So it is only for a temporary computer.
$ErrorActionPreference = 'Stop'
if (-not $env:RUNNER_TEMP) { throw 'install_test.ps1 changes your PATH, so it only runs on GitHub' }

function Assert([string]$what, [bool]$ok) { if ($ok) { "ok    $what" } else { throw "FAILED: $what" } }
$files = 'target\release-files\github'
$server = Start-Process python -PassThru -WindowStyle Hidden -ArgumentList `
  '-m', 'http.server', '8123', '--bind', '127.0.0.1', '--directory', $files
$env:AURIS_BASE_URL = 'http://127.0.0.1:8123'
foreach ($try in 1..50) {
  try { Invoke-WebRequest -UseBasicParsing "$env:AURIS_BASE_URL/SHA256SUMS" | Out-Null; break } catch { Start-Sleep -Milliseconds 200 }
}
$version = (Get-Item "$files\auris-*.zip").Name -replace '^auris-(.+)-x86_64-pc-windows-msvc\.zip$', '$1'
# The script of a preview knows its version.
if ($version -notlike '*-preview.*') { $env:AURIS_VERSION = $version }
$env:AURIS_HOME = "$env:RUNNER_TEMP\my auris"
$bin = "$env:AURIS_HOME\bin"
$installer = Get-Content -Raw "$files\install.ps1"
$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
function Get-RawPath { $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames') }
$mine = '%USERPROFILE%\mine;C:\other'
$key.SetValue('Path', $mine, 'ExpandString')

$env:AURIS_MODIFY_PATH = '0'
$installer | Invoke-Expression
Assert 'the version' ((& "$bin\auris.exe" --version) -eq "auris $version")
Assert 'PATH is untouched with 0' ((Get-RawPath) -ceq $mine)
$env:AURIS_MODIFY_PATH = '1'
$installer | Invoke-Expression
$installer | Invoke-Expression
Assert 'PATH has it once, and its variables' ((Get-RawPath) -ceq "$bin;$mine")
Assert 'PATH keeps its kind' ($key.GetValueKind('Path') -eq 'ExpandString')

# Any program that keeps running can stand in for the old command.
Copy-Item -Force $env:ComSpec "$bin\auris.exe"
$running = Start-Process "$bin\auris.exe" -PassThru -WindowStyle Hidden -ArgumentList '/c', 'ping -n 120 127.0.0.1'
Start-Sleep 1
Assert 'the old command runs' (-not $running.HasExited)
$installer | Invoke-Expression
Assert 'updated while it runs' ((& "$bin\auris.exe" --version) -eq "auris $version")
Stop-Process -Id $running.Id
$running.WaitForExit()

# Nothing looser than a release or a preview. None of these gets as far as a download.
$before = $env:AURIS_VERSION
foreach ($wrong in '0.1', '0.01.0', '0.1.0-preview', '0.1.0-preview.0', '0.1.0-preview.1.2', '0.1.0-Preview.1', '0.1.0-rc.1', '../0.1.0') {
  $env:AURIS_VERSION = $wrong
  $message = ''
  try { $installer | Invoke-Expression } catch { $message = "$_" }
  Assert "$wrong is refused" ($message -like '*is not a version*')
}
# A preview that GitHub calls the latest release by mistake. The function stands in for the download.
function Invoke-WebRequest([switch]$UseBasicParsing, $Uri, $OutFile) {
  Set-Content $OutFile "$('0' * 64)  auris-0.1.0-preview.1-x86_64-pc-windows-msvc.zip"
}
$address = $env:AURIS_BASE_URL
$env:AURIS_BASE_URL = $null
$env:AURIS_VERSION = $null
$message = ''
try { Get-Content -Raw 'scripts\install.ps1' | Invoke-Expression } catch { $message = "$_" }
Remove-Item Function:Invoke-WebRequest
Assert 'an unmarked preview is refused' ($message -like '*the latest release is a preview*')
$env:AURIS_BASE_URL = $address
$env:AURIS_VERSION = $before

$sums = Get-Content -Raw "$files\SHA256SUMS"
($sums -replace '(?m)^[0-9a-f]{64}', ('0' * 64)) | Set-Content -NoNewline "$files\SHA256SUMS"
$message = ''
try { $installer | Invoke-Expression } catch { $message = "$_" }
Assert 'a wrong checksum is refused' ($message -like '*checksum is wrong*')
Assert 'and changes nothing' ((& "$bin\auris.exe" --version) -eq "auris $version")

New-Item -ItemType Directory "$env:AURIS_HOME\tools\espup-1", "$env:AURIS_HOME\tools\.download-1", "$env:AURIS_HOME\tools\mine" | Out-Null
Set-Content "$env:AURIS_HOME\tools\mine\file" 'mine'
# Compilers: one of Auris, and those of others in rustup.
$env:RUSTUP_HOME = Join-Path $env:TEMP "auris-rustup-$PID"
$names = "$env:RUSTUP_HOME\toolchains"
New-Item -ItemType Directory "$env:AURIS_HOME\toolchains\one", "$names\esp", "$names\auris-esp32-folder" | Out-Null
Set-Content "$env:AURIS_HOME\toolchains\one\auris-tool.toml" 'schema = 1'
Set-Content "$names\esp\file" 'mine'
New-Item -ItemType Junction "$names\auris-esp32-1" -Target "$env:AURIS_HOME\toolchains\one" | Out-Null
New-Item -ItemType Junction "$names\auris-esp32-2" -Target "$names\esp" | Out-Null
# One of another AURIS_HOME, which this one does not list.
New-Item -ItemType Junction "$names\auris-esp32-other" -Target "$names\esp" | Out-Null
Set-Content "$env:AURIS_HOME\rustup-names" 'auris-esp32-2'
$env:AURIS_UNINSTALL = '1'
$installer | Invoke-Expression
Assert 'a file of somebody else stays' (Test-Path "$env:AURIS_HOME\tools\mine\file")
Assert 'and nothing of auris' (-not (Test-Path "$env:AURIS_HOME\tools\*-1") -and -not (Test-Path $bin))
Assert 'the toolchains of others stay' ((Test-Path "$names\esp\file") -and (Test-Path "$names\auris-esp32-folder"))
Assert 'and a name of another AURIS_HOME' (Test-Path "$names\auris-esp32-other")
Assert 'no name in this AURIS_HOME stays' (-not (Test-Path "$names\auris-esp32-1"))
"names:  $names"
Get-ChildItem $names | ForEach-Object { "        $($_.Name) $($_.LinkType) $($_.Target)" }
Assert 'and none that it lists' (-not (Test-Path "$names\auris-esp32-2"))
Assert 'and no compiler of auris' (-not (Test-Path "$env:AURIS_HOME\toolchains"))
# Only the link, as an old Remove-Item can also empty the folder behind it.
[IO.Directory]::Delete("$names\auris-esp32-other", $false)
Remove-Item -Recurse $env:RUSTUP_HOME
$env:RUSTUP_HOME = $null
Remove-Item -Recurse "$env:AURIS_HOME\tools\mine"
$installer | Invoke-Expression
Assert 'PATH is as before' ((Get-RawPath) -ceq $mine)
Assert 'the folder is gone' (-not (Test-Path $env:AURIS_HOME))
Stop-Process -Id $server.Id
