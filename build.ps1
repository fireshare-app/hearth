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

# The programs beside the app start before anything can say that Microsoft's runtime is missing, so they
# carry their own. In a folder apart, or the rest would be built again each time.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
Run cargo build --locked --release -p fireshare-share -p fireshare-keys --target $target --target-dir target/helper
Remove-Item Env:RUSTFLAGS
New-Item -ItemType Directory -Force src-tauri/binaries | Out-Null
foreach ($name in 'hearth-share', 'hearth-keys') {
    Copy-Item "target/helper/$target/release/$name.exe" "src-tauri/binaries/$name-$target.exe"
}

Run node ui/node_modules/@tauri-apps/cli/tauri.js build --target $target '--' --locked
$installer = Get-ChildItem "target/$target/release/bundle/nsis/*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
Write-Host "`nInstaller: $($installer.FullName)"
Write-Host "SHA-256:   $((Get-FileHash $installer).Hash.ToLower())"
