$ErrorActionPreference = 'Stop'

$configPath = Join-Path $PSScriptRoot 'gravel.properties'

function Show-Usage {
    Write-Host @'
Usage: ./build.ps1 <function> [options]

Functions:
  build       Build the release executable (no run, no deploy)
  check       Run cargo check (compile errors only, no executable)
  test        Run cargo test
  run         Close the app if it is open, then run it
  deploy      Build and upload to the server
  configure   Change or show the settings in gravel.properties

build, run and deploy accept binary=name to use another binary once.

Options for configure:
  binary=name                      (also --binary name)
  --releaseName name               (uploaded file name, defaults to the binary name)
  --setDeployHost user@host
  --setDeployPassword password     (use '' to remove it and go back to SSH keys)
  --remoteDirectory /path/on/server/
  --version YY.VV.V
  --useReleaseDate true|yes|y|false|no|n
'@
}

function Get-Config {
    $config = [ordered]@{
        binary          = ''
        releaseName     = ''
        version         = ''
        useReleaseDate  = $false
        deployHost      = ''
        deployPassword  = ''
        remoteDirectory = ''
    }
    if (Test-Path -LiteralPath $configPath) {
        foreach ($line in Get-Content -LiteralPath $configPath -Encoding UTF8) {
            $line = $line.Trim()
            if ($line -eq '' -or $line.StartsWith('#')) { continue }

            $key, $value = $line -split '=', 2
            if ($null -eq $value) { throw "Invalid line in gravel.properties: $line" }
            $config[$key.Trim()] = $value.Trim()
        }
        $config.useReleaseDate = "$($config.useReleaseDate)" -in 'true', 'yes', 'y'
    }
    return $config
}

# Stops early with a helpful message if a setting is missing or unsafe
function Assert-Setting($config, [string]$key, [string]$pattern) {
    if (-not $config[$key]) {
        throw "'$key' is not set. Add $key=... to gravel.properties or use ./build.ps1 configure."
    }
    if ($config[$key] -notmatch $pattern) {
        throw "Invalid value for '$key': $($config[$key])"
    }
}

function Set-Config([string[]]$options) {
    $config = Get-Config

    $i = 0
    while ($i -lt $options.Count) {
        if ($options[$i] -match '^binary=(.*)$') {
            $name = '--binary'
            $value = $Matches[1]
            $i += 1
        } else {
            $name = $options[$i]
            if ($i + 1 -ge $options.Count) { throw "Missing value for $name." }
            $value = $options[$i + 1]
            $i += 2
        }

        switch ($name) {
            '--binary' { $config.binary = $value }
            '--releaseName' { $config.releaseName = $value }
            '--version' { $config.version = $value }
            '--useReleaseDate' {
                if ($value -in 'true', 'yes', 'y') {
                    $config.useReleaseDate = $true
                } elseif ($value -in 'false', 'no', 'n') {
                    $config.useReleaseDate = $false
                } else {
                    throw '--useReleaseDate takes true/yes/y or false/no/n.'
                }
            }
            '--setDeployHost' { $config.deployHost = $value }
            '--setDeployPassword' {
                if ($value -eq '') {
                    $config.deployPassword = ''
                } else {
                    # Encrypted so only this Windows user on this PC can read it
                    $config.deployPassword = ConvertTo-SecureString $value -AsPlainText -Force |
                        ConvertFrom-SecureString
                }
            }
            '--remoteDirectory' {
                $trimmed = $value.TrimEnd('/')
                if ($trimmed -eq '') { $trimmed = '/' }
                $config.remoteDirectory = $trimmed
            }
            default { throw "Unknown option: $name" }
        }
    }

    if ($options.Count -gt 0) {
        $lines = foreach ($key in $config.Keys) {
            $value = $config[$key]
            if ($value -is [bool]) { $value = "$value".ToLower() }
            "$key=$value"
        }
        Set-Content -LiteralPath $configPath -Value $lines -Encoding UTF8
        Write-Host "Saved to $configPath"
    }

    foreach ($key in $config.Keys) {
        $value = $config[$key]
        if ($key -eq 'deployPassword' -and $value) { $value = '(saved, encrypted)' }
        Write-Host "$key=$value"
    }
}

