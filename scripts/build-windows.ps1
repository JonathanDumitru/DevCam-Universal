# DevCam Windows Build Script
# Requires: Rust toolchain, FFmpeg development libraries

param(
    [switch]$Release,
    [switch]$Clean,
    [switch]$Package
)

$ErrorActionPreference = "Stop"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$TargetDir = Join-Path $ProjectRoot "target"
$DistDir = Join-Path $ProjectRoot "dist\windows"

Write-Host "DevCam Windows Build Script" -ForegroundColor Cyan
Write-Host "============================" -ForegroundColor Cyan

# Check prerequisites
function Check-Prerequisites {
    Write-Host "`nChecking prerequisites..." -ForegroundColor Yellow

    # Check Rust
    if (-not (Get-Command "cargo" -ErrorAction SilentlyContinue)) {
        Write-Error "Rust/Cargo not found. Install from https://rustup.rs"
        exit 1
    }
    Write-Host "  Rust: OK" -ForegroundColor Green

    # Check FFmpeg
    if (-not (Get-Command "ffmpeg" -ErrorAction SilentlyContinue)) {
        Write-Warning "FFmpeg not found in PATH. Encoding may fail at runtime."
    } else {
        Write-Host "  FFmpeg: OK" -ForegroundColor Green
    }
}

# Clean build artifacts
function Clean-Build {
    Write-Host "`nCleaning build artifacts..." -ForegroundColor Yellow

    if (Test-Path $TargetDir) {
        Remove-Item -Recurse -Force $TargetDir
        Write-Host "  Removed target directory" -ForegroundColor Green
    }

    if (Test-Path $DistDir) {
        Remove-Item -Recurse -Force $DistDir
        Write-Host "  Removed dist directory" -ForegroundColor Green
    }
}

# Build the project
function Build-Project {
    param([bool]$IsRelease)

    Write-Host "`nBuilding DevCam..." -ForegroundColor Yellow

    Push-Location $ProjectRoot
    try {
        if ($IsRelease) {
            Write-Host "  Building release..." -ForegroundColor Cyan
            cargo build --release
        } else {
            Write-Host "  Building debug..." -ForegroundColor Cyan
            cargo build
        }

        if ($LASTEXITCODE -ne 0) {
            Write-Error "Build failed"
            exit 1
        }

        Write-Host "  Build successful!" -ForegroundColor Green
    } finally {
        Pop-Location
    }
}

# Run tests
function Run-Tests {
    Write-Host "`nRunning tests..." -ForegroundColor Yellow

    Push-Location $ProjectRoot
    try {
        cargo test

        if ($LASTEXITCODE -ne 0) {
            Write-Error "Tests failed"
            exit 1
        }

        Write-Host "  All tests passed!" -ForegroundColor Green
    } finally {
        Pop-Location
    }
}

# Package for distribution
function Package-Distribution {
    Write-Host "`nPackaging for distribution..." -ForegroundColor Yellow

    # Create dist directory
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

    # Copy executable
    $ExePath = Join-Path $ProjectRoot "target\release\devcam.exe"
    if (-not (Test-Path $ExePath)) {
        Write-Error "Release executable not found. Run with -Release first."
        exit 1
    }

    Copy-Item $ExePath $DistDir
    Write-Host "  Copied devcam.exe" -ForegroundColor Green

    # Copy assets
    $AssetsDir = Join-Path $ProjectRoot "assets"
    if (Test-Path $AssetsDir) {
        Copy-Item -Recurse $AssetsDir (Join-Path $DistDir "assets")
        Write-Host "  Copied assets" -ForegroundColor Green
    }

    # Copy default config
    $ConfigDir = Join-Path $ProjectRoot "config"
    if (Test-Path $ConfigDir) {
        Copy-Item -Recurse $ConfigDir (Join-Path $DistDir "config")
        Write-Host "  Copied config" -ForegroundColor Green
    }

    # Create version file
    $Version = (cargo metadata --format-version 1 | ConvertFrom-Json).packages |
               Where-Object { $_.name -eq "devcam" } |
               Select-Object -ExpandProperty version

    $Version | Out-File (Join-Path $DistDir "VERSION.txt")
    Write-Host "  Created VERSION.txt ($Version)" -ForegroundColor Green

    # Create ZIP archive
    $ZipPath = Join-Path $ProjectRoot "dist\devcam-windows-$Version.zip"
    Compress-Archive -Path "$DistDir\*" -DestinationPath $ZipPath -Force
    Write-Host "  Created $ZipPath" -ForegroundColor Green

    Write-Host "`nPackaging complete!" -ForegroundColor Cyan
    Write-Host "Distribution: $DistDir" -ForegroundColor White
}

# Main execution
Check-Prerequisites

if ($Clean) {
    Clean-Build
}

Build-Project -IsRelease $Release
Run-Tests

if ($Package) {
    if (-not $Release) {
        Write-Warning "Packaging requires release build. Adding -Release flag."
        Build-Project -IsRelease $true
    }
    Package-Distribution
}

Write-Host "`nBuild completed successfully!" -ForegroundColor Green
