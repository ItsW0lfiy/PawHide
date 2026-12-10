#Requires -Version 5.1
# Install both artifacts from the same source build. No elevation or PATH changes.
[CmdletBinding()]
param([string]$Destination)
$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT -or -not [Environment]::Is64BitOperatingSystem) {
    throw 'PawHide requires 64-bit Windows.'
}
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if (-not $Destination) {
    $cargoHome = if ($env:CARGO_INSTALL_ROOT) { $env:CARGO_INSTALL_ROOT }
                 elseif ($env:CARGO_HOME) { $env:CARGO_HOME }
                 else { Join-Path $HOME '.cargo' }
    $Destination = Join-Path $cargoHome 'bin'
}
$Destination = [IO.Path]::GetFullPath($Destination)
$target = Join-Path $root 'target'
$release = Join-Path $target 'release'
$names = @('pawhide.exe', 'pawhide_agent.dll')
Push-Location $root
try {
    & cargo build --release --locked --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed ($LASTEXITCODE). Nothing installed." }
} finally { Pop-Location }

foreach ($name in $names) {
    if (-not (Test-Path -LiteralPath (Join-Path $release $name) -PathType Leaf)) {
        throw "Missing $name in the native Windows release build. Nothing installed."
    }
}
if ($Destination.TrimEnd('\') -ieq $release.TrimEnd('\')) {
    throw 'Choose an installation folder other than target\release.'
}
# Preserve the existing monitor and DLL safety boundaries.
& (Join-Path $root 'installer\maintenance.ps1') -Destination $Destination
if ($LASTEXITCODE -ne 0) { throw 'Upgrade preflight failed. Close PawHide and protected applications, then retry.' }
try {
    $event = [Threading.EventWaitHandle]::OpenExisting('Local\PawHide.Auto.Stop')
    $event.Dispose()
    throw 'AutoHide is still running from another location. Run pawhide auto stop first.'
} catch [Threading.WaitHandleCannotBeOpenedException] { }

New-Item -ItemType Directory -Force -Path $Destination | Out-Null
$backup = Join-Path ([IO.Path]::GetTempPath()) ('PawHideSource-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $backup | Out-Null
$modified = @()
$preserveBackup = $false
try {
    # Back up all existing companions before changing either file.
    foreach ($name in $names) {
        $path = Join-Path $Destination $name
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            Copy-Item -LiteralPath $path -Destination (Join-Path $backup $name)
        }
    }
    foreach ($name in $names) {
        $source = Join-Path $release $name
        $path = Join-Path $Destination $name
        $modified += $name
        Copy-Item -LiteralPath $source -Destination $path -Force
        if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $path).Hash) {
            throw "Installed $name did not match the release artifact."
        }
    }
    & (Join-Path $Destination 'pawhide.exe') --version
    if ($LASTEXITCODE -ne 0) { throw 'Installed CLI failed its version check.' }
} catch {
    $failure = $_
    $rollbackErrors = @()
    foreach ($name in $modified) {
        $path = Join-Path $Destination $name
        $previous = Join-Path $backup $name
        try {
            if (Test-Path -LiteralPath $previous -PathType Leaf) {
                Copy-Item -LiteralPath $previous -Destination $path -Force
            } elseif (Test-Path -LiteralPath $path) {
                Remove-Item -LiteralPath $path -Force
            }
        } catch { $rollbackErrors += "$name : $($_.Exception.Message)" }
    }
    if ($rollbackErrors.Count -gt 0) {
        $preserveBackup = $true
        throw "Installation failed and rollback was incomplete. Backup: $backup. $($rollbackErrors -join '; ')"
    }
    throw "Installation failed; previous binaries restored. $($failure.Exception.Message)"
} finally {
    if (-not $preserveBackup) { Remove-Item -LiteralPath $backup -Recurse -Force -ErrorAction SilentlyContinue }
}
Write-Host "PawHide installed in $Destination"
Write-Host 'Both matching binaries were verified. Saved rules and startup registration were not changed.'
