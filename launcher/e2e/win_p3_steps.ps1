# Windows half of the Phase 3 E2E, one step per run, started by
# run_e2e_phase3_windows.sh through a one-time scheduled task (so the game
# runs in the logged-in session; its window stays hidden). Real per-user
# locations: %LOCALAPPDATA%\Programs\XLQY, %LOCALAPPDATA%\XLQY, Start menu,
# desktop, HKCU uninstall key. Saves go to <Dir>\save (XLQY_SAVE_DIR).
#   powershell -File win_p3_steps.ps1 -Step <name> -Dir <work dir>
# Reads the base URL from <Dir>\base.txt; writes <Dir>\out\<step>.txt and
# <Dir>\out\<step>.done.
param([string]$Step, [string]$Dir)
$ErrorActionPreference = "Continue"
$Base = (Get-Content "$Dir\base.txt" -Raw).Trim()
$Out = "$Dir\out"; New-Item -ItemType Directory -Force $Out | Out-Null
$Txt = "$Out\$Step.txt"; Remove-Item -Force $Txt, "$Out\$Step.done" -ErrorAction SilentlyContinue
$Inst = "$env:LOCALAPPDATA\Programs\XLQY\XLQY Launcher.exe"
$Data = "$env:LOCALAPPDATA\XLQY"; $Game = "$Data\game"
$Key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\XLQY"
function Say([string]$s) { Add-Content -Encoding utf8 $Txt $s }
function Run([string]$exe, [string[]]$a) {
  $o = & $exe @a 2>&1 | Out-String
  Say $o.Trim(); Say "rc=$LASTEXITCODE"
}
function Lnks { @([Environment]::GetFolderPath("Programs"), [Environment]::GetFolderPath("Desktop")) |
  ForEach-Object { Join-Path $_ "仙侣奇缘2 启动器.lnk" } }

switch ($Step) {
  "setup" {
    if (Test-Path $Inst) { & $Inst cli uninstall --yes | Out-Null; Start-Sleep 4 }
    Remove-Item -Recurse -Force "$Dir\save", $Data -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force "$Dir\Downloads" | Out-Null
    $setup = "$Dir\Downloads\XLQY-Setup.exe"
    Copy-Item -Force "$Dir\launchers\1\XLQY Launcher.exe" $setup
    Set-Content -Path $setup -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
    Say ("setup_motw=" + [bool](Get-Item $setup -Stream Zone.Identifier -ErrorAction SilentlyContinue))
    $t = Measure-Command { Run $setup @("cli", "setup", "--base-url", $Base, "--channel", "beta") }
    Say ("setup_secs=" + [int]$t.TotalSeconds)
    Say ("installed_exists=" + (Test-Path $Inst))
    Say ("installed_motw=" + [bool](Get-Item $Inst -Stream Zone.Identifier -ErrorAction SilentlyContinue))
    Say ("shortcuts=" + @(Lnks | Where-Object { Test-Path $_ }).Count)
    $lnk = (New-Object -ComObject WScript.Shell).CreateShortcut((Lnks)[0])
    Say ("shortcut_target_ok=" + ($lnk.TargetPath -eq $Inst))
    $k = Get-ItemProperty $Key -ErrorAction SilentlyContinue
    Say ("reg_display=" + $k.DisplayName); Say ("reg_uninstall=" + $k.UninstallString)
    Run $Inst @("cli", "roots"); Run $Inst @("cli", "status", "--root", $Game)
  }
  "play" {
    $env:XLQY_HIDE_WINDOW = "1"; $env:XLQY_LOG_CONSOLE = "1"; $env:XLQY_TEST_QUIT = "1"
    $env:XLQY_SAVE_DIR = "$Dir\save"; $env:XLQY_TEST_ACCOUNT = "w3e2e"
    $env:XLQY_TEST_PASSWORD = "e2e-pass"; $env:XLQY_TEST_CHAR = "云游侠"
    $glog = "$Out\game.log"; Remove-Item -Force $glog, "$glog.err" -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $Inst -ArgumentList @("cli", "launch", "--root", "`"$Game`"") -PassThru `
      -RedirectStandardOutput $glog -RedirectStandardError "$glog.err" -WindowStyle Hidden
    for ($i = 0; $i -lt 240; $i++) { if ((Get-Content $glog -Raw -ErrorAction SilentlyContinue) -match "holding in-use lock") { break }; Start-Sleep -Milliseconds 500 }
    Remove-Item -Force "$Game\state\running" -ErrorAction SilentlyContinue
    Run $Inst @("cli", "status", "--root", $Game)
    $o = & $Inst cli launch --root $Game 2>&1 | Out-String; Say "second_launch_rc=$LASTEXITCODE"
    $o = & $Inst cli uninstall --yes 2>&1 | Out-String; Say "uninstall_while_playing_rc=$LASTEXITCODE"
    for ($i = 0; $i -lt 300; $i++) {
      $s = & $Inst cli status --root $Game 2>&1 | Out-String
      if ($s -match "running=\[\]") { break }; Start-Sleep 1
    }
    Say ("after_quit_running_empty=" + ($s -match "running=\[\]"))
    Start-Sleep 2
    $g = Get-Content $glog -Raw -Encoding utf8
    Say ("lock_line=" + ($g -match [regex]::Escape("holding in-use lock $Game\versions\1\.inuse")))
    Say ("map_loaded=" + ($g -match "\[map\] .*loaded")); Say ("quit_chosen=" + ($g -match "test: choosing"))
    Say ("saved=" + ($g -match "saved")); Say ("content_from_install=" + ($g -match [regex]::Escape("[shell] content: $Game\versions\1\content")))
    Say ("save_files=" + @(Get-ChildItem "$Dir\save" -ErrorAction SilentlyContinue).Count)
  }
  { $_ -like "selfupdate*" } {
    Run $Inst @("cli", "self-update", "--restart")
    for ($i = 0; $i -lt 40; $i++) { if (-not (Test-Path ($Inst -replace '\.exe$', '.old.exe'))) { break }; Start-Sleep -Milliseconds 250 }
    Say ("old_exe_left=" + (Test-Path ($Inst -replace '\.exe$', '.old.exe')))
    Say ("post_update_logged=" + [bool](Select-String -Path "$Data\launcher\logs\launcher.log" -Pattern "post-update: running build" -Quiet))
    Run $Inst @("cli", "roots")
  }
  "replay" { Run $Inst @("cli", "self-update"); Run $Inst @("cli", "roots") }
  "toonew" { Run $Inst @("cli", "continue-install"); Run $Inst @("cli", "status", "--root", $Game) }
  "uninstall" {
    Run $Inst @("cli", "uninstall", "--yes")
    Start-Sleep 6
    Say ("exe_left=" + (Test-Path $Inst)); Say ("app_dir_left=" + (Test-Path (Split-Path $Inst)))
    Say ("data_left=" + (Test-Path $Data)); Say ("log_dir_left=" + (Test-Path "$Data\logs")); Say ("shortcuts_left=" + @(Lnks | Where-Object { Test-Path $_ }).Count)
    Say ("reg_left=" + (Test-Path $Key)); Say ("save_files=" + @(Get-ChildItem "$Dir\save" -ErrorAction SilentlyContinue).Count)
  }
}
Set-Content "$Out\$Step.done" "done"
