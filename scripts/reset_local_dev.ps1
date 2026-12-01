<#
.SYNOPSIS
  Réinitialisation locale du poste de développement Orion (SQLite + WAL/SHM + cache WebView).

.DESCRIPTION
  Mode simulation par défaut (-DryRun est actif tant que -Execute n'est pas fourni).
  Crée une sauvegarde horodatée avant de nettoyer %APPDATA%\com.orion.app\orion.sqlite*
  ainsi que l'état local WebView2 d'Orion si demandé.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\scripts\reset_local_dev.ps1
  powershell -ExecutionPolicy Bypass -File .\scripts\reset_local_dev.ps1 -Execute
#>
param(
  [switch]$Execute,
  [switch]$ClearWebViewStorage
)

$ErrorActionPreference = 'Stop'

$appIdentifier = 'com.orion.app'
$appDataDir = Join-Path $env:APPDATA $appIdentifier
$localAppDataDir = Join-Path $env:LOCALAPPDATA $appIdentifier
$dbFiles = @(
  (Join-Path $appDataDir 'orion.sqlite'),
  (Join-Path $appDataDir 'orion.sqlite-wal'),
  (Join-Path $appDataDir 'orion.sqlite-shm')
)

Write-Host '=== ORION : Réinitialisation locale pré-commercialisation ===' -ForegroundColor Cyan
Write-Host ("Dossier SQLite : {0}" -f $appDataDir)
Write-Host ("Mode           : {0}" -f ($(if ($Execute) { 'EXECUTION REELLE' } else { 'SIMULATION (Dry-Run)' })))
Write-Host ''

# 1. Vérifier qu'Orion n'est pas en cours d'exécution (verrou SQLite/WAL)
$runningProcs = Get-Process -ErrorAction SilentlyContinue | Where-Object {
  $_.ProcessName -match 'orion|tauri-app'
}
if ($runningProcs) {
  $names = ($runningProcs | Select-Object -ExpandProperty ProcessName -Unique) -join ', '
  throw "Fermez d'abord l'application Orion ($names) avant de sauvegarder ou réinitialiser SQLite."
}

$existingDbFiles = $dbFiles | Where-Object { Test-Path $_ }
if (-not $existingDbFiles) {
  Write-Host 'Aucun fichier orion.sqlite / -wal / -shm trouvé localement.' -ForegroundColor Yellow
} else {
  Write-Host 'Fichiers SQLite détectés :' -ForegroundColor Green
  foreach ($file in $existingDbFiles) {
    $info = Get-Item $file
    Write-Host ("  - {0} ({1} octets)" -f $info.FullName, $info.Length)
  }
}

$webViewStorageDir = Join-Path $localAppDataDir 'EBWebView\Default\Local Storage'
if ($ClearWebViewStorage -and (Test-Path $webViewStorageDir)) {
  Write-Host ("Cache localStorage WebView2 détecté : {0}" -f $webViewStorageDir) -ForegroundColor Green
}

if (-not $Execute) {
  Write-Host ''
  Write-Host 'Simulation terminée : aucune modification effectuée.' -ForegroundColor Cyan
  Write-Host 'Pour exécuter réellement :' -ForegroundColor White
  Write-Host '  powershell -ExecutionPolicy Bypass -File .\scripts\reset_local_dev.ps1 -Execute'
  Write-Host 'Ajoutez -ClearWebViewStorage pour effacer aussi le localStorage WebView2.'
  exit 0
}

# 2. Demande de confirmation explicite
$confirmation = Read-Host 'Tapez RAZ-ORION-LOCAL pour confirmer la sauvegarde puis la suppression de la base SQLite locale'
if ($confirmation -ne 'RAZ-ORION-LOCAL') {
  Write-Host 'Opération annulée.' -ForegroundColor Yellow
  exit 1
}

# 3. Sauvegarde horodatée avant suppression
if ($existingDbFiles) {
  $timestamp = Get-Date -Format 'yyyyMMdd-HHmmss'
  $backupDir = Join-Path $appDataDir ("backups\pre-release-{0}" -f $timestamp)
  New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
  foreach ($file in $existingDbFiles) {
    Copy-Item -Path $file -Destination $backupDir -Force
  }
  Write-Host ("Sauvegarde créée dans : {0}" -f $backupDir) -ForegroundColor Green

  foreach ($file in $existingDbFiles) {
    Remove-Item -Path $file -Force
    Write-Host ("Supprimé : {0}" -f $file) -ForegroundColor DarkYellow
  }
}

# 4. Optionnel : purge du localStorage WebView2
if ($ClearWebViewStorage -and (Test-Path $webViewStorageDir)) {
  Remove-Item -Path $webViewStorageDir -Recurse -Force
  Write-Host ("Purge WebView2 localStorage effectuée : {0}" -f $webViewStorageDir) -ForegroundColor DarkYellow
}

Write-Host ''
Write-Host 'Réinitialisation locale terminée.' -ForegroundColor Green
Write-Host 'Au prochain lancement, Orion recréera une base SQLite vierge (migrations 01..32)'
Write-Host 'et affichera la première connexion en ligne pour votre compte SUPER_ADMIN.'
