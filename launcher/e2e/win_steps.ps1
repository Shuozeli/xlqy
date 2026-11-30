# Windows half of the launcher E2E, driven step by step over SSH by
# launcher/e2e/run_e2e_windows.sh (which publishes the sites on the Mac).
#   powershell -ExecutionPolicy Bypass -File win_steps.ps1 -Step <name> -Base <url> -Dir <work dir>
param([string]$Step, [string]$Base, [string]$Dir)
$ErrorActionPreference = "Continue"
$CLI = Join-Path $Dir "bin\xlqy-launcher-cli.exe"
$ROOT = Join-Path $Dir "game"
$L = Join-Path $Dir "logs"
New-Item -ItemType Directory -Force $L | Out-Null
function Invoke-Launcher([string[]]$a) {
  $rest = @(if ($a.Count -gt 1) { $a[1..($a.Count - 1)] })
  & $CLI $a[0] --root $ROOT @rest
  "rc=$LASTEXITCODE"
}
$net = @("--base-url", $Base, "--channel", "beta")

switch ($Step) {
  "fresh" {
    Remove-Item -Recurse -Force $ROOT -ErrorAction SilentlyContinue
    $argv = @("install", "--root", $ROOT) + $net + @("--limit-rate", "15000000")
    $p = Start-Process -FilePath $CLI -ArgumentList $argv -PassThru -NoNewWindow `
      -RedirectStandardOutput "$L\killed.txt" -RedirectStandardError "$L\killed.err"
    for ($i = 0; $i -lt 400; $i++) {
      $n = @(Get-ChildItem "$ROOT\staging\blobs\*.xblob" -ErrorAction SilentlyContinue).Count
      if ($n -ge 8) { break }
      Start-Sleep -Milliseconds 250
    }
    Stop-Process -Id $p.Id -Force
    Start-Sleep -Seconds 1
    "killed_with=" + @(Get-ChildItem "$ROOT\staging\blobs\*.xblob").Count
    "fetched_before=" + @(Select-String -Path "$ROOT\logs\launcher.log" -Pattern "^\d+ fetched ").Count
    $t = Measure-Command { Invoke-Launcher (@("install") + $net) | Out-File -Encoding utf8 "$L\install1.txt" }
    Get-Content "$L\install1.txt"
    "resume_secs=" + [int]$t.TotalSeconds
    $dups = Select-String -Path "$ROOT\logs\launcher.log" -Pattern "^\d+ fetched (\S+)" |
      ForEach-Object { $_.Matches[0].Groups[1].Value } | Group-Object | Where-Object Count -gt 1
    "dup_fetches=" + @($dups).Count
    Invoke-Launcher @("verify")
  }
  "launch" {
    $env:XLQY_TEST_OUT = "$L\game-args.txt"
    Remove-Item -Force $env:XLQY_TEST_OUT -ErrorAction SilentlyContinue
    Invoke-Launcher @("launch", "--wait", "--", "--e2e")
    Get-Content $env:XLQY_TEST_OUT
  }
  "install" { Invoke-Launcher (@("install", "--retries", "2", "--backoff-ms", "50") + $net) }
  "fault" {
    $env:XLQY_LAUNCHER_FAULT = $Base.Split("|")[1]
    $net = @("--base-url", $Base.Split("|")[0], "--channel", "beta")
    Invoke-Launcher (@("install") + $net) 2>$null
    Remove-Item Env:XLQY_LAUNCHER_FAULT
    Invoke-Launcher @("status")
    Invoke-Launcher @("recover")
    Invoke-Launcher @("status")
  }
  "status" { Invoke-Launcher @("status"); Invoke-Launcher @("verify") }
  "offline" {
    & $CLI check --root $ROOT --base-url "http://127.0.0.1:9/" --channel beta 2>&1 | Out-Null
    "offline_check_rc=$LASTEXITCODE"
    $env:XLQY_TEST_OUT = "$L\game-args2.txt"
    Invoke-Launcher @("launch", "--wait")
    Get-Content $env:XLQY_TEST_OUT
  }
}
