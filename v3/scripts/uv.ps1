<#
.SYNOPSIS
    Lanceur de tâches unifié pour Universe Viewer V3 (Windows PowerShell).
.EXAMPLE
    .\scripts\uv.ps1 check
    .\scripts\uv.ps1 test
    .\scripts\uv.ps1 test -Ignored
    .\scripts\uv.ps1 python
    .\scripts\uv.ps1 mutants
    .\scripts\uv.ps1 dev
    .\scripts\uv.ps1 e2e
    .\scripts\uv.ps1 astropy
    .\scripts\uv.ps1 release
#>
param(
    [Parameter(Position = 0)]
    [ValidateSet("help", "check", "test", "python", "mutants", "wasm", "dev", "e2e", "astropy", "release")]
    [string]$Task = "help",
    [switch]$Ignored,
    [switch]$Release,
    [int]$MutantsJobs = $(if ($env:MUTANTS_JOBS) { [int]$env:MUTANTS_JOBS } else { 4 })
)

$ErrorActionPreference = "Stop"
$V3Root = Split-Path -Parent $PSScriptRoot
$WebDir = Join-Path $V3Root "web"
$ValidationDir = Join-Path $V3Root "validation"

function Invoke-Checked {
    param([scriptblock]$Block)
    & $Block
    if ($LASTEXITCODE -ne 0) {
        throw "Commande échouée (code de sortie $LASTEXITCODE)"
    }
}

function Ensure-WebDeps {
    if (-not (Test-Path (Join-Path $WebDir "node_modules"))) {
        Write-Host ">> Installation des dépendances npm..." -ForegroundColor Cyan
        Push-Location $WebDir
        try { Invoke-Checked { npm install } } finally { Pop-Location }
    }
}

