<#
.SYNOPSIS
Builds Kho Anh (and Krokiet) for Windows x64 with all 8 pinned ONNX AI models (SigLIP2 + buffalo_l),
DirectML GPU runtime, optional ffmpeg/ffprobe for video poster frames, and packages a single-file
Inno Setup installer + portable zip in dist/.
#>
param(
    [string]$ModelsDir = "",
    [string]$FfmpegDir = "",
    [string]$OutDir = "",
    [switch]$SkipTests,
    [switch]$DownloadModels
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
if (-not $OutDir) {
    $OutDir = Join-Path $RepoRoot "dist"
}
$StageDir = Join-Path $RepoRoot "target\windows-stage"

function Invoke-Checked {
    param([string]$Label, [scriptblock]$Command)
    & $Command
    if ($LASTEXITCODE -ne 0) {
        throw "$Label failed with exit code $LASTEXITCODE"
    }
}

Write-Host "==> Building Svelte UI..."
Push-Location (Join-Path $RepoRoot "kho_anh\ui")
try {
    Invoke-Checked "pnpm install" { pnpm install --frozen-lockfile }
    Invoke-Checked "pnpm check" { pnpm run check }
    Invoke-Checked "pnpm build" { pnpm run build }
} finally {
    Pop-Location
}

if (-not $SkipTests) {
    Write-Host "==> Running workspace tests for Kho Anh crates..."
    Push-Location $RepoRoot
    try {
        Invoke-Checked "cargo test" {
            cargo test -p kho_anh_ml -p kho_anh_iphone -p kho_anh_backup -p kho_anh_server -p kho_anh
        }
    } finally {
        Pop-Location
    }
}

Write-Host "==> Building release binaries (kho_anh.exe + krokiet.exe)..."
Push-Location $RepoRoot
try {
    Invoke-Checked "cargo build kho_anh" {
        cargo build --release -p kho_anh --features kho_anh/custom-protocol
    }
    Invoke-Checked "cargo build krokiet" {
        cargo build --release -p krokiet
    }
} finally {
    Pop-Location
}

if (Test-Path $StageDir) {
    Remove-Item -Recurse -Force $StageDir
}
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "models") | Out-Null
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$ReleaseDir = Join-Path $RepoRoot "target\release"
Copy-Item (Join-Path $ReleaseDir "kho_anh.exe") $StageDir
Get-ChildItem -Path $ReleaseDir -Filter "*.dll" -File -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item $_.FullName $StageDir
}

if ($FfmpegDir -and (Test-Path $FfmpegDir)) {
    foreach ($tool in @("ffmpeg.exe", "ffprobe.exe")) {
        $src = Join-Path $FfmpegDir $tool
        if (Test-Path $src) {
            Copy-Item $src $StageDir
        }
    }
}

if ($ModelsDir -and (Test-Path $ModelsDir)) {
    Write-Host "==> Staging pre-downloaded AI models from $ModelsDir..."
    foreach ($repo in @("ViT-B-16-SigLIP2__webli", "buffalo_l")) {
        $srcRepo = Join-Path $ModelsDir $repo
        if (-not (Test-Path $srcRepo)) {
            throw "Missing model folder: $srcRepo"
        }
        Copy-Item -Recurse -Force $srcRepo (Join-Path $StageDir "models\$repo")
    }
} elseif ($DownloadModels) {
    Write-Host "==> Downloading and verifying pinned AI models from Hugging Face..."
    $env:KHO_ANH_MODELS_DIR = (Join-Path $StageDir "models")
    Push-Location $RepoRoot
    try {
        cargo test --release -p kho_anh_ml --test download -- --ignored --nocapture
    } finally {
        Pop-Location
        Remove-Item Env:\KHO_ANH_MODELS_DIR -ErrorAction SilentlyContinue
    }
} else {
    throw "Provide -ModelsDir pointing to ViT-B-16-SigLIP2__webli and buffalo_l, or pass -DownloadModels."
}

$RequiredFiles = @(
    "ViT-B-16-SigLIP2__webli\config.json",
    "ViT-B-16-SigLIP2__webli\visual\preprocess_cfg.json",
    "ViT-B-16-SigLIP2__webli\visual\model.onnx",
    "ViT-B-16-SigLIP2__webli\textual\tokenizer.json",
    "ViT-B-16-SigLIP2__webli\textual\tokenizer_config.json",
    "ViT-B-16-SigLIP2__webli\textual\model.onnx",
    "buffalo_l\detection\model.onnx",
    "buffalo_l\recognition\model.onnx"
)
foreach ($rel in $RequiredFiles) {
    $full = Join-Path (Join-Path $StageDir "models") $rel
    if (-not (Test-Path $full)) {
        throw "Bundled AI model file missing: $full"
    }
}

$KrokietExe = Join-Path $ReleaseDir "krokiet.exe"
if (Test-Path $KrokietExe) {
    Copy-Item $KrokietExe (Join-Path $OutDir "Krokiet-kho-anh-windows-x64.exe") -Force
}

$IsccCandidates = @(
    (Join-Path $env:LOCALAPPDATA "Programs\Inno Setup 6\ISCC.exe"),
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
)
$Iscc = $IsccCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $Iscc) {
    throw "Inno Setup 6 (ISCC.exe) not found."
}

$IssPath = Join-Path $PSScriptRoot "kho_anh.iss"
Write-Host "==> Building Windows installer with Inno Setup..."
& $Iscc "/DStageDir=$StageDir" "/DOutDir=$OutDir" $IssPath
if ($LASTEXITCODE -ne 0) {
    throw "ISCC failed with exit code $LASTEXITCODE"
}

Write-Host "==> Done! Output in $OutDir"
Get-ChildItem $OutDir | Format-Table Name, Length, LastWriteTime -AutoSize
