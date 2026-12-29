# Installs, uses and removes Blink the way a first-time person would, and fails if anything is
# left behind. For a throwaway Windows machine only: it presses real keys.
param([string]$Setup, [string]$Shots)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Run this on a throwaway machine, not on a PC someone uses.' }
$Setup = (Resolve-Path $Setup).Path
$Shots = (New-Item -ItemType Directory -Force $Shots).FullName
$try = Join-Path $Shots 'try.exe'
& "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" -nologo "-out:$try" "$PSScriptRoot\try.cs"
$script:bad = 0
function Check($what, $ok) { if ($ok) { "ok    $what" } else { "WRONG $what"; $script:bad++ } }
function Shot($name) { & $try do "shot:$Shots\$name.png" }
$app = "$env:LOCALAPPDATA\Programs\Blink"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Blink'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$pictures = "$env:USERPROFILE\Pictures\Blink"

# Waits for a window, puts it on top in a known place and clicks its title bar, as a person would.
function Show($title, $x, $y) { foreach ($i in 1..15) { & $try do "top:$x,$y,$title" "under:$($x+150),$($y+12),$title" "click:$($x+150),$($y+12)" wait:500 | Out-Null; if (-not $LASTEXITCODE) { return } }; "no window $title" }
& $try do key:91+77 wait:1000
Start-Process $Setup; Show 'Blink Setup' 263 166; Shot '1-install'
& $try do key:13 wait:6000; Shot '2-ready'
& $try do key:13 wait:3000; Show 'Blink' 292 230; Shot '3-welcome'
Check 'app is installed' (Test-Path "$app\Blink.exe")
Check 'listed in Windows apps' (Test-Path $key)
Check 'start menu shortcut' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Blink.lnk")
Check 'app is running' ([bool](Get-Process Blink -EA 0))
& $try do key:91+16+83 need:Blink wait:300 key:27 wait:800
Check 'Win+Shift+S opens Blink while the welcome window is open' ($LASTEXITCODE -eq 0)
& $try do "front:Blink" key:13 wait:2500; Shot '4-after-welcome'
Check 'Enter pressed Done' (@(Get-Process Blink).Count -eq 1)
Get-ChildItem "$env:LOCALAPPDATA\Blink" -EA 0 | ForEach-Object { $_.Name; Get-Content $_.FullName }

& $try do key:91+16+83 need:Blink wait:400 key:65 wait:300 drag:200,200,500,380 wait:300 drag:560,200,800,420 wait:300 "shot:$Shots\5-two-boxes.png" key:13 wait:1200
Check 'Win+Shift+S opened Blink, two pictures kept' (@(Get-ChildItem $pictures -EA 0).Count -eq 2)
# Delete in the small window: the top picture of the pile goes to the Recycle Bin, and the others stay.
& $try do key:91+16+83 need:Blink hold:200,300,500,500 drop wait:2000 "shot:$Shots\5a-small.png"
$three = @(Get-ChildItem $pictures -EA 0).Count; $newest = (Get-ChildItem $pictures -EA 0 | Sort-Object LastWriteTime)[-1].FullName
& $try do hover:911,684 wait:300 click:911,684 wait:1500 "shot:$Shots\5a-deleted.png"
Check 'Delete took away only the newest of three pictures' ($three -eq 3 -and @(Get-ChildItem $pictures -EA 0).Count -eq 2 -and -not (Test-Path $newest))
$bin = (New-Object -ComObject Shell.Application).NameSpace(10).Items()
Check 'the deleted picture is in the Recycle Bin' ([bool]($bin | Where-Object { $_.Name -like 'Blink_*' }))
# A single picture: nothing is left to paste.
& $try do click:986,518 wait:800 key:91+16+83 need:Blink hold:200,300,500,500 drop wait:2000 "shot:$Shots\5a-one.png" click:911,684 wait:1500 "shot:$Shots\5a-none.png"
$left = powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; [Windows.Forms.Clipboard]::ContainsImage()"
Check 'a deleted single picture is off the clipboard' (@(Get-ChildItem $pictures -EA 0).Count -eq 2 -and "$left".Trim() -eq 'False')
& $try do key:44 need:Blink wait:300 key:27 wait:500
Check 'Print Screen opened Blink' ($LASTEXITCODE -eq 0)

# The Record button, found from the strip's middle: its place depends on the screen's size.
& $try do hover:300,400 key:44 need:Blink wait:600 "shot:$Shots\5b-tools.png" key:27 wait:500
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT wait:400 drag:200,200,700,500 wait:900 "in:160,32,Blink recording" wait:1500 "shot:$Shots\5c-count.png" wait:3300 hover:500,350 wait:1000 "in:110,32,Blink recording" wait:3000 "shot:$Shots\5c-recorded.png"
Check 'a GIF was recorded' (@(Get-ChildItem $pictures -Filter *.gif -EA 0).Count -eq 1)
Remove-Item "$pictures\*.gif" -EA 0
# Again, as a video, stopped with the same keys that open Blink.
& $try do hover:300,400 key:44 need:Blink wait:600 "shot:$Shots\5d-tools.png" key:27 wait:500
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT2 wait:400 drag:200,200,700,500 wait:900 "in:60,32,Blink recording" wait:5700 "shot:$Shots\5f-bar.png" key:91+16+83 wait:4000 "shot:$Shots\5e-video.png"
$film = @(Get-ChildItem $pictures -Filter *.mp4 -EA 0)
Check 'a video was recorded and stopped with Win+Shift+S' ($film.Count -eq 1 -and $film[0].Length -gt 5000)
Remove-Item "$pictures\*.mp4" -EA 0

Start-Process "$app\Uninstall.exe"; Show 'Blink Uninstall' 263 166; Shot '6-remove'
& $try do key:13 wait:5000; Shot '7-removed'
& $try do key:13 wait:2000
Check 'app is stopped' (-not (Get-Process Blink -EA 0))
Check 'app folder is gone' (-not (Test-Path $app))
Get-ChildItem -Recurse "$env:LOCALAPPDATA\Blink" -EA 0 | ForEach-Object { "left: $($_.FullName)" }
Check 'settings are gone' (-not (Test-Path "$env:LOCALAPPDATA\Blink"))
Check 'no working copies are left' (-not (Test-Path "$env:TEMP\Blink"))
Check 'not listed in Windows apps' (-not (Test-Path $key))
Check 'does not start with Windows' (-not (Get-ItemProperty $run -EA 0).Blink)
Check 'screenshots are kept' (@(Get-ChildItem $pictures -EA 0).Count -eq 2)
& $try do key:91+16+83 need:Blink 
Check 'Win+Shift+S no longer opens Blink' ($LASTEXITCODE -ne 0)
Remove-Item $try
if ($script:bad) { throw "$script:bad checks failed" }
exit 0
