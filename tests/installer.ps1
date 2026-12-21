# Only run on a disposable GitHub-hosted Windows VM.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This integration test is for a disposable hosted runner only.'
}
$folder = Join-Path $env:LOCALAPPDATA 'Programs\Pulse'
$app = Join-Path $folder 'Pulse.exe'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'Pulse.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Pulse.lnk'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$pref = 'HKCU:\Software\PulseTray'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{D13052B5-B61B-4D76-A730-5AF60F428182}_is1'
function Read-Startup {
    (Get-ItemProperty -LiteralPath $run -ErrorAction SilentlyContinue).PulseTray
}
if ((Test-Path $folder) -or (Test-Path $menu) -or (Test-Path $desktop) -or (Test-Path $pref) -or (Test-Path $uninstall) -or (Read-Startup)) {
    throw 'Unexpected pre-existing Pulse data'
}
function Invoke-Wizard([string]$File, [string]$Options) {
    $p = Start-Process -FilePath $File -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- $Options" -PassThru
    if (!$p.WaitForExit(60000) -or $p.ExitCode -ne 0) { throw "Setup failed ($File) with exit code $($p.ExitCode)" }
}
function Check-Install {
    if (!(Test-Path $app) -or !(Test-Path $menu)) { throw 'Missing program or shortcut' }
    if ((Get-FileHash $app).Hash -ne (Get-FileHash out/Pulse.exe).Hash) { throw 'Wrong installed binary' }
    $arp = Get-ItemProperty -LiteralPath $uninstall
    if ($arp.DisplayName -ne 'Pulse' -or $arp.DisplayVersion -ne '1.0.0') { throw 'Missing Installed Apps metadata' }
    if ((Get-Item $app).VersionInfo.ProductVersion -ne '1.0.0') { throw 'Missing executable version' }
    $links = (New-Object -ComObject WScript.Shell)
    if ($links.CreateShortcut($menu).TargetPath -ne $app) { throw 'Incorrect Start shortcut' }
}
function Check-Uninstall {
    $remove = (Get-ItemProperty -LiteralPath $uninstall).UninstallString.Trim('"')
    if ((Split-Path $remove) -ne $folder) { throw 'Unexpected uninstall path' }
    Invoke-Wizard $remove ''
    Start-Sleep -Seconds 2
    foreach ($path in @($app,$menu,$desktop,$uninstall,$pref,$remove)) {
        if (Test-Path -LiteralPath $path) { throw "Leftover after uninstall: $path" }
    }
    if (Read-Startup) { throw 'Startup entry left behind' }
}
Invoke-Wizard './out/PulseSetup.exe' '/LANG=russian'
Check-Install
if ((Read-Startup) -or (Test-Path $desktop)) { throw 'Unexpected default autostart or desktop shortcut' }
Write-Host 'Fresh install passed'
Check-Uninstall
if (Test-Path './out/previous.exe') {
    Invoke-Wizard './out/previous.exe' '/LANG=russian'
    if ((Get-Item $app).VersionInfo.ProductVersion -ne '0.3.0') { throw 'Wrong upgrade baseline' }
    New-Item -Path $pref -Force | Out-Null
    New-ItemProperty $pref Options -Value 12775 -PropertyType DWord | Out-Null
    Invoke-Wizard './out/PulseSetup.exe' '/LANG=russian'
    Check-Install
    if ((Get-ItemProperty $pref).Options -ne 12775) { throw 'Preferences lost during upgrade' }
    Write-Host 'Upgrade from 0.3.0 passed'
    Check-Uninstall
}
New-Item -Path $pref -Force | Out-Null
New-ItemProperty $pref Options -Value 13 -PropertyType DWord | Out-Null
if (!(Test-Path $run)) { New-Item -Path $run | Out-Null }
New-ItemProperty $run PulseTray -Value '"C:\Downloads\Pulse (2).exe" --tray' -PropertyType String | Out-Null
Invoke-Wizard './out/PulseSetup.exe' '/LANG=russian /TASKS=desktopicon'
Check-Install
if ((Read-Startup) -ne ('"' + $app + '" --tray') -or !(Test-Path -LiteralPath $desktop)) { throw 'Migration failed' }
Write-Host 'Portable migration passed'
Invoke-Wizard './out/PulseSetup.exe' '/LANG=english'
Check-Install
if ((Get-ItemProperty $pref).Options -ne 13 -or (Read-Startup) -ne ('"' + $app + '" --tray')) { throw 'Lost settings on reinstall' }
Write-Host 'In-place reinstall passed'
Check-Uninstall
Write-Host 'Uninstall and cleanup passed'
