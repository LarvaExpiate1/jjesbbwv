$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$compiler = Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
if (!$compiler) {
    $compiler = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
        Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}
if (!$compiler) { throw 'Inno Setup 6.6+ is required' }
if (!(Test-Path "$root\out\Pulse.exe")) { throw 'Run build.cmd first' }
& $compiler /Qp "$PSScriptRoot\Pulse.iss"
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
$setup = "$root\out\PulseSetup.exe"
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  PulseSetup.exe" | Set-Content "$setup.sha256" -Encoding ascii
Write-Host "PulseSetup.exe SHA256 $hash"
