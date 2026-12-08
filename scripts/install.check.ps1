# Self-check for site/install.ps1's TOKAI_DRY_RUN switch, with GitHub, the
# download and the installer faked. Run: pwsh scripts/install.check.ps1
$ErrorActionPreference = 'Stop'
$installer = Join-Path $PSScriptRoot '../site/install.ps1'

function Invoke-RestMethod {
  [pscustomobject]@{
    tag_name = 'v9.9.9'
    assets = @([pscustomobject]@{ name = 'Tokai_9.9.9_x64-setup.exe'; browser_download_url = 'https://x/Tokai_9.9.9_x64-setup.exe' })
  }
}
function Invoke-WebRequest { param($Uri, $OutFile, [switch]$UseBasicParsing) $global:tokaiDownloads++ }
function Start-Process { param($FilePath, $ArgumentList, [switch]$Wait, [switch]$PassThru) [pscustomobject]@{ ExitCode = 0 } }

$failures = @()
foreach ($case in @(
    @{ value = '1'; dry = $true }, @{ value = 'true'; dry = $true }, @{ value = 'yes'; dry = $true },
    @{ value = '0'; dry = $false }, @{ value = 'false'; dry = $false }, @{ value = ''; dry = $false })) {
  $global:tokaiDownloads = 0
  $env:TOKAI_DRY_RUN = $case.value
  & $installer *> $null
  $wasDry = $global:tokaiDownloads -eq 0
  if ($wasDry -ne $case.dry) { $failures += "TOKAI_DRY_RUN='$($case.value)': dry run $wasDry, want $($case.dry)" }
}
Remove-Item Env:TOKAI_DRY_RUN -ErrorAction SilentlyContinue
if ($failures) { $failures | ForEach-Object { Write-Host "FAIL $_" }; exit 1 }
Write-Host 'install.ps1 checks passed'
