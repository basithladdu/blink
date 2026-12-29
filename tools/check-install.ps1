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
# A busy GIF, over a window full of noise, made small enough with More.
$noise = @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form -Property @{ Text = 'noise'; TopMost = $true; FormBorderStyle = 'None'; StartPosition = 'Manual'; Bounds = (New-Object Drawing.Rectangle 200, 200, 500, 300) }
$r = New-Object Random; $looks = 1..6 | ForEach-Object { $b = New-Object Drawing.Bitmap 500, 300; $d = $b.LockBits((New-Object Drawing.Rectangle 0, 0, 500, 300), 'WriteOnly', 'Format32bppRgb'); $n = New-Object byte[] 600000; $r.NextBytes($n); [Runtime.InteropServices.Marshal]::Copy($n, 0, $d.Scan0, 600000); $b.UnlockBits($d); $b }
$script:i = 0; $p = New-Object Windows.Forms.PictureBox -Property @{ Dock = 'Fill'; Image = $looks[0] }; $f.Controls.Add($p)
$t = New-Object Windows.Forms.Timer -Property @{ Interval = 100 }; $t.Add_Tick({ $script:i++; $p.Image = $looks[$script:i % 6] }); $t.Start()
[Windows.Forms.Application]::Run($f)
'@
$noise | Set-Content "$env:TEMP\noise.ps1"; $busy = Start-Process powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-File', "$env:TEMP\noise.ps1" -PassThru; Start-Sleep 5
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT wait:400 drag:210,210,690,490 wait:900 "in:160,32,Blink recording" wait:7500 hover:500,350 wait:500 "in:110,32,Blink recording" wait:6000 "shot:$Shots\5g-busy.png"
Stop-Process $busy -Force -EA 0
& $try do click:942,684 wait:900 "shot:$Shots\5g-menu.png" key:40 wait:200 key:13 wait:12000 "shot:$Shots\5g-small.png"
Get-ChildItem $pictures -Filter *.gif | ForEach-Object { "gif: $($_.Name) $($_.Length)" }
$fits = @(Get-ChildItem $pictures -Filter '*under 2 MB.gif')
Check 'a GIF over 2 MB was made to fit under 2 MB' ($fits.Count -eq 1 -and $fits[0].Length -lt 2000000 -and [bool](Get-ChildItem $pictures -Filter *.gif | Where-Object { $_.Length -gt 2000000 }))
Remove-Item "$pictures\*.gif" -EA 0
# Again, as a video, stopped with the same keys that open Blink.
& $try do hover:300,400 key:44 need:Blink wait:600 "shot:$Shots\5d-tools.png" key:27 wait:500
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT2 wait:400 drag:200,200,700,500 wait:900 "in:60,32,Blink recording" wait:5700 "shot:$Shots\5f-bar.png" key:91+16+83 wait:4000 "shot:$Shots\5e-video.png"
$film = @(Get-ChildItem $pictures -Filter *.mp4 -EA 0)
Check 'a video was recorded and stopped with Win+Shift+S' ($film.Count -eq 1 -and $film[0].Length -gt 5000)
# How long a recording is, in seconds, as Explorer says it.
function Long($file) { $s = New-Object -ComObject Shell.Application; $s.Namespace($file.DirectoryName).ParseName($file.Name).ExtendedProperty('System.Media.Duration') / 1e7 }
# Cut it: press Cut, drag the right end to the middle, press Enter.
$before = Long $film[0]
& $try do click:731,684 wait:2500 "shot:$Shots\5l-cut.png" drag:804,502,512,502 wait:1500 "shot:$Shots\5l-dragged.png" key:13 wait:6000 "shot:$Shots\5l-done.png"
$cut = @(Get-ChildItem $pictures -Filter *.mp4 | Where-Object { $_.FullName -ne $film[0].FullName })
$after = if ($cut.Count) { Long $cut[0] } else { 0 }; "video: $before s, cut to $after s"
Check 'a video was cut to half and the whole one stayed' ($cut.Count -eq 1 -and (Test-Path $film[0].FullName) -and [Math]::Abs($after - $before / 2) -lt 0.3)
Remove-Item "$pictures\*.mp4" -EA 0
# This PC has no camera: Blink says so, and still records. Only while the bar has a Camera button.
if (Select-String -Quiet "$PSScriptRoot\..\src\chrome.rs" -Pattern 'CAMERA_READY: bool = true') {
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT2 wait:400 drag:200,200,700,500 wait:900 "in:655,32,Blink recording" wait:2500 "shot:$Shots\5m-camera.png" "in:60,32,Blink recording" wait:5700 key:91+16+83 wait:4000
Check 'a video was recorded after there was no camera' (@(Get-ChildItem $pictures -Filter *.mp4 -EA 0).Count -eq 1)
Remove-Item "$pictures\*.mp4" -EA 0
}

