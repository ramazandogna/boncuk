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

# Again, as somebody who has seen the first start, and with a recording.
Stop-Process $app; Start-Sleep 2
$data = New-Item -ItemType Directory -Force "$env:APPDATA/com.ramazandogna.boncuk"
'{ "storySeen": true, "setupSeen": true, "askWhere": false, "countdown": 0, "clipboard": true, "useMicrophone": false, "language": "en" }' | Set-Content "$data/settings.json"
$null = New-Item -ItemType Directory -Force "$data/clipboard"
'[{"id":3,"kind":"text","text":"first"},{"id":2,"kind":"text","text":"second"},{"id":1,"kind":"text","text":"third"}]' | Set-Content "$data/clipboard/clips.json"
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

# The clipboard: open it over another app, choose with the arrows, and Enter pastes there.
$wrong = @()
$typed = "$out/typed.txt"
$other = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList '-STA', '-File', (Resolve-Path scripts/trial-field.ps1), $typed
Start-Sleep 5
# The windows of Boncuk that are wide enough to be the panel, the clipboard or the settings.
function Open { @(& $hand windows | Where-Object { $_ -match '^"Boncuk" -?\d+ -?\d+ (\d+)' -and [int]$Matches[1] -ge 400 }).Count }
& $hand key ctrl alt v
Start-Sleep 3; Look '7-clipboard'
if ((Open) -ne 1) { $wrong += 'the clipboard did not open' }
# The recording from before was copied, so it is the first in the list.
& $hand key down; & $hand key down; & $hand key up; & $hand key down; Start-Sleep 1
& $hand key enter; Start-Sleep 2; Look '8-pasted'
$text = if (Test-Path $typed) { [IO.File]::ReadAllText($typed) } else { '' }
Tell "pasted: '$text'"
if ($text -ne 'second') { $wrong += "Enter pasted '$text' and not 'second'" }
if ((Open) -ne 0) { $wrong += 'the clipboard stayed after Enter' }

# A picture of the screen, the way Windows takes it, is the newest in the list.
& $hand key alt print; Start-Sleep 3
$first = (Get-Content "$data/clipboard/clips.json" -Raw | ConvertFrom-Json)[0]
Tell "after Alt+Print: $($first.kind) $($first.width) x $($first.height)"
if ($first.kind -ne 'picture') { $wrong += 'a picture of the screen did not come into the clipboard' }

# The panel and the clipboard take turns.
& $hand key ctrl alt v; Start-Sleep 2; & $hand key ctrl alt b; Start-Sleep 2; Look '8b-panel'
if ((Open) -ne 1) { $wrong += 'the clipboard stayed under the panel' }
& $hand key ctrl alt b; Start-Sleep 2

# A click on another app closes whatever is open.
foreach ($one in 'v', 'b') {
  & $hand key ctrl alt $one; Start-Sleep 2
  $before = Open
  & $hand click 60 650; Start-Sleep 2
  Tell "ctrl alt ${one}: $before open, $(Open) after a click elsewhere"
  if ($before -ne 1 -or (Open) -ne 0) { $wrong += "ctrl alt $one did not open, or a click elsewhere did not close it" }
}

# The bead steps back while the other app fills the display.
Look '9-beside'; & $hand key f11; Start-Sleep 2; Look '10-covered'; & $hand key f11; Start-Sleep 2; Look '11-beside'
Stop-Process $other -ErrorAction SilentlyContinue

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
if ($wrong) { throw ($wrong -join '; ') }
