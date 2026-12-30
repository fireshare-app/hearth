# Signs what was built for Windows, Linux and Mac, writes the list by which apps find it, and drafts
# a GitHub release with all of it. Run by the Build workflow for a tag. -DryRun stops before GitHub.
param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Tag, [Parameter(Mandatory)][string]$Repo, [switch]$DryRun)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$Folder = (Resolve-Path $Folder).Path
$version = $Tag -replace '^v', ''
$public = Get-Content (Join-Path $root 'crates/core/update.pub') -Raw
if (-not $public) { throw 'crates/core/update.pub is empty: apps could not check this release. See BUILDING.md.' }
if (-not $env:TAURI_SIGNING_PRIVATE_KEY) { throw 'The secret TAURI_SIGNING_PRIVATE_KEY is not set.' }

# Which key it is, of a public key or a signature as Tauri writes them.
function Read-KeyId([string]$text) {
    $lines = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($text.Trim())) -split "`n"
    [BitConverter]::ToString([Convert]::FromBase64String($lines[1].Trim()), 2, 8)
}

# `Built` is signed along with the file, and is how an app knows which version it was given, and for
# what system (crates/core/src/update.rs). `Given` stays the same in every release, so that
# github.com/<this>/releases/latest/download/<Given> is always the newest: Fireshare's website
# links to it. Don't change it.
$systems = @(
    @{ Platform = 'windows-x86_64'; Name = 'Windows'; Built = "Hearth_${version}_x64-setup.exe"; Given = 'Hearth-Windows-x64.exe' }
    @{ Platform = 'linux-x86_64'; Name = 'Linux'; Built = "Hearth_${version}_x64-linux.tar.gz"; Given = 'Hearth-Linux-x64.tar.gz' }
    # Only to be downloaded, so far: no app looks for it (HERE in update.rs).
    @{ Platform = 'darwin-universal'; Name = 'Mac'; Built = "Hearth_${version}_universal.dmg"; Given = 'Hearth-macOS.dmg' }
)
$platforms = @{}
$sums = @()
$files = @()
foreach ($s in $systems) {
    $built = Join-Path $Folder $s.Built
    if (-not (Test-Path $built)) { throw "There is no $($s.Built). Is the version in Cargo.toml the same as the tag?" }
    node (Join-Path $root 'ui/node_modules/@tauri-apps/cli/tauri.js') signer sign $built
    if ($LASTEXITCODE -ne 0) { throw "$($s.Built) could not be signed." }
    $signature = (Get-Content "$built.sig" -Raw).Trim()
    if ((Read-KeyId $signature) -ne (Read-KeyId $public)) { throw 'The secret key is not the one crates/core/update.pub belongs to: no app would take this release.' }
    $given = Join-Path $Folder $s.Given
    Copy-Item $built $given
    $platforms[$s.Platform] = @{ url = "https://github.com/$Repo/releases/download/$Tag/$($s.Given)"; signature = $signature }
    $sums += "| $($s.Name) | ``$($s.Given)`` | ``$((Get-FileHash $given).Hash.ToLower())`` |"
    $files += $given
}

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
    platforms = $platforms
}
$latest = Join-Path $Folder 'latest.json'
[IO.File]::WriteAllText($latest, ($list | ConvertTo-Json -Depth 5))
$about = Join-Path $Folder 'notes.md'
[IO.File]::WriteAllText($about, (@($notes, '', '| | File | SHA-256 |', '| --- | --- | --- |') + $sums -join "`n"))
if ($DryRun) { return }

# Betas too: GitHub leaves what is marked as a pre-release out of releases/latest, where apps look.
gh release create $Tag @files $latest --repo $Repo --draft --title "Hearth $version" --notes-file $about
if ($LASTEXITCODE -ne 0) { throw 'The release could not be drafted.' }
