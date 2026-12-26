# Runs a command and, when it fails, puts the end of what it said on the public page of the
# run. The full log of GitHub is only for people who signed in.
$ErrorActionPreference = 'Continue'
$program, $rest = $args
& $program @rest 2>&1 | ForEach-Object { "$_" } | Tee-Object -Variable said
$code = $LASTEXITCODE
if ($code) {
  $end = ($said | Select-Object -Last 60) -join "`n"
  if ($end.Length -gt 3500) { $end = $end.Substring($end.Length - 3500) }
  "::error::" + $end.Replace('%', '%25').Replace("`r", '').Replace("`n", '%0A')
  exit $code
}
