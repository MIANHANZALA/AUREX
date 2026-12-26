param(
    [string]$TargetDir = '',
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
$tempDir = if ($env:TEMP) { $env:TEMP } else { [System.IO.Path]::GetTempPath().TrimEnd('\') }

$prefixes = @(
    "--remap-path-prefix=$cargoHome=/cargo",
    "--remap-path-prefix=$rustupHome=/rustup",
    "--remap-path-prefix=$($env:USERPROFILE)=/user",
    "--remap-path-prefix=$repoRoot=/aurex",
    "--remap-path-prefix=$tempDir=/tmp"
)
# Also remap lowercase/forward-slash forms commonly emitted by rustc / deps on Windows.
foreach ($pair in @(
    @($cargoHome, '/cargo'),
    @($rustupHome, '/rustup'),
    @($env:USERPROFILE, '/user'),
    @($repoRoot, '/aurex'),
    @($tempDir, '/tmp')
)) {
    $src = $pair[0]
    if ($src) {
        $fwd = $src.Replace('\', '/')
        if ($fwd -ne $src) { $prefixes += "--remap-path-prefix=$fwd=$($pair[1])" }
    }
}

$rustFlags = (($prefixes | Select-Object -Unique) -join ' ') + ' -C link-arg=/PDBALTPATH:%_PDB%'
$env:RUSTFLAGS = $rustFlags
Write-Output "AUREX_RELEASE_RUSTFLAGS=$rustFlags"

$cargoArgs = @('build', '--release')
if ($Offline) { $cargoArgs += '--offline' }
if ($TargetDir) {
    New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null
    $cargoArgs += @('--target-dir', $TargetDir)
}

Push-Location $repoRoot
try {
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}