# A window of our own to look at: slides that change by themselves, a wide sheet, or a button.
$scene = @'
param($kind)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form -Property @{ Text = 'scene'; TopMost = $true; FormBorderStyle = 'None'; StartPosition = 'Manual'; BackColor = 'White'; Bounds = (New-Object Drawing.Rectangle 150, 150, 700, 400) }
if ($kind -eq 'slides') {
  $l = New-Object Windows.Forms.Label -Property @{ Dock = 'Fill'; Font = (New-Object Drawing.Font 'Segoe UI', 30); Text = "Slide 1`nWater comes first" }; $f.Controls.Add($l); $script:n = 0
  $t = New-Object Windows.Forms.Timer -Property @{ Interval = 5000 }; $t.Add_Tick({ $script:n++; if ($script:n -eq 3) { $l.Text = "Slide 2`nThen the soil and the sun" } elseif ($script:n -eq 4) { $l.Text = "Slide 3`nLast of all the harvest" } }); $t.Start()
} else {
  $g = New-Object Windows.Forms.DataGridView -Property @{ Dock = 'Fill'; RowHeadersVisible = $false; AllowUserToAddRows = $false; ScrollBars = 'Both'; AllowUserToResizeColumns = $false }
  foreach ($c in 1..24) { [void]$g.Columns.Add("c$c", "Month $c"); $g.Columns[$c - 1].Width = 70 + 13 * ($c % 5) }
  foreach ($r in 1..12) { [void]$g.Rows.Add([object[]](1..24 | ForEach-Object { "$($r * 100 + $_ * 7)" })) }
  # As a spreadsheet does it: the wheel, tilted, goes by whole columns.
  Add-Type -ReferencedAssemblies System.Windows.Forms -TypeDefinition 'public class Tilt : System.Windows.Forms.IMessageFilter { public System.Windows.Forms.DataGridView G; public bool PreFilterMessage(ref System.Windows.Forms.Message m) { if (m.Msg != 0x20e) return false; int d = (short)((long)m.WParam >> 16); int at = G.FirstDisplayedScrollingColumnIndex + (d > 0 ? 1 : -1); if (at >= 0 && at < G.ColumnCount) G.FirstDisplayedScrollingColumnIndex = at; return true; } }'
  $tilt = New-Object Tilt; $tilt.G = $g; [Windows.Forms.Application]::AddMessageFilter($tilt); $f.Controls.Add($g)
}
[Windows.Forms.Application]::Run($f)
'@
$scene | Set-Content "$env:TEMP\scene.ps1"
function Scene($kind) { Start-Process powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-File', "$env:TEMP\scene.ps1", $kind -PassThru; Start-Sleep 5 }
function New-Shots { @(Get-ChildItem $pictures -Filter *.png | Where-Object { $_.FullName -notin $script:had }) }
function Copies($files, $name) { $n = 0; foreach ($file in $files) { Copy-Item $file.FullName "$Shots\$name-$n.png"; $n++ } }
function Size($file) { $i = [Drawing.Image]::FromFile($file.FullName); "$($i.Width)x$($i.Height)"; $i.Dispose() }
Add-Type -AssemblyName System.Drawing
# Every slide: three slides, three pictures. The box is drawn a little inside the window.
$script:had = @(Get-ChildItem $pictures).FullName; $show = Scene 'slides'
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT wait:400 drag:160,160,840,540 wait:900 "in:290,32,Blink recording" wait:3300 hover:900,300 wait:15000 key:91+16+83 wait:3500 "shot:$Shots\5h-slides.png"
$new = @(New-Shots); "slides: $($new.Count) $($new | ForEach-Object { Size $_ })"; Copies $new 'slide'
Check 'every slide was taken once' ($new.Count -eq 3)
Stop-Process $show -Force -EA 0
# Every click: two clicks and a double click inside the box, one outside it.
$script:had = @(Get-ChildItem $pictures).FullName; $show = Scene 'sheet'
& $try do key:44 need:Blink wait:400 click:$env:RECORD_AT wait:400 drag:160,160,840,540 wait:900 "in:388,32,Blink recording" wait:3500 click:300,300 wait:900 click:500,360 wait:900 click:600,250 wait:60 click:600,250 wait:900 click:900,100 wait:700 key:91+16+83 wait:3500 "shot:$Shots\5i-clicks.png"
$new = @(New-Shots); "clicks: $($new.Count) $($new | ForEach-Object { Size $_ })"; Copies $new 'click'
Check 'every click inside the box was taken once' ($new.Count -eq 3)
# A wide sheet, with Shift held on the Long page tool: every column in one picture.
$script:had = @(Get-ChildItem $pictures).FullName
& $try do key:44 need:Blink wait:400 "shot:$Shots\5j-strip.png" click:$env:LONG_AT wait:400 "shot:$Shots\5j-hint.png" down:16 drag:152,152,848,530 up:16 wait:25000 "shot:$Shots\5j-wide.png"
$new = @(New-Shots); "wide: $($new.Count) $($new | ForEach-Object { Size $_ })"; Copies $new 'wide'
$wide = if ($new.Count -eq 1) { [int]((Size $new[0]) -split 'x')[0] } else { 0 }
# 24 columns are 2314 dots wide.
Check 'a wide sheet became one picture' ($wide -gt 2250 -and $wide -lt 2360)
# Find a word: Ctrl + F on the capture screen. "Month 23" is on the sheet once.
& $try do key:44 need:Blink wait:400 key:17+70 wait:1500 "shot:$Shots\5k-ask.png" "front:Find a word on the screen" key:77 key:79 key:78 key:84 key:72 key:32 key:50 key:51 key:13 wait:5000 "shot:$Shots\5k-found.png" click:900,100 wait:700 "shot:$Shots\5k-gone.png"
$frame = { param($file) $b = [Drawing.Bitmap]::FromFile($file); $n = 0; for ($x = 152; $x -lt 848; $x++) { for ($y = 152; $y -lt 545; $y++) { $p = $b.GetPixel($x, $y); if ($p.R -eq 255 -and $p.G -eq 184 -and $p.B -eq 28) { $n++ } } }; $b.Dispose(); $n }
$there = & $frame "$Shots\5k-found.png"; $gone = & $frame "$Shots\5k-gone.png"; "frame dots: $there, after a click: $gone"
# Four times more: it must answer every time. A slow answer is seen in the second picture.
$answers = 1..4 | ForEach-Object {
  & $try do wait:1500 key:44 need:Blink wait:400 key:17+70 wait:1500 "front:Find a word on the screen" key:77 key:79 key:78 key:84 key:72 key:32 key:50 key:51 key:13 wait:700 "shot:$Shots\5k-soon$_.png" wait:4300 "shot:$Shots\5k-again$_.png" wait:5000 "shot:$Shots\5k-late$_.png" click:900,100 wait:700 | Out-Null
  $n = & $frame "$Shots\5k-again$_.png"; "frame dots, time $($_ + 1): $n, later: $(& $frame "$Shots\5k-late$_.png")" | Out-Host; $n
}
Check 'the word was found every time' (@($answers | Where-Object { $_ -gt 60 }).Count -eq 4)
Check 'a word on the screen got a frame, and a click took it away' ($there -gt 60 -and $gone -eq 0)
Stop-Process $show -Force -EA 0
# What the clipboard says about size, for Outlook and Word.
$dots = powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; `$d = [Windows.Forms.Clipboard]::GetDataObject(); `$s = `$d.GetData('DeviceIndependentBitmap'); if (`$s) { `$b = `$s.ToArray(); [BitConverter]::ToInt32(`$b, 24) }"
"dots a metre on the clipboard: $dots"
& $try do click:986,518 wait:800
Get-ChildItem $pictures | Sort-Object LastWriteTime | Select-Object -Skip 2 | Remove-Item

# Paste it, and don't keep the file: the last choice under More.
$log = Join-Path $Shots 'pasted.txt'; $box = Start-Process $try -ArgumentList 'target', $log -PassThru; Start-Sleep 3
$before = @(Get-ChildItem $pictures).Count
& $try do click:200,200 wait:500 "shot:$Shots\6a-box.png" key:91+16+83 need:Blink hold:200,300,500,500 drop wait:2000 click:978,684 wait:900 key:38 wait:300 "shot:$Shots\6a-menu.png" key:13 wait:2500 "shot:$Shots\6a-pasted.png"
Get-Content $log -EA 0
Check 'pasted without keeping the file' ((Test-Path $log) -and (Get-Content $log -Raw) -match 'pictures=1' -and @(Get-ChildItem $pictures).Count -eq $before)
# Drag a picture from the corner into another program, after a recording was cut.
& $try do key:91+16+83 need:Blink hold:200,300,500,500 drop wait:2500 "under:800,250,Blink paste test" pull:750,583,800,250 wait:1500 "shot:$Shots\6a-dragged.png"
Get-Content $log -EA 0 | Select-String dropped
Check 'a picture was dragged into another program' ((Get-Content $log -Raw) -match 'dropped: .*\.png')
Stop-Process $box -Force -EA 0

# Pictures with words in them, and one that is 40 days old.
Add-Type -AssemblyName System.Drawing
function Picture($name, $words) { $b = New-Object Drawing.Bitmap 700, 220; $d = [Drawing.Graphics]::FromImage($b); $d.Clear('White'); $d.DrawString($words, (New-Object Drawing.Font 'Segoe UI', 26), [Drawing.Brushes]::Black, 20, 70); $d.Dispose(); $b.Save("$pictures\$name"); $b.Dispose() }
Picture 'Blink_words1.png' 'Invoice for Sharma Traders'; Picture 'Blink_words2.png' 'Milk and bread'; Picture 'Blink_old.png' 'Old'; Picture 'mine.png' 'My own picture'
(Get-Item "$pictures\Blink_old.png").LastWriteTime = (Get-Date).AddDays(-40); (Get-Item "$pictures\mine.png").LastWriteTime = (Get-Date).AddDays(-40)
& $try do key:91+16+83 need:Blink hold:200,300,500,500 drop wait:2500
Check 'old screenshots stay until the person switches it on' (Test-Path "$pictures\Blink_old.png")
$set = "$env:LOCALAPPDATA\Blink\settings.txt"; (Get-Content $set) -replace '^tidy off$', 'tidy on' | Set-Content $set
& $try do key:91+16+83 need:Blink hold:200,300,500,500 drop wait:3500
Check 'an old screenshot went to the Recycle Bin, and the person''s own picture stayed' (-not (Test-Path "$pictures\Blink_old.png") -and (Test-Path "$pictures\mine.png") -and [bool]((New-Object -ComObject Shell.Application).NameSpace(10).Items() | Where-Object { $_.Name -like 'Blink_old*' }))
# The gallery finds a picture by its words.
& $try do key:91+16+83 need:Blink wait:400 key:71 wait:3500 "front:Blink gallery" "shot:$Shots\6b-gallery.png" key:83 key:72 key:65 key:82 key:77 key:65 wait:9000 "shot:$Shots\6b-found.png" key:27 wait:1500 "shot:$Shots\6b-all.png"
$words = Get-Content "$env:LOCALAPPDATA\Blink\words.txt" -EA 0; $words | ForEach-Object { "words: $($_.Split('\')[-1])" }
Check 'the gallery read the words in the pictures' ([bool]($words -match 'sharma') -and [bool]($words -match 'milk'))
Get-Process Blink | Where-Object { $_.MainWindowTitle -eq 'Blink gallery' } | Stop-Process
Get-ChildItem $pictures | Sort-Object LastWriteTime -Descending | Where-Object { $_.Name -match 'words|mine' } | Remove-Item
Get-ChildItem $pictures | Sort-Object LastWriteTime | Select-Object -Skip 2 | Remove-Item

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