function Assert-Command([string]$name) {
    if (-not (Get-Command $name -ErrorAction SilentlyContinue)) {
        throw "$name was not found. Install it and add it to PATH."
    }
}

# Reads the configured release identifier
function Get-ReleaseId($config) {
    if ($config.useReleaseDate) { return Get-Date -Format 'dd.MM.yyyy' }
    Assert-Setting $config 'version' '^\d+\.\d+\.\d+$'
    return $config.version
}

function Invoke-Cargo([string[]]$cargoArgs, $config, [string]$releaseId) {
    Assert-Command cargo
    $previous = [Environment]::GetEnvironmentVariable('CATSTROLITH_RELEASE_ID')
    Push-Location $PSScriptRoot
    try {
        Set-Item -LiteralPath 'Env:CATSTROLITH_RELEASE_ID' -Value $releaseId
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) {
            throw "cargo $($cargoArgs[0]) failed with exit code $LASTEXITCODE."
        }
    }
    finally {
        if ($previous) { Set-Item -LiteralPath 'Env:CATSTROLITH_RELEASE_ID' -Value $previous }
        else { Remove-Item -LiteralPath 'Env:CATSTROLITH_RELEASE_ID' -ErrorAction SilentlyContinue }
        Pop-Location
    }
}

# Force closes copies started from this project's target folder, so cargo can overwrite them
function Stop-ProjectApp([string]$binary) {
    $targetDir = (Join-Path $PSScriptRoot 'target') + [IO.Path]::DirectorySeparatorChar
    $running = Get-Process -Name $binary -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($targetDir, [StringComparison]::OrdinalIgnoreCase) }

    foreach ($process in $running) {
        Write-Host "Closing $($process.Path) (PID $($process.Id))"
        Stop-Process -InputObject $process -Force
        if (-not $process.WaitForExit(5000)) {
            throw "Could not close PID $($process.Id)."
        }
    }
}

# Builds the release executable and returns its path
function Invoke-Build($config, [string]$releaseId) {
    Invoke-Cargo @('build', '--release', '--bin', $config.binary) $config $releaseId | Out-Host
    $path = Join-Path $PSScriptRoot "target\release\$($config.binary).exe"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Build succeeded but the executable was not found: $path"
    }
    return $path
}

