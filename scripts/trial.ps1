# Installs Boncuk on a Windows where nobody sits, uses it with a mouse, and takes pictures.
# For the machines of GitHub: it moves the pointer and removes nothing afterwards.
$ErrorActionPreference = 'Stop'
$out = New-Item -ItemType Directory -Force target/trial
$hand = Resolve-Path target/debug/examples/hand.exe
function Look($name) { & $hand look "$out/$name.png"; & $hand windows | Out-File "$out/$name.txt" }

$setup = Get-ChildItem target/release/bundle/nsis/*-setup.exe | Select-Object -First 1
"{0}: {1:n1} MB" -f $setup.Name, ($setup.Length / 1MB)
Start-Process $setup -ArgumentList '/S' -Wait
$exe = "$env:LOCALAPPDATA/Boncuk/boncuk.exe"
if (-not (Test-Path $exe)) { throw "it was not installed at $exe" }

$app = Start-Process $exe -PassThru -RedirectStandardError "$out/errors.txt" -RedirectStandardOutput "$out/output.txt"
Start-Sleep 8
Look '1-start'
if ($app.HasExited) { Get-Content "$out/errors.txt"; throw "Boncuk ended with $($app.ExitCode)" }

# At rest it must cost nothing. The web view belongs to it too.
function Used { (Get-Process boncuk, msedgewebview2 -ErrorAction SilentlyContinue | Measure-Object CPU -Sum).Sum }
$before = Used; Start-Sleep 15; $used = ((Used) - $before) / 15 * 100
"at rest: {0:n2} % of one core" -f $used

& $hand key ctrl alt b
Start-Sleep 2; Look '2-shortcut'
& $hand key ctrl alt b
Start-Sleep 2; Look '3-shortcut-again'
& $hand key ctrl alt r
Start-Sleep 9; Look '4-recording'
& $hand key ctrl alt r
Start-Sleep 8; Look '5-recorded'

# A second start must hand over to the first one.
Start-Process $exe; Start-Sleep 3
$count = (Get-Process boncuk).Count
"running: $count"
Look '6-second-start'
Get-ChildItem -Recurse "$([Environment]::GetFolderPath('MyDocuments'))/Boncuk" -ErrorAction SilentlyContinue |
  Select-Object FullName, Length | Format-Table -AutoSize | Out-String -Width 200 | Tee-Object "$out/files.txt"
if ($count -ne 1) { throw 'there is more than one Boncuk' }
if ($app.HasExited) { throw "Boncuk ended with $($app.ExitCode)" }