function Get-BuildVersion {
    $tomlPath = Join-Path $V3Root "Cargo.toml"
    $inWorkspacePkg = $false
    foreach ($rawLine in Get-Content $tomlPath) {
        $line = $rawLine.Trim()
        if ($line -match '^\[(.+)\]$') {
            $inWorkspacePkg = ($Matches[1] -eq 'workspace.package')
            continue
        }
        if ($inWorkspacePkg -and $line -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw "Impossible de lire [workspace.package].version dans $tomlPath"
}

function Build-Wasm {
    param([bool]$IsRelease)
    if (-not (Get-Command wasm-pack -ErrorAction SilentlyContinue)) {
        throw "wasm-pack introuvable. Installez-le via : cargo install wasm-pack"
    }
    Push-Location $V3Root
    try {
        $profileFlag = if ($IsRelease) { "--release" } else { "--dev" }
        Write-Host ">> Compilation uv-wasm ($profileFlag)..." -ForegroundColor Cyan
        Invoke-Checked {
            wasm-pack build crates/uv-wasm $profileFlag --target web --out-dir ../../web/src/wasm
        }
    } finally {
        Pop-Location
    }
}

switch ($Task) {
    "help" {
        Write-Host @"
Universe Viewer V3 — Commandes disponibles (depuis v3/) :
  .\scripts\uv.ps1 check            Formatage, Clippy (-D warnings), tests Rust et check wasm32
  .\scripts\uv.ps1 test [-Ignored]  Tests Rust (-Ignored pour exécuter les tests TDD en attente)
  .\scripts\uv.ps1 python           Compile uv-ffi et exécute les tests Python (unittest)
  .\scripts\uv.ps1 mutants          Lance cargo-mutants sur uv-core (.cargo/mutants.toml)
  .\scripts\uv.ps1 wasm [-Release]  Compile uv-wasm vers web/src/wasm
  .\scripts\uv.ps1 dev              Compile WASM (si wasm-pack dispo) et lance le serveur Vite
  .\scripts\uv.ps1 e2e              Typecheck + tests unitaires Vitest + tests fonctionnels Playwright
  .\scripts\uv.ps1 astropy          Génère les fixtures Astropy dans uv-core/tests/fixtures/
  .\scripts\uv.ps1 release          Construit le bundle de production + archive ZIP publiable
"@
    }

    "check" {
        Push-Location $V3Root
        try {
            Write-Host ">> cargo fmt --check" -ForegroundColor Cyan
            Invoke-Checked { cargo fmt --all -- --check }
            Write-Host ">> cargo clippy" -ForegroundColor Cyan
            Invoke-Checked { cargo clippy --workspace --all-targets -- -D warnings }
            Write-Host ">> cargo test" -ForegroundColor Cyan
            Invoke-Checked { cargo test --workspace }
            Write-Host ">> cargo check (wasm32)" -ForegroundColor Cyan
            Invoke-Checked { cargo check -p uv-wasm --target wasm32-unknown-unknown }
        } finally { Pop-Location }
    }

    "test" {
        Push-Location $V3Root
        try {
            if ($Ignored) {
                Invoke-Checked { cargo test --workspace -- --ignored }
            } else {
                Invoke-Checked { cargo test --workspace }
            }
        } finally { Pop-Location }
    }

    "python" {
        Push-Location $V3Root
        try {
            Write-Host ">> cargo build -p uv-ffi" -ForegroundColor Cyan
            Invoke-Checked { cargo build -p uv-ffi }
            Write-Host ">> python -m unittest discover -s python/tests -v" -ForegroundColor Cyan
            Invoke-Checked { python -m unittest discover -s python/tests -v }
        } finally { Pop-Location }
    }

    "mutants" {
        if (-not (Get-Command cargo-mutants -ErrorAction SilentlyContinue)) {
            throw "cargo-mutants introuvable. Installez-le via : cargo install --locked cargo-mutants"
        }
        Push-Location $V3Root
        try {
            Write-Host ">> cargo mutants -p uv-core -j $MutantsJobs" -ForegroundColor Cyan
            Invoke-Checked { cargo mutants -p uv-core -j $MutantsJobs }
        } finally { Pop-Location }
    }

    "wasm" {
        Build-Wasm -IsRelease:$Release
    }

    "dev" {
        if (Get-Command wasm-pack -ErrorAction SilentlyContinue) {
            Build-Wasm -IsRelease:$false
        } else {
            Write-Warning "wasm-pack absent : démarrage du shell Web sans binaire WASM."
        }
        Ensure-WebDeps
        Push-Location $WebDir
        try { Invoke-Checked { npm run dev } } finally { Pop-Location }
    }

    "e2e" {
        Ensure-WebDeps
        Push-Location $WebDir
        try {
            Invoke-Checked { npm run typecheck }
            Invoke-Checked { npm run test:unit }
            Invoke-Checked { npm run test:e2e }
        } finally { Pop-Location }
    }

    "astropy" {
        Push-Location $ValidationDir
        try {
            $venvPython = Join-Path $ValidationDir ".venv\Scripts\python.exe"
            if (-not (Test-Path $venvPython)) {
                Write-Host ">> Création du venv Python pour Astropy..." -ForegroundColor Cyan
                Invoke-Checked { python -m venv .venv }
                Invoke-Checked { & $venvPython -m pip install -r requirements.txt }
            }
            Write-Host ">> Génération des fixtures Astropy..." -ForegroundColor Cyan
            Invoke-Checked { & $venvPython validate_astropy.py }
        } finally { Pop-Location }
    }

    "release" {
        Build-Wasm -IsRelease:$true
        Ensure-WebDeps
        Push-Location $WebDir
        try {
            Invoke-Checked { npm run build }
        } finally { Pop-Location }

        $Version = Get-BuildVersion
        $OutDir = Join-Path $V3Root "dist"
        New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
        $ZipPath = Join-Path $OutDir "universe-viewer-v3-$Version-web.zip"
        if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
        Compress-Archive -Path (Join-Path $WebDir "dist\*") -DestinationPath $ZipPath
        Write-Host ">> Archive release prête : $ZipPath" -ForegroundColor Green
    }
}
