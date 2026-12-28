# Takes the Store's pictures of the real app on a throwaway Windows machine, over made-up content.
param([string]$Setup, [string]$Samples, [string]$Shots)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Run this on a throwaway machine, not on a PC someone uses.' }
Set-DisplayResolution -Width 1920 -Height 1080 -Force
$Shots = (New-Item -ItemType Directory -Force $Shots).FullName
$Samples = (Resolve-Path $Samples).Path
$try = Join-Path $env:TEMP 'try.exe'
& "$env:windir\Microsoft.NET\Framework64\v4.0.30319\csc.exe" -nologo "-out:$try" "$PSScriptRoot\try.cs"
& $try do key:91+77 wait:1000
$blink = "$env:LOCALAPPDATA\Programs\Blink\Blink.exe"
Start-Process (Resolve-Path $Setup).Path '/S' -Wait
if (-not (Get-Process Blink -EA 0)) { Start-Process $blink }
Start-Sleep 6
& $try do "shot:$Shots\p0-welcome.png" "front:Blink" key:13 wait:1500
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
Start-Process $edge "--no-first-run --kiosk `"file:///$($Samples.Replace('\','/'))/demo.html`" --edge-kiosk-type=fullscreen --user-data-dir=$env:TEMP\edge"
Start-Sleep 12
$K = 'key:44', 'need:Blink', 'wait:500'
# 4: a recording and its card, before any box is remembered: "Same area" would move the buttons.
& $try do hover:300,400 $K click:1124,40 wait:500 drag:100,130,900,900 wait:900 "in:160,32,Blink recording" wait:900 path:300,300,700,400,500,700 wait:500 "in:110,32,Blink recording" wait:3500 "shot:$Shots\p4-film.png"
# 1: the frozen screen, with a window about to be picked. 2: a box with its buttons.
& $try do hover:640,560 $K "shot:$Shots\p1-tools.png" key:27 wait:600
& $try do hover:640,560 $K key:27 wait:300 key:44 need:Blink wait:300 hold:100,130,760,660 wait:300 "shot:$Shots\p2-box.png" drop wait:1800 hover:1000,1040 wait:400 "shot:$Shots\p3-picture.png"
# Several pictures for the gallery and the pile.
foreach ($box in '110,550,350,640', '1000,150,1790,670', '120,420,700,740', '1200,200,1600,600') { & $try do hover:300,400 key:44 need:Blink wait:300 "drag:$box" wait:300 key:13 wait:1500 }
# 5: the gallery.
& $try do hover:300,400 key:44 need:Blink wait:300 key:71 wait:3500 "top:554,240,Blink gallery" wait:800 "shot:$Shots\p5-gallery.png"
Get-Process Blink | Sort-Object StartTime | Select-Object -Skip 1 | Stop-Process -Force
# 6: drawing on a picture. 7: private details covered.
$one = Start-Process $blink "`"$Samples\code.png`"" -PassThru; Start-Sleep 7
& $try do "top:300,80,Blink" wait:800 "front:Blink" key:52 wait:300 pull:900,330,650,392 wait:300 key:53 wait:300 pull:512,440,960,524 wait:400 key:27 wait:300 hover:1400,980 wait:300 "shot:$Shots\p6-editor.png"
$one | Stop-Process -Force
$two = Start-Process $blink "`"$Samples\feat.png`"" -PassThru; Start-Sleep 7
& $try do "top:300,80,Blink" wait:800 "front:Blink" key:55 wait:500 click:1010,204 wait:4000 hover:1400,980 wait:300 "shot:$Shots\p7-hide.png"
$two | Stop-Process -Force
exit 0
