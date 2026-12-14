# VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.
#
# Installs versionloom.exe from a GitHub release, after checking it against the release's SHA256SUMS.txt:
#
#   irm https://raw.githubusercontent.com/TheETR/VersionLoom/main/install.ps1 | iex
#
# $env:VERSIONLOOM_VERSION  a release tag like v1.0.0 (default: the latest release)
# $env:VERSIONLOOM_DIR      where to put it (default: %LOCALAPPDATA%\VersionLoom)
$ErrorActionPreference = 'Stop'
$repo = 'TheETR/VersionLoom'
$version = if ($env:VERSIONLOOM_VERSION) { $env:VERSIONLOOM_VERSION } else { 'latest' }
$dir = if ($env:VERSIONLOOM_DIR) { $env:VERSIONLOOM_DIR } else { Join-Path $env:LOCALAPPDATA 'VersionLoom' }
$name = 'versionloom-windows-x64.exe'
$base = if ($version -eq 'latest') { "https://github.com/$repo/releases/latest/download" } else { "https://github.com/$repo/releases/download/$version" }

$tmp = Join-Path ([System.IO.Path]::GetTempPath()) ([System.Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    Write-Host "Downloading $name ($version)"
    Invoke-WebRequest -UseBasicParsing "$base/$name" -OutFile (Join-Path $tmp $name)
    Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS.txt" -OutFile (Join-Path $tmp 'SHA256SUMS.txt')
    $line = Get-Content (Join-Path $tmp 'SHA256SUMS.txt') | Where-Object { $_ -match " $([regex]::Escape($name))$" }
    $want = if ($line) { ($line -split ' ')[0] } else { '' }
    $got = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $name)).Hash.ToLower()
    if (-not $want -or $want -ne $got) { throw 'The download does not match SHA256SUMS.txt; nothing was installed.' }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item (Join-Path $tmp $name) (Join-Path $dir 'versionloom.exe') -Force
    Write-Host "Installed $(& (Join-Path $dir 'versionloom.exe') version) to $dir\versionloom.exe"
    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (-not ($path -split ';' | Where-Object { $_ -eq $dir })) {
        [Environment]::SetEnvironmentVariable('Path', "$path;$dir", 'User')
        Write-Host "Added $dir to your PATH; open a new terminal to use versionloom."
    }
} finally {
    Remove-Item -Recurse -Force $tmp
}
