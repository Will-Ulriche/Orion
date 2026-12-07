$ErrorActionPreference = "Stop"

$tauriDir = Join-Path $HOME ".tauri"
$keyPath = Join-Path $tauriDir "orion.key"
$passwordPath = Join-Path $tauriDir "orion.key.password"

if (-not (Test-Path $keyPath)) {
  Write-Error "Clé privée introuvable : $keyPath"
  exit 1
}

$prevKey = $env:TAURI_SIGNING_PRIVATE_KEY
$prevPassword = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD

try {
  $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $keyPath -Raw).Trim()
  if (Test-Path $passwordPath) {
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content $passwordPath -Raw).Trim()
  }

  Write-Host "Build signé Orion en cours avec la clé $keyPath..." -ForegroundColor Cyan
  npm run tauri build
  if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
  }
}
finally {
  if ($null -eq $prevKey) {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue
  } else {
    $env:TAURI_SIGNING_PRIVATE_KEY = $prevKey
  }

  if ($null -eq $prevPassword) {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
  } else {
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $prevPassword
  }
}
