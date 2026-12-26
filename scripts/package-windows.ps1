param(
    [string]$TargetDir = '',
    [string]$Version = '1.0.0'
)

$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $TargetDir) { $TargetDir = Join-Path $repoRoot 'target' }
$releaseDir = Join-Path $TargetDir 'release'
$distDir = Join-Path $repoRoot 'dist'
$stageDir = Join-Path $distDir "aurex-windows-x64-portable-$Version"
$zipPath = Join-Path $distDir "AUREX-Portable-$Version.zip"
$extensionZipPath = Join-Path $distDir "AUREX-Browser-Extension-$Version.zip"
$extensionStage = Join-Path $distDir 'aurex-browser-extension'
$checksumsPath = Join-Path $distDir 'SHA256SUMS.txt'

New-Item -ItemType Directory -Path $distDir -Force | Out-Null
Get-ChildItem -LiteralPath $distDir -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Extension -in @('.exe', '.zip') -or $_.Name -eq 'SHA256SUMS.txt' } |
    Remove-Item -Force

$exeMappings = @(
    @{ Source = (Join-Path $releaseDir 'aurex.exe'); Dest = 'aurex.exe' },
    @{ Source = (Join-Path $releaseDir 'aurex-native-host.exe'); Dest = 'aurex-native-host.exe' }
)
foreach ($m in $exeMappings) {
    if (-not (Test-Path -LiteralPath $m.Source -PathType Leaf)) {
        throw "Required release binary is missing: $($m.Source)"
    }
}

$files = @(
    'assets/brand/aurex-icon.ico',
    'browser-extension/manifest.json',
    'browser-extension/popup.html',
    'LICENSE',
    'THIRD_PARTY_NOTICES.md',
    'README.md',
    'SECURITY.md',
    'docs/INSTALLATION.md',
    'docs/BROWSER_SETUP.md'
)
foreach ($relativePath in $files) {
    $source = Join-Path $repoRoot $relativePath
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Required release file is missing: $relativePath"
    }
}
$extensionDist = Join-Path $repoRoot 'browser-extension/dist'
if (-not (Test-Path -LiteralPath $extensionDist -PathType Container)) {
    throw 'Required release directory is missing: browser-extension/dist'
}

if (Test-Path -LiteralPath $stageDir) { Remove-Item -LiteralPath $stageDir -Recurse -Force }
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null
foreach ($m in $exeMappings) {
    $destination = Join-Path $stageDir $m.Dest
    New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force | Out-Null
    Copy-Item -LiteralPath $m.Source -Destination $destination -Force
}
foreach ($relativePath in $files) {
    $source = Join-Path $repoRoot $relativePath
    $destination = Join-Path $stageDir $relativePath
    New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force | Out-Null
    Copy-Item -LiteralPath $source -Destination $destination -Force
}
$extensionTarget = Join-Path $stageDir 'browser-extension/dist'
New-Item -ItemType Directory -Path (Split-Path -Parent $extensionTarget) -Force | Out-Null
Copy-Item -LiteralPath $extensionDist -Destination $extensionTarget -Recurse -Force

if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
Compress-Archive -Path (Join-Path $stageDir '*') -DestinationPath $zipPath -CompressionLevel Optimal

if (Test-Path -LiteralPath $extensionZipPath) { Remove-Item -LiteralPath $extensionZipPath -Force }
if (Test-Path -LiteralPath $extensionStage) { Remove-Item -LiteralPath $extensionStage -Recurse -Force }
New-Item -ItemType Directory -Path (Join-Path $extensionStage 'dist') -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $repoRoot 'browser-extension/manifest.json') -Destination $extensionStage
Copy-Item -LiteralPath (Join-Path $repoRoot 'browser-extension/popup.html') -Destination $extensionStage
Copy-Item -Path (Join-Path $extensionDist '*') -Destination (Join-Path $extensionStage 'dist') -Recurse -Force
Compress-Archive -Path (Join-Path $extensionStage '*') -DestinationPath $extensionZipPath -CompressionLevel Optimal
Remove-Item -LiteralPath $extensionStage -Recurse -Force

$isccCommand = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
$isccCandidates = @()
if ($isccCommand) { $isccCandidates += $isccCommand.Source }
$isccCandidates += @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
)
if (${env:ProgramFiles(x86)}) {
    $isccCandidates += (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
}
$isccPath = $isccCandidates | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
if ($isccPath) {
    & $isccPath (Join-Path $repoRoot 'installer/aurex.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup compilation failed with exit code $LASTEXITCODE" }
}

# Automated release privacy gate — fails packaging on any ASCII or UTF-16LE PII/secret leak.
& (Join-Path $PSScriptRoot 'check-release-privacy.ps1') -TargetDir $TargetDir -DistDir $distDir
if ($LASTEXITCODE -ne 0) { throw 'Release privacy check failed.' }

$checksumLines = Get-ChildItem -LiteralPath $distDir -File |
    Where-Object { $_.Extension -in @('.exe', '.zip') } |
    Sort-Object Name |
    ForEach-Object { "$( (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant() )  $($_.Name)" }
Set-Content -LiteralPath $checksumsPath -Value $checksumLines -Encoding ascii
Remove-Item -LiteralPath $stageDir -Recurse -Force
