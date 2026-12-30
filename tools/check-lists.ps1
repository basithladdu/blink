# Installs Blink with Winget and with Scoop from our own files, and removes it again. For a clean
# Windows machine only. The address with the version in it is not live yet, so the live one stands in.
$ErrorActionPreference = 'Continue'; $script:bad = 0
function Check($name, $good) { if ($good) { "ok    $name" } else { "WRONG $name"; $script:bad++ } }
$winget = "$env:TEMP\winget"; Copy-Item "$PSScriptRoot\..\packaging\winget" $winget -Recurse
Get-ChildItem $winget | ForEach-Object { (Get-Content $_ -Raw) -replace 'Blink-Setup-[\d.]+\.exe', 'Blink-Setup.exe' | Set-Content $_ }
winget --version
winget settings --enable LocalManifestFiles | Out-Null
winget validate --manifest $winget; Check 'winget says the files are right' ($LASTEXITCODE -eq 0)
winget install --manifest $winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity; Check 'winget installs it' ($LASTEXITCODE -eq 0)
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Blink'; $folder = (Get-ItemProperty $key -EA 0).InstallLocation
Check 'the app is there' ($folder -and (Test-Path "$folder\Blink.exe")); (Get-Item "$folder\Blink.exe" -EA 0).VersionInfo.ProductVersion
Get-Process Blink -EA 0 | Stop-Process -Force; Start-Sleep 1
winget uninstall --id WEDEVIT.Blink --silent --disable-interactivity; if ($LASTEXITCODE) { winget uninstall --name Blink --exact --silent --disable-interactivity }
for ($i = 0; $i -lt 20 -and (Test-Path $key); $i++) { Start-Sleep 1 }
Check 'winget removes it' (-not (Test-Path $key))
Invoke-RestMethod get.scoop.sh -OutFile "$env:TEMP\scoop.ps1"; & "$env:TEMP\scoop.ps1" -RunAsAdmin
$env:Path += ";$env:USERPROFILE\scoop\shims"
(Get-Content "$PSScriptRoot\..\packaging\scoop\blink.json" -Raw).Replace('Blink-Setup-0.10.0.exe#', 'Blink-Setup.exe#') | Set-Content "$env:TEMP\blink.json"
scoop install "$env:TEMP\blink.json"; $app = "$env:USERPROFILE\scoop\apps\blink\current"
Get-ChildItem $app | Select-Object Name, Length | Format-Table | Out-String
Check 'scoop installs it' (Test-Path "$app\Blink.exe"); (Get-Item "$app\Blink.exe" -EA 0).VersionInfo.ProductVersion
scoop uninstall blink; Check 'scoop removes it' (-not (Test-Path "$app\Blink.exe"))
if ($script:bad) { exit 1 }
