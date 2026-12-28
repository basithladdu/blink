# Installs the Store package on a throwaway Windows machine with a one-off certificate, uses it,
# and removes it again.
param([string]$Exe, [string]$Version, [string]$Shots)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Run this on a throwaway machine, not on a PC someone uses.' }
$Shots = (New-Item -ItemType Directory -Force $Shots).FullName
$try = Join-Path $env:TEMP 'try.exe'
& "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" -nologo "-out:$try" "$PSScriptRoot\try.cs"
$script:bad = 0
function Check($what, $ok) { if ($ok) { "ok    $what" } else { "WRONG $what"; $script:bad++ } }
function Shot($name) { & $try do "shot:$Shots\$name.png" }

$plain = "$Shots\Blink-Store-unsigned.msix"
& "$PSScriptRoot\..\packaging\windows\store\pack.ps1" -Exe $Exe -Out $plain -Version $Version
$signed = "$env:TEMP\Blink-test.msix"
Copy-Item $plain $signed
$cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=Blink test' -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
Export-Certificate $cert -FilePath "$env:TEMP\blink.cer" | Out-Null
Import-Certificate "$env:TEMP\blink.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Select-Object -Last 1
& $signtool sign /fd SHA256 /sha1 $cert.Thumbprint $signed
if ($LASTEXITCODE) { throw 'signing failed' }

Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
Add-AppxPackage $signed
$package = Get-AppxPackage WEDEVIT.BlinkTest
Check 'package is installed' ([bool]$package)
$data = "$env:LOCALAPPDATA\Packages\$($package.PackageFamilyName)"
Start-Process "shell:AppsFolder\$($package.PackageFamilyName)!Blink"; Start-Sleep 8; Shot 'store-1-welcome'
Check 'app is running' ([bool](Get-Process Blink -EA 0))
& $try do key:91+16+83 need:Blink
Check 'Win+Shift+S is left to Windows until switched on' ($LASTEXITCODE -ne 0)
& $try do key:27 wait:800
Shot 'store-2-before-done'
Get-Process Blink -EA 0 | Where-Object MainWindowTitle | ForEach-Object { $_.CloseMainWindow() | Out-Null }; Start-Sleep 3
$pictures = "$env:USERPROFILE\Pictures\Blink"
$before = @(Get-ChildItem $pictures -EA 0).Count
& $try do key:17+44 need:Blink wait:400 drag:200,200,500,380 wait:400 "shot:$Shots\store-3-box.png" key:13 wait:2500 "shot:$Shots\store-4-after.png"
Check 'Ctrl+Print Screen kept a picture' (@(Get-ChildItem $pictures -EA 0).Count -eq $before + 1)
Check 'settings are in the package folder' (Test-Path "$data\LocalState\Blink\settings.txt")
Check 'no settings outside the package' (-not (Test-Path "$env:LOCALAPPDATA\Blink"))
Get-Content "$data\LocalState\Blink\settings.txt" -EA 0
Start-Process "shell:AppsFolder\$($package.PackageFamilyName)!Blink"; Start-Sleep 3; Shot 'store-5-second-start'

Get-Process Blink -EA 0 | Stop-Process -Force
Remove-AppxPackage $package.PackageFullName; Start-Sleep 3
Check 'package is gone' (-not (Get-AppxPackage WEDEVIT.BlinkTest))
Check 'its settings are gone' (-not (Test-Path "$data\LocalState\Blink"))
if ($script:bad) { throw "$script:bad checks failed" }
exit 0
