# Builds everything that goes to other computers and zips it. Publishes nothing.
#   pwsh scripts/release.ps1 [-Out <folder>] [-Rbw <checkout of github.com/biker2000on/rbw>]
# The programs need no extra runtime and hold no paths from this computer. It never touches src-tauri/target/release,
# where a copy may be running.
param([string]$Out = (Join-Path ([IO.Path]::GetTempPath()) 'vault-desktop-release'), [string]$Rbw = "$PSScriptRoot/../../rbw-windows")
$ErrorActionPreference = 'Stop'; $PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path "$PSScriptRoot/..").Path; $rbwDir = (Resolve-Path $Rbw).Path
New-Item -ItemType Directory -Force $Out | Out-Null; $Out = (Resolve-Path $Out).Path
$env:RUSTFLAGS = "-C target-feature=+crt-static -C link-arg=/PDBALTPATH:%_PDB% --remap-path-prefix=$HOME=home"
# the same for the C libraries
$env:CL = "/d1trimfile:$HOME\"
function Build($dir, $name) { $env:CARGO_TARGET_DIR = "$Out/build-$name"; Push-Location $dir; try { cargo build --release --locked } finally { Pop-Location } }

Build $rbwDir 'rbw'; Build "$root/agent-cli" 'agent'; Build "$root/passkey-helper" 'passkeys'; Build "$root/typer" 'typer'
foreach ($d in 'rbw', 'agent', 'passkeys', 'typer') { New-Item -ItemType Directory -Force "$root/src-tauri/$d" | Out-Null }
Copy-Item "$Out/build-rbw/release/rbw.exe", "$Out/build-rbw/release/rbw-agent.exe", "$rbwDir/LICENSE" "$root/src-tauri/rbw"
Copy-Item "$Out/build-agent/release/vault-agent.exe", "$root/agent-cli/provider.lua" "$root/src-tauri/agent"
Copy-Item "$Out/build-typer/release/vault-typer.exe" "$root/src-tauri/typer"
# package/AppxManifest.xml is a template: the build writes the filled one beside the program
Copy-Item "$Out/build-passkeys/release/vault-passkeys.exe", "$root/passkey-helper/package/logo.*" "$root/src-tauri/passkeys"
Copy-Item "$Out/build-passkeys/release/AppxManifest.xml" "$root/src-tauri/passkeys"
$env:CARGO_TARGET_DIR = "$Out/build-app"; Push-Location $root; try { pnpm tauri build --no-bundle } finally { Pop-Location }

function Pack($name, $files) {
    $stage = "$Out/$name"; if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
    New-Item -ItemType Directory $stage | Out-Null; Copy-Item -Recurse $files $stage
    $user = Split-Path $HOME -Leaf
    foreach ($f in Get-ChildItem -Recurse $stage -Filter *.exe) {
        $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($f.FullName))
        if ($text -match "Users[\\/]+$([regex]::Escape($user))") { throw "$($f.Name) holds a path from this computer." }
        if ($text -match 'VCRUNTIME\d+\.dll') { throw "$($f.Name) needs the Visual C++ runtime." }
    }
    foreach ($f in Get-ChildItem -Recurse $stage -Filter *.xml) { if ((Get-Content -Raw $f.FullName) -cmatch '\{[A-Z]+\}') { throw "$($f.Name) is an unfilled template." } }
    $zip = "$Out/$name-windows-x64.zip"; if (Test-Path $zip) { Remove-Item $zip }
    Compress-Archive "$stage/*" $zip
    "$zip  $((Get-Item $zip).Length)  $((Get-FileHash $zip).Hash.ToLower())"
}
$app = "$Out/build-app/release"
Pack 'rbw' @("$Out/build-rbw/release/rbw.exe", "$Out/build-rbw/release/rbw-agent.exe", "$rbwDir/LICENSE", "$rbwDir/WINDOWS.md")
Pack 'vault-desktop' @("$app/vault-desktop.exe", "$app/rbw", "$app/agent", "$app/passkeys", "$app/typer", "$root/README.md", "$root/LICENSE")
# for virtual machines, which need nothing else
Pack 'vault-agent' @("$app/agent/vault-agent.exe", "$app/agent/provider.lua", "$root/LICENSE")
