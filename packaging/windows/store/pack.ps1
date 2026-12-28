# Makes the Microsoft Store package from a finished Blink.exe. Needs the Windows SDK, which
# GitHub's Windows machines have. The Store signs it, so it is not signed here.
param(
  [Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Out, [Parameter(Mandatory)][string]$Version,
  # From Partner Center: Product identity. These stand-ins are only for our own test.
  [string]$Name = 'WEDEVIT.BlinkTest', [string]$Publisher = 'CN=Blink test',
  # The name reserved in Partner Center, exactly.
  [string]$Title = 'Blink'
)
$ErrorActionPreference = 'Stop'
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $sdk) { throw 'The Windows SDK is missing.' }
$sdk = $sdk.DirectoryName
$dir = Join-Path ([IO.Path]::GetTempPath()) "blink-store-$PID"
New-Item -ItemType Directory $dir | Out-Null
Copy-Item $Exe "$dir\Blink.exe"
Copy-Item "$PSScriptRoot\..\..\..\LICENSE" "$dir\LICENSE.txt"
Copy-Item "$PSScriptRoot\Assets" $dir -Recurse
# 0.4.0 becomes 1.4.0.0: the Store refuses a version that starts with 0.
$v = [version]$Version
$four = '{0}.{1}.{2}.0' -f ($v.Major + 1), $v.Minor, $v.Build
$xml = (Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw).Replace('@NAME@', $Name).Replace('@PUBLISHER@', $Publisher).Replace('@VERSION@', $four).Replace('@TITLE@', $Title)
[IO.File]::WriteAllText("$dir\AppxManifest.xml", $xml)
& "$sdk\makepri.exe" createconfig /cf "$dir\..\blink-$PID.xml" /dq en-US /o | Out-Null
& "$sdk\makepri.exe" new /pr $dir /cf "$dir\..\blink-$PID.xml" /mn "$dir\AppxManifest.xml" /of "$dir\resources.pri" /o | Out-Null
if ($LASTEXITCODE) { throw 'makepri failed' }
& "$sdk\makeappx.exe" pack /d $dir /p $Out /o
if ($LASTEXITCODE) { throw 'makeappx failed' }
