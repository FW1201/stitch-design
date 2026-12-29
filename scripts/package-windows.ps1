$ErrorActionPreference = 'Stop'
$meta = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
$version = ($meta.packages | Where-Object name -eq 'stitch-design').version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Invalid version' }
$rc = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\rc.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (-not $rc) { throw 'Windows SDK rc.exe is missing' }
$res = Join-Path $meta.target_directory 'stitch-icon.res'
& $rc.FullName /nologo /fo $res scripts/app-icon.rc
if ($LASTEXITCODE -ne 0) { throw 'Icon compilation failed' }
cargo rustc --locked --release --bin stitch-design -- -C "link-arg=$res"
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
$out = "dist/$version"
$stage = "$out/windows"
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item "$($meta.target_directory)/release/stitch-design.exe" $stage
Copy-Item LICENSE,README.md,licenses -Recurse -Force -Destination $stage
Compress-Archive "$stage/*" "$out/Stitch-Design-Windows-x64.zip" -Force
$nsis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
& $nsis /INPUTCHARSET UTF8 "/DVERSION=$version" scripts/windows.nsi
if ($LASTEXITCODE -ne 0) { throw 'NSIS failed' }
Get-FileHash "$out/*.zip","$out/*.exe" | Format-Table -AutoSize
