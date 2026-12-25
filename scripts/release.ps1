#requires -Version 7.0
param([switch]$Publish)
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot '..')
$repo = 'yixing233/FileDirect'
$version = (Get-Content -Raw package.json | ConvertFrom-Json).version
$tag = "v$version"
$notes = "releases/$version.md"
$body = (Get-Content -Raw -Encoding utf8 $notes).Trim()
$config = Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json
if ($config.version -ne $version -or (Get-Content -Raw browser/manifest.json | ConvertFrom-Json).version -ne $version) {
    throw "Version mismatch"
}
if ($Publish) {
    $head = git rev-parse HEAD
    if ($LASTEXITCODE -or !$head) { throw "Missing commit" }
    $remote = gh api "repos/$repo/commits/main" --jq .sha
    if ($LASTEXITCODE -or $remote -ne $head -or (git status --porcelain)) {
        throw "Push a clean main branch before publishing"
    }
}
if (!$env:TAURI_SIGNING_PRIVATE_KEY) {
    $env:TAURI_SIGNING_PRIVATE_KEY = (Resolve-Path "$HOME/.tauri/filedirect-updater.key").Path
    if ((Get-Content -Raw "$env:TAURI_SIGNING_PRIVATE_KEY.pub").Trim() -ne $config.plugins.updater.pubkey) {
        throw "Unexpected signing key"
    }
}
npm.cmd run tauri -- build --bundles nsis --config src-tauri/release.conf.json
if ($LASTEXITCODE) { throw "Build failed" }
$dir = "src-tauri/target/release/bundle/nsis"
$name = "FileDirect_" + $version + "_x64-setup.exe"
$exe = "$dir/$name"
$signature = (Get-Content -Raw "$exe.sig").Trim()
if (!$signature) { throw "Missing updater signature" }
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $exe).Hash.ToLowerInvariant()
"$hash  $name" | Set-Content -Encoding ascii "$dir/SHA256SUMS"
@{
    version = $version
    notes = $body
    pub_date = [DateTime]::UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
        'windows-x86_64' = @{
            url = "https://github.com/$repo/releases/download/$tag/$name"
            signature = $signature
        }
    }
} | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8NoBOM "$dir/latest.json"
Write-Output "$name  $hash"
if ($Publish) {
    gh release create $tag --repo $repo --target $head --title "FileDirect $tag" --notes-file $notes $exe "$exe.sig" "$dir/SHA256SUMS" "$dir/latest.json"
    if ($LASTEXITCODE) { throw "Release failed" }
}
