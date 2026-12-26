param(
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
Copy-Item -LiteralPath $exe -Destination (Join-Path $Output "JiaoLongControl-Rust-GPUI.exe")

$assetsOut = Join-Path $Output "assets"
New-Item -ItemType Directory -Path $assetsOut | Out-Null
foreach ($assetName in @("logo_icon.png", "logo.ico", "bg_minimal.jpg", "bg_watermark.jpg", "author_upstream.jpg")) {
    $src = Join-Path $rustProject "assets\$assetName"
    if (Test-Path -LiteralPath $src) {
        Copy-Item -LiteralPath $src -Destination $assetsOut
    }
}

$dotnet = Get-Command dotnet -ErrorAction SilentlyContinue
if (-not $dotnet) {
    throw "CPU 电压与封装功耗遥测需要 .NET SDK 8 来打包传感器模块。请安装 .NET 8 SDK 后重新运行。"
}
$sensorProject = Join-Path $rustProject "sensor-bridge\JiaoLongSensorBridge.csproj"
$sensorOutput = Join-Path $rustProject "target\sensor-bridge-publish"
& $dotnet.Source publish $sensorProject --configuration Release --runtime win-x64 --self-contained true --output $sensorOutput
if ($LASTEXITCODE -ne 0) {
    throw "CPU 传感器模块打包失败"
}
Copy-Item -LiteralPath (Join-Path $sensorOutput "JiaoLongSensorBridge.exe") -Destination $Output
Copy-Item -LiteralPath (Join-Path $rustProject "sensor-bridge\NOTICE.txt") -Destination (Join-Path $Output "THIRD-PARTY-NOTICES.txt")

Copy-Item -LiteralPath (Join-Path $PSScriptRoot "JiaoLongControl\Drivers\Blding\JiaoLongDriver64.dll") -Destination (Join-Path $Output "Drivers\Blding")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "JiaoLongControl\Drivers\Blding\JiaoLongDriver64.sys") -Destination (Join-Path $Output "Drivers\Blding")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot "JiaoLongControl\Drivers\PawnIO\PawnIO.LICENSE.txt") -Destination (Join-Path $Output "Drivers\PawnIO")

$usage = @(
    "JiaoLongControl-Forge (Rust + GPUI) v0.1.0",
    "",
    "Start: double click JiaoLongControl-Rust-GPUI.exe",
    "Extreme startup: JiaoLongControl-Rust-GPUI.exe --extreme-performance",
    "Boot startup: JiaoLongControl-Rust-GPUI.exe --boot",
    "",
    "Config: config\rust-controlforge.json (generated automatically on first run).",
    "CPU sensor bridge JiaoLongSensorBridge.exe supplies voltage, temperature and package power telemetry.",
    "Ryzen SMU & Curve Optimizer require PawnIO from https://pawnio.eu/",
    "Fan control may require administrator rights.",
    "",
    "GitHub: https://github.com/BlueDragonNightSAMA/JiaolongControl-Forge"
)
$usage | Set-Content -LiteralPath (Join-Path $Output "README.txt") -Encoding ASCII

Write-Host "Release directory created: $Output"
