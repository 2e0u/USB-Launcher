# Baut usb-launcher.exe und legt sie in dist\ ab.
# Nutzt automatisch die GNU-Toolchain, wenn kein MSVC-Linker vorhanden ist.

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

$toolchain = 'stable-x86_64-pc-windows-gnu'

# MinGW-Tools (dlltool/ld) fuer die GNU-Toolchain in den PATH legen.
$mingwCandidates = @(
    (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin'),
    'C:\mingw64\bin',
    'C:\msys64\mingw64\bin'
)
foreach ($candidate in $mingwCandidates) {
    if (Test-Path (Join-Path $candidate 'dlltool.exe')) {
        $env:PATH = "$candidate;$env:PATH"
        break
    }
}

Write-Host "Baue mit $toolchain ..." -ForegroundColor Cyan
cargo "+$toolchain" build --release
if ($LASTEXITCODE -ne 0) { throw "Build fehlgeschlagen." }

New-Item -ItemType Directory -Path dist -Force | Out-Null
try {
    Copy-Item "target\release\usb-launcher.exe" "dist\usb-launcher.exe" -Force
} catch {
    Write-Host "Hinweis: dist\usb-launcher.exe ist gerade in Benutzung (Programm laeuft noch)." -ForegroundColor Yellow
    Write-Host "Bitte die laufende usb-launcher.exe schliessen und erneut bauen." -ForegroundColor Yellow
    throw
}

$size = [math]::Round((Get-Item 'dist\usb-launcher.exe').Length / 1MB, 1)
Write-Host "Fertig: dist\usb-launcher.exe ($size MB)" -ForegroundColor Green
