# Packages k-viewer Windows x64 release archive (.zip + .sha256).
param(
    [switch]$SkipBuild,
    [string]$Version = "0.1.5",
    [string]$OutDir = "dist"
)

$ErrorActionPreference = "Stop"

if (-not $SkipBuild) {
    if ($env:USERPROFILE) {
        $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    }
    cargo build --release --locked --bin k-viewer
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }
}

$exePath = "target\release\k-viewer.exe"
if (-not (Test-Path $exePath)) {
    throw "Release binary not found: $exePath"
}
if (-not (Test-Path "THIRD_PARTY_NOTICES.md")) {
    throw "THIRD_PARTY_NOTICES.md not found. Run scripts/generate-notices.ps1 first."
}

$pkgName = "k-viewer-$Version-windows-x64"
$stageDir = Join-Path $OutDir $pkgName
$zipPath = Join-Path $OutDir "$pkgName.zip"
$shaPath = "$zipPath.sha256"

if (Test-Path $stageDir) { Remove-Item $stageDir -Recurse -Force }
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
if (Test-Path $shaPath) { Remove-Item $shaPath -Force }

New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stageDir "docs") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stageDir "samples") | Out-Null

Copy-Item $exePath (Join-Path $stageDir "k-viewer.exe")
Copy-Item "README.md" (Join-Path $stageDir "README.md")
Copy-Item "LICENSE" (Join-Path $stageDir "LICENSE")
Copy-Item "THIRD_PARTY_NOTICES.md" (Join-Path $stageDir "THIRD_PARTY_NOTICES.md")
Copy-Item "docs\settings.schema.json" (Join-Path $stageDir "docs\settings.schema.json")
Copy-Item "docs\settings.default.json" (Join-Path $stageDir "docs\settings.default.json")
Copy-Item "tests\fixtures\한글 소설.txt" (Join-Path $stageDir "samples\한글 소설.txt")

Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal
$hash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText(
    (Resolve-Path $zipPath).Path + ".sha256",
    "$hash  $([System.IO.Path]::GetFileName($zipPath))`n",
    [System.Text.UTF8Encoding]::new($false)
)

$zipBytes = (Get-Item $zipPath).Length
$zipMiB = [math]::Round($zipBytes / 1MB, 2)
$exeMiB = [math]::Round((Get-Item $exePath).Length / 1MB, 2)
Write-Output "Package: $zipPath ($zipMiB MiB / $zipBytes bytes)"
Write-Output "Binary:  $exeMiB MiB"
Write-Output "SHA256:  $hash"
Write-Output "Contents:"
Get-ChildItem -Recurse -File $stageDir | ForEach-Object {
    $rel = $_.FullName.Substring((Resolve-Path $stageDir).Path.Length + 1)
    Write-Output "  - $rel ($($_.Length) bytes)"
}
