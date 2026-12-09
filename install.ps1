# Install or update aniworld-cli on Windows (mpv included):
#   irm https://raw.githubusercontent.com/dxmoc/aniworld-cli/main/install.ps1 | iex
#
# Unpacks the latest release zip to %LOCALAPPDATA%\aniworld-cli and adds that
# folder to the user PATH. Run it again to update. Watch history stays in
# %APPDATA%\aniworld-cli. Uninstall: delete the folder and its PATH entry.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'  # the progress bar slows downloads in PowerShell 5.1
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

# One line on purpose: the release workflow points it at a local server.
$releases = 'https://github.com/dxmoc/aniworld-cli/releases/latest/download'
$dir = Join-Path $env:LOCALAPPDATA 'aniworld-cli'
$new = "$dir.new"
$old = "$dir.old"
$tmp = Join-Path $env:TEMP "aniworld-cli-$([guid]::NewGuid())"

New-Item -ItemType Directory $tmp | Out-Null
try {
    Write-Host '==> Downloading aniworld-cli (with mpv)'
    $zip = Join-Path $tmp 'aniworld-cli-windows.zip'
    Invoke-WebRequest "$releases/aniworld-cli-windows.zip" -OutFile $zip -UseBasicParsing
    Invoke-WebRequest "$releases/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" -UseBasicParsing
    $want = foreach ($line in Get-Content "$tmp\SHA256SUMS") {
        if ($line -match '^([0-9a-f]{64}) [ *]aniworld-cli-windows\.zip$') { $Matches[1] }
    }
    if (-not $want -or (Get-FileHash $zip -Algorithm SHA256).Hash -ne $want) {
        throw 'Checksum mismatch for aniworld-cli-windows.zip. Nothing was changed; try again later.'
    }

    # Leftovers of an earlier run that was stopped or could not clean up.
    Remove-Item $new, $old -Recurse -Force -ErrorAction SilentlyContinue
    # Unpack next to the install and swap folders by renaming: a locked file
    # (a running aniworld-cli or mpv, a virus scan) then fails the rename
    # before anything changed, instead of a delete that stops halfway.
    Expand-Archive $zip $new
    if (Test-Path $dir) {
        try { [IO.Directory]::Move($dir, $old) }
        catch {
            Remove-Item $new -Recurse -Force -ErrorAction SilentlyContinue
            throw "Could not replace $dir ($($_.Exception.GetBaseException().Message)). Nothing was changed. Close aniworld-cli and mpv, then try again."
        }
    }
    try { [IO.Directory]::Move($new, $dir) }
    catch {
        if (Test-Path $old) { [IO.Directory]::Move($old, $dir) }
        throw "Could not move the new version into $dir ($($_.Exception.GetBaseException().Message)). Nothing was changed; try again."
    }
    Remove-Item $old -Recurse -Force -ErrorAction SilentlyContinue
} finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$dir".Trim(';'), 'User')
    $env:Path += ";$dir"
}

Write-Host "==> Done: $(& (Join-Path $dir 'aniworld-cli.exe') --version)"
Write-Host '==> Start it with: aniworld-cli'
