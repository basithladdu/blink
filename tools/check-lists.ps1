# Installs Blink with Winget and with Scoop from our own files, and removes it again. For a clean
# Windows machine only. The address with the version in it is not live yet, so the live one stands in.
$ErrorActionPreference = 'Continue'; $script:bad = 0
function Check($name, $good) { if ($good) { "ok    $name" } else { "WRONG $name"; $script:bad++ } }
$winget = "$env:TEMP\blink-files"; Copy-Item "$PSScriptRoot\..\packaging\winget" $winget -Recurse
Get-ChildItem $winget | ForEach-Object { (Get-Content $_ -Raw) -replace 'Blink-Setup-[\d.]+\.exe', 'Blink-Setup.exe' | Set-Content $_ }
winget --version
winget settings --enable LocalManifestFiles | Out-Null
winget validate --manifest $winget; Check 'winget says the files are right' ($LASTEXITCODE -eq 0)
# Files from a source that Winget does not know are treated like any download, so Windows may ask
# first. Then it is tried again with our website trusted, as Winget does for its own list.
function Install { Start-Process winget -PassThru -NoNewWindow -ArgumentList 'install', '--manifest', $winget, '--silent', '--accept-package-agreements', '--accept-source-agreements', '--disable-interactivity' }
$run = Install; $null = $run.Handle; $asked = -not $run.WaitForExit(40000)
if ($asked) {
  Get-Process | Where-Object MainWindowTitle | ForEach-Object { "window: $($_.ProcessName): $($_.MainWindowTitle)" }
  Add-Type -AssemblyName System.Drawing, System.Windows.Forms; New-Item shots -ItemType Directory -Force | Out-Null
  $all = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $pic = New-Object Drawing.Bitmap $all.Width, $all.Height
  [Drawing.Graphics]::FromImage($pic).CopyFromScreen(0, 0, 0, 0, $pic.Size); $pic.Save("$PWD\shots\asked.png")
  Stop-Process $run -Force; Get-Process *Blink* | Stop-Process -Force
  $zone = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings\ZoneMap\Domains\wedevit.in\blink'
  New-Item $zone -Force | Out-Null; New-ItemProperty $zone https -Value 2 -PropertyType DWord -Force | Out-Null
  $run = Install; $null = $run.Handle; $done = $run.WaitForExit(60000); if (-not $done) { Stop-Process $run -Force }
}
"Windows asked first: $asked"
Check 'winget installs it' ($run.HasExited -and $run.ExitCode -eq 0)
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Blink'; $folder = (Get-ItemProperty $key -EA 0).InstallLocation
Check 'the app is there' ($folder -and (Test-Path "$folder\Blink.exe")); (Get-Item "$folder\Blink.exe" -EA 0).VersionInfo.ProductVersion
Get-Process Blink -EA 0 | Stop-Process -Force; Start-Sleep 1
# In the installer since the version after 0.10.0.
if (-not (Get-ItemProperty $key -EA 0).QuietUninstallString) { Set-ItemProperty $key QuietUninstallString "`"$folder\Uninstall.exe`" /S" }
winget uninstall --id WEDEVIT.Blink --silent --accept-source-agreements --disable-interactivity; if ($LASTEXITCODE) { winget uninstall --name Blink --exact --silent --accept-source-agreements --disable-interactivity }
for ($i = 0; $i -lt 20 -and (Test-Path $key); $i++) { Start-Sleep 1 }
Check 'winget removes it' (-not (Test-Path $key))
# Does our website let Scoop in? Cloudflare may stop programs that come from a data centre.
foreach ($name in 'curl/8', 'Scoop/1.0 (+http://scoop.sh/) PowerShell/7.4 (Windows NT 10.0; Win64; x64; Core)', 'winget-cli') {
  "$(curl.exe -s -o NUL -r 0-10 -A $name -D "$env:TEMP\head.txt" -w '%{http_code}' https://blink.wedevit.in/Blink-Setup.exe) for $name $(Select-String -Path "$env:TEMP\head.txt" -Pattern 'cf-mitigated|^server' | ForEach-Object Line)"
}
Invoke-RestMethod get.scoop.sh -OutFile "$env:TEMP\scoop.ps1"; & "$env:TEMP\scoop.ps1" -RunAsAdmin
$env:Path += ";$env:USERPROFILE\scoop\shims"
(Get-Content "$PSScriptRoot\..\packaging\scoop\blink.json" -Raw) -replace 'https://blink.wedevit.in/Blink-Setup-[\d.]+\.exe#', 'http://127.0.0.1:8790/Blink-Setup.exe#' | Set-Content "$env:TEMP\blink.json"
$server = Start-Process python -PassThru -WindowStyle Hidden -ArgumentList '-m', 'http.server', '8790', '--bind', '127.0.0.1', '--directory', (Resolve-Path "$PSScriptRoot\..\landing\public").Path; Start-Sleep 2
scoop install "$env:TEMP\blink.json"; $app = "$env:USERPROFILE\scoop\apps\blink\current"
Get-ChildItem $app | Select-Object Name, Length | Format-Table | Out-String
Check 'scoop installs it' (Test-Path "$app\Blink.exe"); (Get-Item "$app\Blink.exe" -EA 0).VersionInfo.ProductVersion
scoop uninstall blink; Stop-Process $server -Force; Check 'scoop removes it' (-not (Test-Path "$app\Blink.exe"))
if ($script:bad) { exit 1 }
