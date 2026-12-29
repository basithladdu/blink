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
# Waits for a window, puts it on top in a known place and clicks its title bar, as a person would.
function Show($title, $x, $y) { foreach ($i in 1..15) { & $try do "top:$x,$y,$title" "under:$($x+150),$($y+12),$title" "click:$($x+150),$($y+12)" wait:500 | Out-Null; if (-not $LASTEXITCODE) { return } }; "no window $title" }
& $try do key:91+77 wait:1000

$plain = "$Shots\Blink-Store-unsigned.msix"
& "$PSScriptRoot\..\packaging\windows\store\pack.ps1" -Exe $Exe -Out $plain -Version $Version
$signed = "$env:TEMP\Blink-test.msix"
Copy-Item $plain $signed
$cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=Blink test' -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
Export-Certificate -Cert $cert -FilePath "$env:TEMP\blink.cer" | Out-Null
Import-Certificate "$env:TEMP\blink.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Select-Object -Last 1
& $signtool sign /fd SHA256 /sha1 $cert.Thumbprint $signed
if ($LASTEXITCODE) { throw 'signing failed' }

Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
Add-AppxPackage $signed
$package = Get-AppxPackage WEDEVIT.BlinkTest
Check 'package is installed' ([bool]$package)
$data = "$env:LOCALAPPDATA\Packages\$($package.PackageFamilyName)"
Start-Process "shell:AppsFolder\$($package.PackageFamilyName)!Blink"; Start-Sleep 4; Show 'Blink' 292 230; Shot 'store-1-welcome'
Check 'app is running' ([bool](Get-Process Blink -EA 0))
& $try do key:91+16+83 need:Blink
Check 'Win+Shift+S is left to Windows until switched on' ($LASTEXITCODE -ne 0)
& $try do key:27 wait:800
Show 'Blink' 292 230
# The first switch of the welcome window, on a 1024 x 768 screen.
& $try do "under:692,424,Blink" click:692,424 wait:800 "shot:$Shots\store-2-switched-on.png" key:91+16+83 need:Blink wait:300 key:27 wait:800
Check 'Win+Shift+S opens Blink once switched on' ($LASTEXITCODE -eq 0)
& $try do "under:692,504,Blink" click:692,504 wait:2500 "shot:$Shots\store-2b-login-on.png"
$task = "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$($package.PackageFamilyName)\Blink"
Check 'Start at login is on in Windows' ((Get-ItemProperty $task -EA 0).State -eq 2)
& $try do "under:692,504,Blink" click:692,504 wait:1500 "front:Blink" key:13 wait:2500
Check 'Start at login is off again in Windows' ((Get-ItemProperty $task -EA 0).State -ne 2)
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
