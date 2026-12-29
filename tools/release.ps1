# Signs an installer, writes the list by which apps find it, and drafts a GitHub release with
# both. Run by the Windows workflow for a tag. -DryRun stops before GitHub.
param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Tag, [Parameter(Mandatory)][string]$Repo, [switch]$DryRun)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = $Tag -replace '^v', ''
$name = "Fireshare_${version}_x64-setup.exe"
$installer = Join-Path (Resolve-Path $Folder) $name
# Its name is signed along with it, and is how an app knows which version it was given.
if (-not (Test-Path $installer)) { throw "There is no $name. Is the version in Cargo.toml the same as the tag?" }
if (-not (Get-Content (Join-Path $root 'crates/core/update.pub') -Raw)) { throw 'crates/core/update.pub is empty: apps could not check this release. See BUILDING.md.' }
if (-not $env:TAURI_SIGNING_PRIVATE_KEY) { throw 'The secret TAURI_SIGNING_PRIVATE_KEY is not set.' }

node (Join-Path $root 'ui/node_modules/@tauri-apps/cli/tauri.js') signer sign $installer
if ($LASTEXITCODE -ne 0) { throw 'It could not be signed.' }

# What is new, from the message of the tag.
$notes = ''
if (-not $DryRun) {
    $ref = gh api "repos/$Repo/git/ref/tags/$Tag" | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'The tag could not be read.' }
    if ($ref.object.type -eq 'tag') { $notes = (gh api "repos/$Repo/git/tags/$($ref.object.sha)" | ConvertFrom-Json).message.Trim() }
}
$list = @{
    version = $version
    notes = $notes
    pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    platforms = @{ 'windows-x86_64' = @{ url = "https://github.com/$Repo/releases/download/$Tag/$name"; signature = (Get-Content "$installer.sig" -Raw).Trim() } }
}
$latest = Join-Path (Resolve-Path $Folder) 'latest.json'
[IO.File]::WriteAllText($latest, ($list | ConvertTo-Json -Depth 5))
if ($DryRun) { return }

$about = Join-Path (Resolve-Path $Folder) 'notes.md'
[IO.File]::WriteAllText($about, "$notes`n`nSHA-256 of the installer: ``$((Get-FileHash $installer).Hash.ToLower())``")
gh release create $Tag $installer $latest --repo $Repo --draft --title "Fireshare $version" --notes-file $about
if ($LASTEXITCODE -ne 0) { throw 'The release could not be drafted.' }
