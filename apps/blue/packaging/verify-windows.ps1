# Only invoked in a fresh GitHub-hosted Windows profile.
param([string]$Build, [string]$Product)
$ErrorActionPreference = 'Stop'
$base = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) "Programs/$Product"
$destination = Join-Path $base $Build
$link = Join-Path ([Environment]::GetFolderPath('Programs')) "$Product $Build.lnk"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\BlueBeta-$Build"
if ((Test-Path -LiteralPath $base) -or (Test-Path -LiteralPath $link) -or
    ($Product -eq 'Blue Beta' -and (Test-Path -LiteralPath $key))) {
    throw 'Expected a fresh runner profile'
}
function Invoke-Installer([string]$File, [int]$Expected = 0, [string]$Arguments = '/S') {
    $process = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
    if (!$process.WaitForExit(120000)) {
        $process.Kill()
        throw 'Silent installer timed out'
    }
    if ($process.ExitCode -ne $Expected) { throw "Installer exited with $($process.ExitCode)" }
}

$installer = Join-Path $PWD 'installer.exe'
Invoke-Installer $installer
if ($Product -eq 'Blue Beta') {
    $uninstall = Join-Path $destination 'Uninstall.exe'
    $registration = Get-ItemProperty -LiteralPath $key
    if ($registration.DisplayVersion -ne $Build -or
        $registration.UninstallString -ne ('"' + $uninstall + '"') -or
        (Get-Item $installer).VersionInfo.ProductVersion -ne $Build) {
        throw 'Wrong beta registration or version'
    }
    $extra = Join-Path $destination 'unrelated.txt'
    Set-Content -LiteralPath $extra -Value 'preserve'
    Invoke-Installer $installer 1
    # /S _?=... keeps the unsuccessful NSIS process synchronous, so we
    # can assert its rejection before restoring the directory.
    $manual = Join-Path $destination 'manual'
    $outside = Join-Path $base 'outside'
    if (Test-Path -LiteralPath $outside) { throw 'Expected fresh junction test path' }
    Move-Item -LiteralPath $manual -Destination $outside
    New-Item -ItemType Junction -Path $manual -Target $outside | Out-Null
    Invoke-Installer $uninstall 1 "/S _?=$destination"
    if (!(Test-Path -LiteralPath (Join-Path $outside 'index.html')) -or
        !(Test-Path -LiteralPath (Join-Path $destination 'Blue.exe')) -or
        !(Test-Path -LiteralPath $link) -or !(Test-Path -LiteralPath $key)) {
        throw 'Refused uninstall modified the installation or followed a junction'
    }
    [System.IO.Directory]::Delete($manual)
    Move-Item -LiteralPath $outside -Destination $manual
    Invoke-Installer $uninstall
    # NSIS relaunches the uninstaller from a temporary directory.
    $deadline = [DateTime]::UtcNow.AddMinutes(2)
    while ((Test-Path -LiteralPath $uninstall) -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 250
    }
    if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $link) -or
        (Get-Content -LiteralPath $extra) -ne 'preserve' -or
        @(Get-ChildItem -Force -LiteralPath $destination).Count -ne 1) {
        throw 'Uninstall did not preserve only the unrelated file'
    }
    Remove-Item -LiteralPath $extra
    [System.IO.Directory]::Delete($destination)
    Invoke-Installer $installer
}
if (!(Test-Path -LiteralPath $link -PathType Leaf)) { throw 'Missing Start Menu shortcut' }
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
if ($shortcut.TargetPath -ne (Join-Path $destination 'Blue.exe')) { throw 'Wrong shortcut target' }
