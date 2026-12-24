# Starts the finished programs with their own data folder, checks that the window and the popup
# appear, and saves pictures of them. For the build machine: it closes Lapse at the end.
param([Parameter(Mandatory)][string]$App)
$ErrorActionPreference = 'Stop'
$App = (Resolve-Path $App).Path
$data = New-Item -ItemType Directory -Force try-data
$downloads = New-Item -ItemType Directory -Force "$data/Downloads"
$pictures = New-Item -ItemType Directory -Force pictures
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name Windows -Namespace Lapse -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr FindWindowW(string kind, IntPtr title);
'@

function Save-Screen($name) {
  $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = New-Object Drawing.Bitmap $area.Width, $area.Height
  [Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
  $image.Save("$pictures/$name.png")
}
# Start-Process -Wait would also wait for the background program that this starts.
function Run-Agent($words) {
  $run = Start-Process "$App/lapse-agent.exe" -ArgumentList ($words + '--home', "`"$data`"") -PassThru
  if (-not $run.WaitForExit(20000)) { Fail "$words did not finish" }
}
function Fail($text) {
  if (Test-Path "$data/lapse.log") { $text += ' | ' + (Get-Content "$data/lapse.log" -Raw) }
  Write-Output "::error::$text"
  exit 1
}

try {
  Run-Agent @('install', "`"$downloads`"")
  Start-Sleep 3
  if (-not (Get-Process lapse-agent -ErrorAction Ignore)) { Fail 'the background program is not running' }

  $window = Start-Process "$App/Lapse.exe" -ArgumentList '--home', "`"$data`"" -PassThru
  Start-Sleep 8
  Save-Screen 'window'
  $window.Refresh()
  if ($window.HasExited -or $window.MainWindowTitle -ne 'Lapse') { Fail 'the window did not open' }

  Set-Content "$downloads/holiday photo.png" 'x'
  foreach ($try in 1..30) {
    Start-Sleep -Milliseconds 500
    $popup = [Lapse.Windows]::FindWindowW('LapsePopup', [IntPtr]::Zero)
    if ($popup -ne [IntPtr]::Zero) { break }
  }
  Start-Sleep 1
  Save-Screen 'popup'
  if ($popup -eq [IntPtr]::Zero) { Fail 'no popup for a new file' }

  $seconds = (Get-Process lapse-agent | Measure-Object CPU -Sum).Sum
  Write-Output "::notice::The window and the popup work. Processor time of the background program: $seconds s"
} finally {
  Get-Process Lapse, lapse-agent -ErrorAction Ignore | Stop-Process -Force
  Start-Sleep 1
  Run-Agent @('uninstall')
}
