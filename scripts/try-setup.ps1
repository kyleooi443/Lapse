# Installs Lapse, updates it while it runs, and removes it. For the build machine only: it uses
# the real sign-in entry and Downloads folder.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$Setup = (Resolve-Path $Setup).Path
$app = "$env:LOCALAPPDATA\Programs\Lapse"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Lapse.lnk"
$silent = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

function Fail($text) {
  Write-Output "::error::$text"
  if (Test-Path setup.log) { Get-Content setup.log -Tail 40 }
  exit 1
}
# Start-Process -Wait would also wait for the background program that this starts.
function Run($program, $words) {
  $run = Start-Process $program -ArgumentList $words -PassThru
  $null = $run.Handle
  if (-not $run.WaitForExit(40000)) { Fail "$program $words did not finish" }
  if ($run.ExitCode -ne 0) { Fail "$program $words ended with $($run.ExitCode)" }
}
function Wait-Until($what, $check) {
  foreach ($try in 1..40) {
    if (& $check) { return }
    Start-Sleep -Milliseconds 500
  }
  Fail $what
}
function Get-Agent { Get-Process lapse-agent -ErrorAction Ignore | Where-Object Path -eq "$app\lapse-agent.exe" }
function Get-SignIn { (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -ErrorAction Ignore).'dev.lapse.agent' }

Run $Setup ($silent + '/LOG=setup.log')
foreach ($file in "$app\Lapse.exe", "$app\lapse-agent.exe", $link) {
  if (-not (Test-Path $file)) { Fail "Setup did not make $file" }
}
if (Get-SignIn) { Fail 'Setup turned Lapse on without asking' }

$downloads = "$env:USERPROFILE\Downloads"
$null = New-Item -ItemType Directory -Force $downloads
Set-Content "$downloads\keep me.txt" 'x'
Run "$app\lapse-agent.exe" @('install', "`"$downloads`"")
Wait-Until 'Lapse did not start' { Get-Agent }
$before = (Get-Agent).Id

Run $Setup ($silent + '/LOG=setup.log')
Wait-Until 'Lapse did not start again after the update' { (Get-Agent) -and (Get-Agent).Id -ne $before }
if (-not (Get-SignIn)) { Fail 'the update turned Lapse off' }

# An open window must stop an update, and leave Lapse on.
$window = Start-Process "$app\Lapse.exe" -PassThru
Start-Sleep 3
$again = Start-Process $Setup -ArgumentList $silent -PassThru
$null = $again.Handle
if (-not $again.WaitForExit(40000)) { Fail 'Setup hangs while the window is open' }
if ($again.ExitCode -eq 0) { Fail 'Setup ignored the open window' }
if (-not (Get-Agent)) { Fail 'a stopped update turned Lapse off' }
$window | Stop-Process -Force
$window.WaitForExit()

Run "$app\unins000.exe" $silent
Wait-Until 'the program folder is still there' { -not (Test-Path $app) }
if (Get-Agent) { Fail 'Lapse still runs after it was removed' }
if (Get-SignIn) { Fail 'the sign-in entry is still there' }
if (Test-Path $link) { Fail 'the Start menu entry is still there' }
if (-not (Test-Path "$downloads\keep me.txt")) { Fail 'a download is gone' }
Write-Output '::notice::Setup installs, updates and removes Lapse'
