# Packs a release build into the zip that releases carry and the hubs' updaters install.
# The exe sits at the top of the zip, which is where the 1.4.0 updater looks for manifold_hub.exe.
# Usage, after `cargo build --release -p manifold-hub`: ./scripts/package.ps1 -Out <zip>
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$Out = [IO.Path]::GetFullPath([IO.Path]::Combine((Get-Location).Path, $Out))
$stage = Join-Path ([IO.Path]::GetTempPath()) "manifold-package-$PID"

Push-Location (Split-Path $PSScriptRoot)
try {
    $exe = 'target/release/manifold_hub.exe'
    if (-not (Test-Path $exe)) { throw "Build the hub first: $exe is missing" }
    $spout = Get-ChildItem 'target/release/build/manifold-hub-*/out/Spout2-*/LICENSE' | Sort-Object LastWriteTime | Select-Object -Last 1
    if (-not $spout) { throw 'The Spout licence is missing from the build output' }

    New-Item -ItemType Directory -Force (Join-Path $stage 'licenses') | Out-Null
    Copy-Item $exe $stage
    Copy-Item 'LICENSE' (Join-Path $stage 'licenses/Manifold-LICENSE.txt')
    Copy-Item $spout.FullName (Join-Path $stage 'licenses/Spout2-LICENSE.txt')
    python (Join-Path $PSScriptRoot 'notices.py') (Join-Path $stage 'licenses/THIRD-PARTY-NOTICES.txt')
    if ($LASTEXITCODE -ne 0) { throw 'Could not write the licence notices' }
    if (Test-Path $Out) { Remove-Item $Out }
    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $Out
} finally {
    if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    Pop-Location
}
Get-Item $Out | Select-Object Name, Length
