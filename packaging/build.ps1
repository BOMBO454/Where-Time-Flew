param([string]$Compiler = 'makensis.exe')

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
$env:WTF_VERSION = (Get-Content 'Cargo.toml' | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value
if ($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -ne "v$env:WTF_VERSION") {
    throw 'Git tag must match the Cargo package version'
}
cargo build --locked --release
if ($LASTEXITCODE) {throw 'Cargo build failed'}
New-Item -ItemType Directory -Force 'target/dist' | Out-Null
Copy-Item 'target/release/wtf.exe' 'target/dist/WTF-x64.exe'
& $Compiler /INPUTCHARSET UTF8 /V2 packaging/windows.nsi
if ($LASTEXITCODE) {throw 'NSIS failed'}
$assets = 'WTF-Setup-x64.exe','WTF-x64.exe'
$assets | ForEach-Object {
    $hash = (Get-FileHash "target/dist/$_" -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $_"
} | Set-Content 'target/dist/SHA256SUMS.txt' -Encoding ascii
