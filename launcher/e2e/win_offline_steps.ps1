# Windows half of the offline-bundle E2E (run_e2e_offline_windows.sh), one
# step per call over SSH (CLI only, no window). Everything installs under
# <Dir>\home* via XLQY_INSTALL_BASE. Under an overridden base setup registers
# its own HKCU ...\Uninstall\XLQY-test-<hash> key and never touches the real
# XLQY key; that key is still exported first and restored at the end as a guard.
#   powershell -File win_offline_steps.ps1 -Step <prep|offline|corrupt|update|cleanup> -Dir <work dir>
# Reads <Dir>\base.txt (reachable origin) and <Dir>\bundle.zip; prints key=value lines.
param([string]$Step, [string]$Dir)
$ErrorActionPreference = "Continue"
$Base = (Get-Content "$Dir\base.txt" -Raw).Trim()
$Dead = "http://127.0.0.1:9/"
$Key = "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\XLQY"
function Say([string]$s) { Write-Output $s }
function Run([string]$exe, [string[]]$a) {
  $o = & $exe @a 2>&1 | Out-String
  Say $o.Trim(); Say "rc=$LASTEXITCODE"
}
function Home([string]$name) {
  $env:XLQY_INSTALL_BASE = "$Dir\$name"
  $script:Inst = "$Dir\$name\Applications\XLQY Launcher.exe"
  $script:Game = "$Dir\$name\Data\game"
}
function Hashes([string]$root) {
  Get-ChildItem -Recurse -File $root | Sort-Object FullName | ForEach-Object { (Get-FileHash -Algorithm SHA256 $_.FullName).Hash } | Out-String
}
function Unpack([string]$to) {
  Remove-Item -Recurse -Force $to -ErrorAction SilentlyContinue
  Expand-Archive -Path "$Dir\bundle.zip" -DestinationPath $to
  $setup = Get-ChildItem -Recurse -Filter XLQY-Setup.exe $to | Select-Object -First 1
  # As if downloaded from a QQ group: Mark-of-the-Web on the Setup.
  Set-Content -Path $setup.FullName -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
  return $setup.FullName
}

switch ($Step) {
  "prep" {
    Remove-Item -Force "$Dir\uninstall-key.reg" -ErrorAction SilentlyContinue
    reg export $Key "$Dir\uninstall-key.reg" /y 2>$null | Out-Null
    Say ("saved_key=" + (Test-Path "$Dir\uninstall-key.reg"))
  }
  "offline" {
    Home "home"
    Remove-Item -Recurse -Force "$Dir\home" -ErrorAction SilentlyContinue
    $setup = Unpack "$Dir\x"
    Say ("setup=" + $setup)
    Say ("setup_motw=" + [bool](Get-Item $setup -Stream Zone.Identifier -ErrorAction SilentlyContinue))
    $payload = Join-Path (Split-Path $setup) "xlqy-payload"
    $before = Hashes $payload
    $t0 = Get-Date
    Run $setup @("cli", "setup", "--base-url", $Dead, "--fetch-attempts", "1")
    Say ("setup_secs=" + [int]((Get-Date) - $t0).TotalSeconds)
    Say ("installed_exists=" + (Test-Path $Inst))
    Say ("installed_motw=" + [bool](Get-Item $Inst -Stream Zone.Identifier -ErrorAction SilentlyContinue))
    Say ("payload_unchanged=" + ($before -eq (Hashes $payload)))
    Say ("blob_cache_left=" + (Test-Path "$Game\staging\blobs"))
    $v = & $Inst cli verify --root $Game 2>&1 | Out-String
    Say ("verify_" + (($v -split "`n") | Where-Object { $_ -like "bad=*" } | Select-Object -First 1).Trim())
  }
  "corrupt" {
    Home "home2"
    Remove-Item -Recurse -Force "$Dir\home2" -ErrorAction SilentlyContinue
    $setup = Unpack "$Dir\x2"
    $blob = Get-ChildItem -Recurse -File (Join-Path (Split-Path $setup) "xlqy-payload\v1\blobs") |
      Where-Object { $_.Length -gt 4MB } | Select-Object -First 1
    $fs = [System.IO.File]::Open($blob.FullName, "Open", "ReadWrite")
    $fs.Position = 1000; $fs.Write([byte[]](88, 88, 88, 88), 0, 4); $fs.Close()
    Run $setup @("cli", "setup", "--base-url", $Base)
    $v = & $Inst cli verify --root $Game 2>&1 | Out-String
    Say ("verify_" + (($v -split "`n") | Where-Object { $_ -like "bad=*" } | Select-Object -First 1).Trim())
    $u = & $Inst cli uninstall --yes 2>&1 | Out-String
    Start-Sleep 3
  }
  "update" {
    Home "home"
    Run $Inst @("cli", "install", "--root", $Game, "--base-url", $Base, "--channel", "beta")
    $v = & $Inst cli verify --root $Game 2>&1 | Out-String
    Say ("verify_" + (($v -split "`n") | Where-Object { $_ -like "bad=*" } | Select-Object -First 1).Trim())
  }
  "cleanup" {
    Home "home"
    if (Test-Path $Inst) { & $Inst cli uninstall --yes 2>&1 | Out-String | Out-Null; Start-Sleep 4 }
    Say ("home_left=" + (Test-Path "$Dir\home\Data"))
    reg delete $Key /f 2>$null | Out-Null
    if (Test-Path "$Dir\uninstall-key.reg") { reg import "$Dir\uninstall-key.reg" 2>$null | Out-Null }
    Say ("key_restored=" + [bool](reg query $Key 2>$null))
    Remove-Item -Recurse -Force "$Dir\x", "$Dir\x2", "$Dir\home", "$Dir\home2" -ErrorAction SilentlyContinue
  }
}
