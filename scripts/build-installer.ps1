$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

try {
    $KeyPath = Join-Path $env:USERPROFILE ".tauri\smills.key"
    if (Test-Path $KeyPath) {
        $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -Raw $KeyPath).Trim()
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
    }

    npm run tauri build
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $NsisDir = Join-Path $RootDir "src-tauri\target\release\bundle\nsis"
    $NsisExe = Get-ChildItem -Path $NsisDir -Filter "Smills_*_x64-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $NsisExe) {
        throw "NSIS installer not found in $NsisDir"
    }

    $PayloadDir = Join-Path $RootDir "installer\payload"
    New-Item -ItemType Directory -Force -Path $PayloadDir | Out-Null
    Copy-Item -Path $NsisExe.FullName -Destination (Join-Path $PayloadDir "smills-nsis-setup.exe") -Force

    Push-Location (Join-Path $RootDir "installer")
    try {
        npx tauri build --no-bundle
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    } finally {
        Pop-Location
    }

    $DistDir = Join-Path $RootDir "dist"
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
    $BuiltSetup = Join-Path $RootDir "installer\target\release\smills-setup.exe"
    $FinalSetup = Join-Path $DistDir "Smills-Windows.exe"
    Copy-Item -Path $BuiltSetup -Destination $FinalSetup -Force
    Write-Host "Built custom installer: $FinalSetup"
} finally {
    Pop-Location
}
