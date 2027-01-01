param([ValidateSet('gnu','msvc')][string]$Toolchain='msvc')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    & ./packaging/prepare.ps1 -Installer
    foreach ($arch in 'x86_64','i686') {
        $target = "$arch-pc-windows-$Toolchain"
        $folder = if ($arch -eq 'i686') { 'x86' } else { 'x64' }
        cargo build --locked --release --manifest-path app/Cargo.toml --bin RustGofteh --target $target
        if ($LASTEXITCODE) { throw "Build failed for $target" }
        New-Item -ItemType Directory -Path ".build/$folder" -Force | Out-Null
        Copy-Item "app/target/$target/release/RustGofteh.exe" ".build/$folder/RustGofteh.exe" -Force
    }
    foreach ($kind in 'Auto','Only64','Only32') {
        & ./.build/inno/tools/ISCC.exe /Q "/D$kind" packaging/setup.iss
        if ($LASTEXITCODE) { throw "Installer build failed for $kind" }
    }
    git archive --format=zip --output=dist/RustGofteh-Source.zip HEAD
    if ($LASTEXITCODE) { throw 'Source archive failed' }
    $archive = [IO.Compression.ZipFile]::Open("$root/dist/RustGofteh-Source.zip", 'Update')
    try {
        foreach ($file in 'models/shenava-rizeh-v1.6.tzf','models/silero_vad.onnx') {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, "$root/$file", $file) | Out-Null
        }
    } finally { $archive.Dispose() }
    Get-FileHash dist/RustGofteh-Setup.exe,dist/RustGofteh-Setup-x64.exe,dist/RustGofteh-Setup-x86.exe,dist/RustGofteh-Source.zip | ForEach-Object {
        '{0}  {1}' -f $_.Hash.ToLowerInvariant(),(Split-Path $_.Path -Leaf)
    } | Set-Content dist/RustGofteh-SHA256SUMS.txt -Encoding ascii
} finally { Pop-Location }
