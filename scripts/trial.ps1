# Installs Boncuk on a Windows where nobody sits, uses it with a mouse, and takes pictures.
# For the machines of GitHub: it moves the pointer and removes nothing afterwards.
$ErrorActionPreference = 'Stop'
$out = New-Item -ItemType Directory -Force target/trial
$hand = Resolve-Path target/debug/examples/hand.exe
# What anyone may read on the page of the run.
function Tell($text) { $text; "::notice::" + "$text".Trim().Replace('%', '%25').Replace("`r", '').Replace("`n", '%0A') }
function Look($name) { & $hand look "$out/$name.png"; & $hand windows | Out-File "$out/$name.txt" }

$setup = Get-ChildItem target/release/bundle/nsis/*-setup.exe | Select-Object -First 1
Tell ("{0}: {1:n1} MB" -f $setup.Name, ($setup.Length / 1MB))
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
Tell ("at rest: {0:n2} % of one core" -f $used)

& $hand key ctrl alt b
Start-Sleep 2; Look '2-shortcut'

# Again, as somebody who has seen the first start, and with a recording. The two times keep
# this machine from being counted as a person, and from updating itself in the middle.
Stop-Process $app; Start-Sleep 2
$data = New-Item -ItemType Directory -Force "$env:APPDATA/com.ramazandogna.boncuk"
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
@{ storySeen = $true; setupSeen = $true; askWhere = $false; countdown = 0; useMicrophone = $false; language = 'en'; lastCheck = $now; lastCount = $now } | ConvertTo-Json | Set-Content "$data/settings.json"
$app = Start-Process $exe -PassThru -RedirectStandardError "$out/errors.txt" -RedirectStandardOutput "$out/output.txt"
Start-Sleep 6; Look '3-hanging'
$before = Used; Start-Sleep 15; $used = ((Used) - $before) / 15 * 100
Tell ("at rest, seen before: {0:n2} % of one core" -f $used)
& $hand key ctrl alt r
Start-Sleep 2; Look '4a-asked'
& $hand key enter
Start-Sleep 7; Look '4-recording'
& $hand key ctrl alt r
Start-Sleep 8; Look '5-recorded'

# A second start must hand over to the first one.
Start-Process $exe; Start-Sleep 3
$count = (Get-Process boncuk).Count
Look '6-second-start'
Get-ChildItem -Recurse "$([Environment]::GetFolderPath('MyDocuments'))/Boncuk" -ErrorAction SilentlyContinue |
  ForEach-Object { "$($_.FullName) $($_.Length)" } | Out-File "$out/files.txt"
Tell ("running: $count`nfiles:`n" + (Get-Content "$out/files.txt" -Raw))
Tell ("said:`n" + (Get-Content "$out/errors.txt" -Raw))
foreach ($at in '2-shortcut', '3-hanging', '4a-asked', '4-recording', '5-recorded') { Tell ("windows at ${at}:`n" + (Get-Content "$out/$at.txt" -Raw)) }
$made = Get-ChildItem -Recurse "$([Environment]::GetFolderPath('MyDocuments'))/Boncuk" -Filter *.mp4 -ErrorAction SilentlyContinue
$ended = $app.HasExited
# Left open, it would keep the step of the run open too.
Get-Process boncuk -ErrorAction SilentlyContinue | Stop-Process
if ($count -ne 1) { throw 'there is more than one Boncuk' }
if ($ended) { throw "Boncuk ended with $($app.ExitCode)" }
if (-not $made) { throw 'there is no recording' }