function Invoke-Deploy($config, [string]$releaseId) {
    Assert-Command ssh
    Assert-Command scp
    Assert-Setting $config 'deployHost' '^[^@\s-][^@\s]*@[^@\s]+$'
    Assert-Setting $config 'remoteDirectory' "^/[^']*$"

    $baseName = if ($config.releaseName) { $config.releaseName } else { $config.binary }
    if ($baseName -notmatch '^[A-Za-z0-9._-]+$') { throw "Invalid value for 'releaseName': $baseName" }
    $fileName = "$baseName-$releaseId.exe"

    $target = $config.deployHost
    $remoteDirectory = $config.remoteDirectory
    Write-Host "[1/4] Building $($config.binary)..."
    $releasePath = Invoke-Build $config $releaseId
    $updaterPath = $null
    if ($config.binary -eq 'catstrolith') {
        Write-Host "[1/4] Building catstrolith-updater..."
        $updaterConfig = [ordered]@{ binary = 'catstrolith-updater' }
        $updaterPath = Invoke-Build $updaterConfig $releaseId
    }

    # Give up on an unreachable or dropped connection instead of waiting silently
    $sshOptions = @('-o', 'ConnectTimeout=15', '-o', 'ServerAliveInterval=15')
    $askPass = $null
    $previousEnv = @{}
    try {
        if ($config.deployPassword) {
            # ssh has no password argument, so it asks a temporary helper for it
            $secure = ConvertTo-SecureString $config.deployPassword
            $askPass = Join-Path ([IO.Path]::GetTempPath()) "askpass-$([guid]::NewGuid()).cmd"
            Set-Content -LiteralPath $askPass -Encoding Ascii -Value @(
                '@echo off'
                'powershell -NoProfile -Command "[Console]::Out.WriteLine($env:GRAVEL_ASKPASS_PW)"'
            )

            foreach ($name in 'SSH_ASKPASS', 'SSH_ASKPASS_REQUIRE', 'DISPLAY', 'GRAVEL_ASKPASS_PW') {
                $previousEnv[$name] = [Environment]::GetEnvironmentVariable($name)
            }
            $env:SSH_ASKPASS = $askPass
            $env:SSH_ASKPASS_REQUIRE = 'force'
            $env:DISPLAY = 'localhost:0'
            $env:GRAVEL_ASKPASS_PW = [Net.NetworkCredential]::new('', $secure).Password

            $sshOptions += @(
                '-o', 'PubkeyAuthentication=no',
                '-o', 'PreferredAuthentications=password,keyboard-interactive',
                '-o', 'NumberOfPasswordPrompts=1',
                '-o', 'StrictHostKeyChecking=accept-new'
            )
        }

        Write-Host "[2/4] Deploying to VPS: connecting to $target..."
        ssh @sshOptions $target "mkdir -p '$remoteDirectory'"
        if ($LASTEXITCODE -ne 0) {
            throw 'Could not create or access the remote release directory.'
        }

        $size = '{0:N1} MB' -f ((Get-Item -LiteralPath $releasePath).Length / 1MB)
        Write-Host "[3/4] Uploading $fileName ($size)..."
        scp @sshOptions -- $releasePath "${target}:$remoteDirectory/$fileName"
        if ($LASTEXITCODE -ne 0) {
            throw "Upload failed for $fileName."
        }
        if ($updaterPath) {
            $updaterSize = '{0:N1} MB' -f ((Get-Item -LiteralPath $updaterPath).Length / 1MB)
            Write-Host "[3/4] Uploading catstrolith-updater.exe ($updaterSize)..."
            scp @sshOptions -- $updaterPath "${target}:$remoteDirectory/catstrolith-updater.exe"
            if ($LASTEXITCODE -ne 0) {
                throw "Upload failed for catstrolith-updater.exe."
            }
        }

        Write-Host '[4/4] Setting up: updating latest.txt...'
        ssh @sshOptions $target "cd '$remoteDirectory' && printf '%s\n' '$fileName' > latest.txt.tmp && mv latest.txt.tmp latest.txt"
        if ($LASTEXITCODE -ne 0) {
            throw 'The executable was uploaded, but latest.txt could not be updated.'
        }

        Write-Host "Deployed $fileName to ${target}:$remoteDirectory"
    }
    finally {
        foreach ($name in $previousEnv.Keys) {
            Set-EnvValue $name $previousEnv[$name]
        }
        if ($askPass) {
            Remove-Item -LiteralPath $askPass -ErrorAction SilentlyContinue
        }
    }
}

if ($args.Count -eq 0) {
    Show-Usage
    exit 1
}

$command = [string]$args[0]
$options = @($args | Select-Object -Skip 1)

if ($command -eq 'configure') {
    Set-Config $options
    exit 0
}

if ($command -notin 'build', 'check', 'test', 'run', 'deploy') {
    Show-Usage
    throw "Unknown function: $command"
}

$config = Get-Config

foreach ($option in $options) {
    if ($command -notin 'check', 'test' -and $option -match '^binary=(.+)$') {
        # A different binary should not be uploaded under the saved release name
        if ($Matches[1] -ne $config.binary) { $config.releaseName = '' }
        $config.binary = $Matches[1]
    } else {
        throw "Unknown option for '$command': $option"
    }
}

if ($command -notin 'check', 'test') {
    Assert-Setting $config 'binary' '^[A-Za-z0-9_-]+$'
}

$releaseId = Get-ReleaseId $config

switch ($command) {
    'build' {
        $path = Invoke-Build $config $releaseId
        Write-Host "Built $path"
    }
    'check' { Invoke-Cargo @('check') $config $releaseId }
    'test' { Invoke-Cargo @('test') $config $releaseId }
    'run' {
        Stop-ProjectApp $config.binary
        Invoke-Cargo @('run', '--bin', $config.binary) $config $releaseId
    }
    'deploy' { Invoke-Deploy $config $releaseId }
}
