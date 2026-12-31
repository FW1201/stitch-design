# Run only in an ephemeral GitHub-hosted VM, separate from the build job.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Disposable GitHub-hosted runner required'
}
$version = (Get-Content -Raw src/windows-version.txt).Trim()
$out = Join-Path $PWD "dist\$version"
$install = Join-Path $env:LOCALAPPDATA 'Programs\Stitch Design'
$unkey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\StitchDesign'
$class = 'HKCU:\Software\Classes\StitchDesign.Document'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Stitch Design.lnk'
$proof = Join-Path $PWD 'target\windows-evidence'
New-Item $proof -ItemType Directory -Force | Out-Null
function Assert-Clean {
    foreach ($item in @($install,$unkey,$class,$link)) {
        if (Test-Path -LiteralPath $item) { throw "Unexpected existing item $item" }
    }
    foreach ($ext in @('.stitch','.stitchtemplate')) {
        $key = "HKCU:\Software\Classes\$ext\OpenWithProgids"
        if ((Test-Path $key) -and ((Get-Item $key).GetValueNames() -contains 'StitchDesign.Document')) {
            throw "Existing association $ext"
        }
    }
}
function Invoke-Silent([string]$exe) {
    $p = Start-Process -FilePath $exe -ArgumentList '/S' -PassThru
    if (!$p.WaitForExit(90000) -or $p.ExitCode -ne 0) { throw "$exe failed: $($p.ExitCode)" }
}
function Test-Launch([string]$exe,[string]$name) {
    if ((Get-Item $exe).VersionInfo.ProductVersion -ne $version) { throw "Wrong version for $exe" }
    $env:STITCH_UI_CHECK = Join-Path $proof "$name.png"
    $p = Start-Process -FilePath $exe -WorkingDirectory (Split-Path $exe) -PassThru -RedirectStandardError "$proof\$name.err"
    if (!$p.WaitForExit(60000)) { $p.Kill(); throw "Timeout $name" }
    if ($p.ExitCode -ne 0) { Get-Content "$proof\$name.err"; throw "Exit $($p.ExitCode)" }
    if ((Get-Item $env:STITCH_UI_CHECK).Length -lt 10000) { throw 'Missing rendered window' }
    Write-Host "PASS $name - rendered and exited"
}
Assert-Clean
Write-Host "Preinstalled VC runtime:" (Test-Path "$env:windir\System32\vcruntime140.dll")
Expand-Archive "$out\Stitch-Design-Windows-x64.zip" -DestinationPath "$proof\..\portable 測試"
$portable = "$proof\..\portable 測試\stitch-design.exe"
Invoke-Silent "$out\Stitch-Design-Windows-x64-Setup.exe"
try {
    $exe = "$install\stitch-design.exe"
    if ((Get-FileHash $exe).Hash -ne (Get-FileHash $portable).Hash) { throw 'Wrong installed EXE' }
    if (!(Test-Path $link) -or (Get-ItemPropertyValue $unkey DisplayVersion) -ne $version) { throw 'Missing installation metadata' }
    if ((Get-Item "$class\shell\open\command").GetValue('') -ne ('"'+$exe+'" "%1"')) { throw 'Bad shell command' }
    foreach ($ext in @('.stitch','.stitchtemplate')) {
        $key = "HKCU:\Software\Classes\$ext\OpenWithProgids"
        if ((Get-Item $key).GetValueNames() -notcontains 'StitchDesign.Document') { throw "Missing association $ext" }
    }
    Write-Host 'PASS installation'
    Test-Launch $exe 'installed'
} finally {
    Invoke-Silent "$install\Uninstall.exe"
    for ($i=0; $i -lt 60 -and (Test-Path $install); $i++) { Start-Sleep -Milliseconds 500 }
    Assert-Clean
    Write-Host 'PASS uninstall'
}
Test-Launch $portable 'portable'
