# Fait analyser un dossier par Windows Defender (GitHub Actions) : fichiers, puis lancement de chaque lynxi.exe et
# installation de chaque Lynxi-Setup.exe avec la protection en temps réel. Échoue si quelque chose est signalé.
param([string]$dir)
if ($env:GITHUB_ACTIONS -ne "true") { throw "Seulement dans GitHub Actions : ce script change les réglages de Defender." }
$ErrorActionPreference = "Continue"
$dir = (Resolve-Path $dir).Path

# Les machines de GitHub excluent leurs disques de l'analyse : il faut retirer ces exclusions.
$p = Get-MpPreference
if ($p.ExclusionPath) { Remove-MpPreference -ExclusionPath $p.ExclusionPath }
Set-MpPreference -DisableArchiveScanning $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -PUAProtection Enabled -CloudBlockLevel High
$bin = (Get-ChildItem "$env:ProgramData\Microsoft\Windows Defender\Platform\*\MpCmdRun.exe" -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1).FullName
if (-not $bin) { $bin = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe" }
& $bin -SignatureUpdate | Select-Object -Last 2
& $bin -ValidateMapsConnection | Select-Object -Last 2
Get-MpComputerStatus | Format-List AMServiceEnabled, RealTimeProtectionEnabled, AntivirusSignatureVersion, AMEngineVersion | Out-String | Write-Host

$bad = 0
foreach ($f in Get-ChildItem $dir -Recurse -File -Include *.exe, *.dll) {
  $out = & $bin -Scan -ScanType 3 -File $f.FullName -DisableRemediation
  $code = $LASTEXITCODE
  Write-Host ("{0}  {1}  {2}" -f $(if ($code -eq 0) { "clean " } else { "FLAGGED($code)" }), (Get-FileHash $f.FullName).Hash.ToLower(), $f.FullName.Substring($dir.Length))
  if ($code -ne 0) { $bad++; $out | ForEach-Object { Write-Host "    $_" } }
}

Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false
Start-Sleep 5
Write-Host "Real-time protection: $((Get-MpComputerStatus).RealTimeProtectionEnabled)"
foreach ($f in Get-ChildItem $dir -Recurse -File -Filter lynxi.exe) {
  try {
    $r = Start-Process $f.FullName -PassThru -ErrorAction Stop
    Start-Sleep 40
    Write-Host "run $($f.FullName.Substring($dir.Length)): $(if ($r.HasExited) { "exited, code $($r.ExitCode)" } else { "running" })"
  } catch { Write-Host "run $($f.FullName.Substring($dir.Length)): refused ($_)" }
  Stop-Process -Name lynxi, msedgewebview2 -Force -ErrorAction SilentlyContinue
  Start-Sleep 2
}
# Installation comme chez un utilisateur : fichier marqué « venu d'Internet », protection en temps réel.
foreach ($f in Get-ChildItem $dir -Recurse -File -Filter Lynxi-Setup.exe) {
  Set-Content -Path $f.FullName -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3`r`nHostUrl=https://github.com/Spkyspp/lynxi/releases"
  $to = Join-Path $env:TEMP ("lynxi-" + [guid]::NewGuid().ToString("N"))
  try {
    # Sans « -Wait » : l'installateur lance Lynxi à la fin, et « -Wait » attendrait aussi que Lynxi se ferme.
    # Sans l'explorateur (UseShellExecute) : la question « Voulez-vous ouvrir ce fichier ? » attendrait un clic.
    $i = [Diagnostics.ProcessStartInfo]::new($f.FullName, "/S /D=$to")
    $i.UseShellExecute = $false
    $s = [Diagnostics.Process]::Start($i)
    if (-not $s.WaitForExit(180000)) { $bad++; Write-Host "install: still running after 3 minutes" }
    Start-Sleep 40
    Write-Host "install $($f.FullName.Substring($dir.Length)): $(if (Test-Path "$to\lynxi.exe") { "ok" } else { $bad++; "lynxi.exe is missing" }), Lynxi $(if (Get-Process lynxi -ErrorAction SilentlyContinue) { "running" } else { "not running" })"
  } catch { $bad++; Write-Host "install $($f.FullName.Substring($dir.Length)): refused ($_)" }
  Stop-Process -Name lynxi, msedgewebview2 -Force -ErrorAction SilentlyContinue
  Start-Sleep 2
}
$found = Get-MpThreatDetection
if ($found) {
  $bad++
  Get-MpThreat | Format-List ThreatName, CategoryID, SeverityID, DidThreatExecute, Resources | Out-String -Width 300 | Write-Host
  $found | Format-List ProcessName, Resources, InitialDetectionTime | Out-String -Width 300 | Write-Host
}
if ($bad) { Write-Host "::error::Windows Defender flagged something (see above)"; exit 1 }
Write-Host "Nothing flagged."
