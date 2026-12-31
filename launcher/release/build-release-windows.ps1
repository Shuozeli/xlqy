# Release build of the launcher for Windows x64 with the REAL root public key
# embedded. Run on the Windows build host (Rust at D:\rust\cargo). Builds
# only; never signs a manifest, never deploys.
#
#   powershell -ExecutionPolicy Bypass -File build-release-windows.ps1 `
#     -BuildSeq <n> -RootPub <root-ed25519.key.pub> -Src <xlqy-game checkout> -Out <dir>
#
# Copy only the .pub file to this host. Output:
#   <Out>\setup\XLQY-Setup-windows-x64.exe          the download-page Setup
#   <Out>\payload\windows-x64\XLQY Launcher.exe     the `launcher` channel payload:
#     xlqy-dist build --product launcher --platform windows-x64 --build-seq <n> `
#       --input "=<Out>/payload/windows-x64" --launch "XLQY Launcher.exe"
# Both are the same exe: the Setup is the launcher in setup mode (it installs
# to %LOCALAPPDATA%\Programs\XLQY itself and checks WebView2 before any
# window), so no NSIS installer is shipped.
param([Parameter(Mandatory)][int]$BuildSeq, [Parameter(Mandatory)][string]$RootPub,
      [Parameter(Mandatory)][string]$Src, [Parameter(Mandatory)][string]$Out,
      [string]$ExpectRootId = "",
      [string]$DefaultBaseUrl = $env:XLQY_DEFAULT_BASE_URL,
      [string]$DefaultBackupBaseUrl = $env:XLQY_DEFAULT_BACKUP_BASE_URL)
$ErrorActionPreference = "Stop"
# The app icon is not in the repository (tools/app_icon/README.md): copy the
# folder app-icon\out into the checkout.
foreach ($f in "macos\icon.icns", "launcher\32x32.png", "launcher\128x128.png", "launcher\128x128@2x.png", "windows\icon.ico") {
  if (-not (Test-Path -LiteralPath "$Src\app-icon\out\$f")) { throw "no app icon: app-icon\out\$f" }
}
if (-not $RootPub.EndsWith(".pub")) { throw "refusing: $RootPub is not a .pub file" }
if (-not $env:CARGO_HOME) { $env:CARGO_HOME = "D:\rust\cargo" }
if (-not $env:RUSTUP_HOME) { $env:RUSTUP_HOME = "D:\rust\rustup" }
if (Test-Path "$env:CARGO_HOME\bin") { $env:PATH = "$env:CARGO_HOME\bin;$env:PATH" }
$env:CARGO_INCREMENTAL = "0"; $env:PROTOC = "/nonexistent/protoc"
# No build-machine paths (C:\Users\<name>\..., the Cargo registry, rustup) in
# panic and log locations; same mapping as tools/release_rustflags.sh. The
# last matching prefix wins, so the specific ones follow the home directory.
$remap = @()
if ($env:USERPROFILE) { $remap += "--remap-path-prefix=$env:USERPROFILE=/home" }
$remap += "--remap-path-prefix=$env:CARGO_HOME=/cargo", "--remap-path-prefix=$env:RUSTUP_HOME=/rustup",
  "--remap-path-prefix=$((Resolve-Path $Src).Path)=/src"
$env:CARGO_ENCODED_RUSTFLAGS = ($remap -join [char]0x1f)
$env:XLQY_LAUNCHER_ROOT_KEYS = (Resolve-Path $RootPub).Path; $env:XLQY_LAUNCHER_BUILD_SEQ = "$BuildSeq"
if ($DefaultBaseUrl) { $env:XLQY_DEFAULT_BASE_URL = $DefaultBaseUrl }
if ($DefaultBackupBaseUrl) { $env:XLQY_DEFAULT_BACKUP_BASE_URL = $DefaultBackupBaseUrl }
Push-Location "$Src\launcher\crates\xlqy-launcher"
try {
  cargo tauri build --no-bundle --config tauri.app-icon.json
  if ($LASTEXITCODE -ne 0) { throw "cargo tauri build failed ($LASTEXITCODE)" }
} finally { Pop-Location }
$exe = "$Src\launcher\target\release\xlqy-launcher.exe"
$roots = & $exe cli roots 2>&1 | Out-String
Write-Output $roots
if ($ExpectRootId -and ($roots -notmatch "root_key_ids=$ExpectRootId")) { throw "embedded root is not $ExpectRootId" }
if ($roots -notmatch "launcher_build_seq=$BuildSeq\b") { throw "build seq is not $BuildSeq" }
New-Item -ItemType Directory -Force "$Out\setup", "$Out\payload\windows-x64" | Out-Null
Copy-Item -Force $exe "$Out\payload\windows-x64\XLQY Launcher.exe"
Copy-Item -Force $exe "$Out\setup\XLQY-Setup-windows-x64.exe"
Get-Item "$Out\setup\XLQY-Setup-windows-x64.exe" | Select-Object Name, Length
Get-FileHash -Algorithm SHA256 "$Out\setup\XLQY-Setup-windows-x64.exe" | Select-Object Hash
