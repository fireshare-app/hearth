# Builds the installer, on Windows. See BUILDING.md for what has to be there first.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# With no parameters of its own, or PowerShell would take cargo's -p for one of them.
function Run {
    $program, $rest = $args
    & $program @rest
    if ($LASTEXITCODE -ne 0) { throw "$args failed" }
}
$target = 'x86_64-pc-windows-msvc'

Run npm.cmd ci --prefix ui
Run npm.cmd run build --prefix ui

# The sharing program starts before anything can say that Microsoft's runtime is missing, so it
# carries its own. In a folder apart, or the rest would be built again each time.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
Run cargo build --locked --release -p fireshare-share --target $target --target-dir target/helper
Remove-Item Env:RUSTFLAGS
New-Item -ItemType Directory -Force src-tauri/binaries | Out-Null
Copy-Item "target/helper/$target/release/fireshare-share.exe" "src-tauri/binaries/fireshare-share-$target.exe"

Run node ui/node_modules/@tauri-apps/cli/tauri.js build --target $target '--' --locked
$installer = Get-ChildItem "target/$target/release/bundle/nsis/*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
Write-Host "`nInstaller: $($installer.FullName)"
Write-Host "SHA-256:   $((Get-FileHash $installer).Hash.ToLower())"
