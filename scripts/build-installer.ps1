param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot
try {
    if ([string]::IsNullOrWhiteSpace($Version)) {
        $cargo = Get-Content "Cargo.toml" -Raw
        if ($cargo -match '(?m)^version\s*=\s*"([^"]+)"') {
            $Version = $Matches[1]
        } else {
            throw "Não foi possível ler a versão em Cargo.toml."
        }
    }

    Write-Host "==> Versão: $Version" -ForegroundColor Cyan

    Write-Host "==> Executando cargo test..." -ForegroundColor Cyan
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "cargo test falhou com código $LASTEXITCODE" }

    Write-Host "==> Compilando release..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release falhou com código $LASTEXITCODE" }

    $DistDir = Join-Path $RepoRoot "dist"
    $StageDir = Join-Path $DistDir "portable-stage"
    if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $StageDir "modules") -Force | Out-Null

    Copy-Item "target\release\rusty-mode-wc-gui.exe" $StageDir
    Copy-Item "target\release\rusty-mode-wc.exe" $StageDir
    Copy-Item "config.toml.example" $StageDir
    Copy-Item "README.md" $StageDir
    Copy-Item "modules\AMDFamily17.bin" (Join-Path $StageDir "modules")
    Copy-Item "modules\IntelMSR.bin" (Join-Path $StageDir "modules")
    Copy-Item "modules\COPYING" (Join-Path $StageDir "modules")

    $ZipPath = Join-Path $DistDir "rusty-mode-wc-v$Version-windows-x64-portable.zip"
    if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
    Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath
    Remove-Item $StageDir -Recurse -Force
    Write-Host "==> Pacote portátil gerado: $ZipPath" -ForegroundColor Green

    $Iscc = @(
        "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        "C:\Program Files\Inno Setup 6\ISCC.exe"
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1

    if (-not $Iscc) {
        $cmd = Get-Command iscc -ErrorAction SilentlyContinue
        if ($cmd) { $Iscc = $cmd.Source }
    }

    if ($Iscc) {
        Write-Host "==> Compilando instalador com Inno Setup ($Iscc)..." -ForegroundColor Cyan
        & $Iscc "/DMyAppVersion=$Version" "installer\rusty-mode-wc.iss"
        if ($LASTEXITCODE -ne 0) { throw "ISCC.exe falhou com código $LASTEXITCODE" }
    } else {
        Write-Warning "ISCC.exe (Inno Setup 6) não encontrado. Instale com: winget install JRSoftware.InnoSetup"
    }

    $FilesToHash = Get-ChildItem $DistDir -File | Where-Object { $_.Name -ne "SHA256SUMS.txt" }
    $HashLines = foreach ($f in $FilesToHash) {
        $h = (Get-FileHash $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$h  $($f.Name)"
    }
    Set-Content -Path (Join-Path $DistDir "SHA256SUMS.txt") -Value $HashLines -Encoding UTF8
    Write-Host "==> Concluído! Arquivos em $DistDir" -ForegroundColor Green
}
finally {
    Pop-Location
}
