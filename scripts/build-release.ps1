param(
    [string]$CertThumbprint = $env:DIRECTSYNC_SIGN_THUMBPRINT,
    [string]$TimestampServer = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

$env:Path = "$env:USERPROFILE\.cargo\bin;C:\TDM-GCC-64\bin;$env:Path"
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
$env:RUSTFLAGS = "-C link-self-contained=yes"

Write-Host "Running Rust core & CLI E2E test suite..." -ForegroundColor Cyan
Push-Location $RepoRoot
cargo +stable-x86_64-pc-windows-gnu test --offline --features usb
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Pop-Location

Write-Host "Building standalone NSIS Windows installer..." -ForegroundColor Cyan
Push-Location (Join-Path $RepoRoot "apps\desktop")
.\node_modules\.bin\tauri.cmd build --bundles nsis --ci -- --offline
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Pop-Location

$ReleaseExe = Join-Path $RepoRoot "apps\desktop\src-tauri\target\release\directsync-desktop.exe"
$SetupExe = Join-Path $RepoRoot "apps\desktop\src-tauri\target\release\bundle\nsis\DirectSync_0.1.0_x64-setup.exe"

if (-not [string]::IsNullOrWhiteSpace($CertThumbprint)) {
    $SignTool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $SignTool) {
        $SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending |
            Select-Object -First 1
    } else {
        $SignTool = Get-Item $SignTool.Source
    }

    if (-not $SignTool) {
        throw "signtool.exe not found in PATH or Windows Kits 10 bin directory."
    }

    Write-Host "Signing release binaries with Authenticode thumbprint $CertThumbprint..." -ForegroundColor Cyan
    & $SignTool.FullName sign /fd SHA256 /tr $TimestampServer /td SHA256 /sha1 $CertThumbprint $ReleaseExe $SetupExe
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} else {
    Write-Host "No -CertThumbprint / DIRECTSYNC_SIGN_THUMBPRINT provided; leaving binaries unsigned." -ForegroundColor Yellow
}

Write-Host "Build complete:" -ForegroundColor Green
Write-Host "  Desktop EXE:   $ReleaseExe"
Write-Host "  NSIS Setup:    $SetupExe"
