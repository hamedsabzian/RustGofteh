param([switch]$Installer)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$root = Split-Path -Parent $PSScriptRoot
function Get-VerifiedDownload([string]$Url, [string]$File, [string]$Hash) {
    $dest = Join-Path $root $File
    if ((Test-Path -LiteralPath $dest) -and (Get-FileHash $dest).Hash -eq $Hash) { return }
    New-Item -ItemType Directory -Force (Split-Path -Parent $dest) | Out-Null
    Invoke-WebRequest -Uri $Url -OutFile "$dest.part"
    if ((Get-FileHash "$dest.part").Hash -ne $Hash) { throw "SHA-256 mismatch for $File" }
    Move-Item -LiteralPath "$dest.part" -Destination $dest -Force
}
$source = 'https://huggingface.co/Reza2kn/Shenava-Rizeh-v1.6/resolve/ba40e475ebb59484ef5ffbfdd7cb030848525e34'
Get-VerifiedDownload "$source/shenava-rizeh-v1.6.tzf" 'models/shenava-rizeh-v1.6.tzf' 'df181fd7664592c013d0b8346f41331be16c50ddc7ddea8c38bbc3abe9965fc1'
Get-VerifiedDownload "$source/silero_vad.onnx" 'models/silero_vad.onnx' 'f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31'
if ($Installer) {
    Get-VerifiedDownload 'https://raw.githubusercontent.com/jrsoftware/issrc/is-6_7_3/Files/Languages/Unofficial/Farsi.isl' '.build/Farsi.isl' 'ba899101b51cffffca04c7d6404e898a7a70be71c438051dbafedb7b7756649a'
    Get-VerifiedDownload 'https://api.nuget.org/v3-flatcontainer/tools.innosetup/6.7.3/tools.innosetup.6.7.3.nupkg' '.build/inno.zip' 'f780898e402ff80612cc8d9fcb8c6e02932bd1cb4c900ffdaa31f9341cfb49f4'
    Expand-Archive -LiteralPath "$root/.build/inno.zip" -DestinationPath "$root/.build/inno" -Force
}
