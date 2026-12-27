$ErrorActionPreference = 'Stop'

$target = 'kattosaurus@23.95.238.118'
$remoteDirectory = '/home/kattosaurus/cdn/catstrolith/binaries'
$releaseDate = Get-Date -Format 'dd.MM.yyyy'
$releaseName = "Catstrolith-$releaseDate.exe"
$releasePath = Join-Path $PSScriptRoot "target\release\catstrolith.exe"
$previousReleaseDate = $env:CATSTROLITH_RELEASE_DATE

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo was not found. Install Rust and add cargo to PATH.'
}
if (-not (Get-Command ssh -ErrorAction SilentlyContinue) -or
    -not (Get-Command scp -ErrorAction SilentlyContinue)) {
    throw 'OpenSSH client tools ssh and scp are required and must be on PATH.'
}

Push-Location $PSScriptRoot
try {
    $env:CATSTROLITH_RELEASE_DATE = $releaseDate
    cargo build --release --bin catstrolith
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo build failed with exit code $LASTEXITCODE."
    }

    if (-not (Test-Path -LiteralPath $releasePath -PathType Leaf)) {
        throw "Build succeeded but the executable was not found: $releasePath"
    }

    ssh $target "mkdir -p '$remoteDirectory'"
    if ($LASTEXITCODE -ne 0) {
        throw 'Could not create or access the remote release directory.'
    }

    scp -- $releasePath "${target}:$remoteDirectory/$releaseName"
    if ($LASTEXITCODE -ne 0) {
        throw "Upload failed for $releaseName."
    }

    ssh $target "cd '$remoteDirectory' && printf '%s\n' '$releaseName' > latest.txt.tmp && mv latest.txt.tmp latest.txt"
    if ($LASTEXITCODE -ne 0) {
        throw 'The executable was uploaded, but latest.txt could not be updated.'
    }

    Write-Host "Deployed $releaseName to ${target}:$remoteDirectory"
}
finally {
    if ($null -eq $previousReleaseDate) {
        Remove-Item Env:CATSTROLITH_RELEASE_DATE -ErrorAction SilentlyContinue
    } else {
        $env:CATSTROLITH_RELEASE_DATE = $previousReleaseDate
    }
    Pop-Location
}
