param(
    [string]$Version = "0.1.0",
    [string]$Output = (Join-Path $PSScriptRoot "JiaoLongControl-Rust-GPUI-Release")
)

$ErrorActionPreference = "Stop"
$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path -LiteralPath $cargo)) {
    throw "没有找到 Rust Cargo：$cargo"
}

$rustProject = Join-Path $PSScriptRoot "rust-controlforge"
& $cargo build --release --manifest-path (Join-Path $rustProject "Cargo.toml")
if ($LASTEXITCODE -ne 0) {
    throw "Rust Release 构建失败"
}

if (Test-Path -LiteralPath $Output) {
    Remove-Item -LiteralPath $Output -Recurse -Force
}
New-Item -ItemType Directory -Path $Output | Out-Null
New-Item -ItemType Directory -Path (Join-Path $Output "config") | Out-Null
New-Item -ItemType Directory -Path (Join-Path $Output "Drivers\Blding") | Out-Null
New-Item -ItemType Directory -Path (Join-Path $Output "Drivers\PawnIO") | Out-Null

$exe = Join-Path $rustProject "target\release\jiaolong-control-forge.exe"
$embedIcon = Join-Path $rustProject "embed-icon.ps1"
$icoFile = Join-Path $rustProject "assets\logo.ico"
if ((Test-Path -LiteralPath $embedIcon) -and (Test-Path -LiteralPath $icoFile)) {
    & $embedIcon -ExePath $exe -IcoPath $icoFile
}
Copy-Item -LiteralPath $exe -Destination (Join-Path $Output "JiaoLongControl-Forge.exe")

$assetsOut = Join-Path $Output "assets"
New-Item -ItemType Directory -Path $assetsOut | Out-Null
foreach ($assetName in @("logo_icon.png", "logo.ico", "bg_minimal.jpg", "bg_watermark.jpg", "author_upstream.jpg")) {
    $src = Join-Path $rustProject "assets\$assetName"
    if (Test-Path -LiteralPath $src) {
        Copy-Item -LiteralPath $src -Destination $assetsOut
    }
}

Copy-Item -LiteralPath (Join-Path $PSScriptRoot "JiaoLongControl\Drivers\Blding\JiaoLongDriver64.dll") -Destination (Join-Path $Output "Drivers\Blding")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "JiaoLongControl\Drivers\Blding\JiaoLongDriver64.sys") -Destination (Join-Path $Output "Drivers\Blding")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "JiaoLongControl\Drivers\PawnIO\PawnIO.LICENSE.txt") -Destination (Join-Path $Output "Drivers\PawnIO")

$themesSrc = Join-Path $PSScriptRoot "themes"
if (Test-Path -LiteralPath $themesSrc) {
    $themesOut = Join-Path $Output "config\themes"
    New-Item -ItemType Directory -Path $themesOut | Out-Null
    Copy-Item -Path (Join-Path $themesSrc "*") -Destination $themesOut -Recurse -Force
}

$usage = @(
    "JiaoLongControl-Forge v$Version",
    "",
    "Start: double click JiaoLongControl-Forge.exe",
    "Extreme startup: JiaoLongControl-Forge.exe --extreme-performance",
    "Boot startup: JiaoLongControl-Forge.exe --boot",
    "",
    "Config: config\rust-controlforge.json (generated automatically on first run).",
    "Theme packs: config\themes (choose in Appearance -> Custom theme pack).",
    "Pure native Rust runtime (COM WMI + NVML + NVAPI + WinRT, no .NET/C# bridge required).",
    "Ryzen SMU & Curve Optimizer require PawnIO from https://pawnio.eu/",
    "Fan control may require administrator rights.",
    "",
    "GitHub: https://github.com/gavin364/JiaolongControl-Forge"
)
$usage | Set-Content -LiteralPath (Join-Path $Output "README.txt") -Encoding ASCII

$zipOut = Join-Path $PSScriptRoot "JiaoLongControl-Forge-v$Version.zip"
$setupOut = Join-Path $PSScriptRoot "JiaoLongControl-Forge-Setup-v$Version.exe"
if (Test-Path -LiteralPath $zipOut) { Remove-Item -LiteralPath $zipOut -Force }
Compress-Archive -Path (Join-Path $Output "*") -DestinationPath $zipOut -CompressionLevel Optimal

$payloadPath = Join-Path $rustProject "target\payload.zip"
Copy-Item -LiteralPath $zipOut -Destination $payloadPath -Force
& $cargo build --release --manifest-path (Join-Path $rustProject "Cargo.toml") --features installer --bin jiaolong-installer
if ($LASTEXITCODE -ne 0) {
    throw "安装器构建失败"
}
$installerExe = Join-Path $rustProject "target\release\jiaolong-installer.exe"
if ((Test-Path -LiteralPath $embedIcon) -and (Test-Path -LiteralPath $icoFile)) {
    & $embedIcon -ExePath $installerExe -IcoPath $icoFile
}
Copy-Item -LiteralPath $installerExe -Destination $setupOut -Force

Write-Host "Release directory created: $Output"
Write-Host "Portable ZIP: $zipOut"
Write-Host "Setup Installer: $setupOut"
