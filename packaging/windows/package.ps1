# Windows 用のポータブル zip を作る: dist/rabbitdown-<version>-windows-x86_64.zip
#
#   $env:RUSTFLAGS = "-C target-feature=+crt-static"   # VC++ ランタイムを静的リンク
#   cargo build --release -p rabbitdown-app
#   pwsh packaging/windows/package.ps1
$ErrorActionPreference = "Stop"

$root = Resolve-Path "$PSScriptRoot/../.."
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$root/target" }
$exe = "$targetDir/release/rabbitdown.exe"
if (-not (Test-Path $exe)) { throw "$exe がありません。先に cargo build --release してください" }

$version = (Select-String -Path "$root/Cargo.toml" -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches.Groups[1].Value
$name = "rabbitdown-$version-windows-x86_64"
$work = Join-Path $targetDir "windows-package/$name"
Remove-Item -Recurse -Force (Split-Path $work) -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null

Copy-Item $exe "$work/RabbitDown.exe"
Copy-Item "$root/README.md" $work
Copy-Item "$root/LICENSE" "$work/LICENSE.txt"
New-Item -ItemType Directory -Force "$root/dist" | Out-Null
$zip = "$root/dist/$name.zip"
Remove-Item -Force $zip -ErrorAction SilentlyContinue
Compress-Archive -Path $work -DestinationPath $zip
Write-Host "作成しました: $zip"
