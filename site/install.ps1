# Install Tokai on Windows:
#
#   irm https://rsaz.github.io/tokai/install.ps1 | iex
#
# Downloads the latest installer from GitHub Releases and installs it for the
# current user (no administrator prompt).
#
# Options (environment variables):
#   $env:TOKAI_VERSION = "v1.2.3"   install that release instead of the latest
#   $env:TOKAI_DRY_RUN = "1"        print what would happen, change nothing
#   $env:TOKAI_REPO = "owner/name"  install from a fork
#
# Source: https://github.com/rsaz/tokai/blob/main/site/install.ps1

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'  # Invoke-WebRequest is far faster without its progress bar.
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$repo = if ($env:TOKAI_REPO) { $env:TOKAI_REPO } else { 'rsaz/tokai' }
$version = if ($env:TOKAI_VERSION) { $env:TOKAI_VERSION } else { 'latest' }
# Only an explicit yes: [bool] of any non-empty string, "0" and "false" too, is true.
$dryRun = $env:TOKAI_DRY_RUN -in @('1', 'true', 'yes')

$api = if ($version -eq 'latest') {
  "https://api.github.com/repos/$repo/releases/latest"
} else {
  "https://api.github.com/repos/$repo/releases/tags/$version"
}

$headers = @{ 'User-Agent' = 'tokai-installer'; 'Accept' = 'application/vnd.github+json' }
$release = $null
try { $release = Invoke-RestMethod -Uri $api -Headers $headers } catch { }
# No stable release yet: GitHub's "latest" skips pre-releases, so take the newest release of any kind.
if (-not $release -and $version -eq 'latest') {
  $api = "https://api.github.com/repos/$repo/releases?per_page=1"
  try { $release = @(Invoke-RestMethod -Uri $api -Headers $headers)[0] } catch { }
  if ($release) { Write-Host 'No stable release yet; installing the newest pre-release.' }
}
if (-not $release) { throw "No release found at $api. See https://github.com/$repo/releases" }

$asset = $release.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
if (-not $asset) { throw "Release $($release.tag_name) has no Windows installer." }

$installer = Join-Path ([IO.Path]::GetTempPath()) $asset.name
Write-Host "Downloading $($asset.name)"
if ($dryRun) {
  Write-Host "would download: $($asset.browser_download_url) -> $installer"
  Write-Host "would run: $installer /S"
  return
}

Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $installer -UseBasicParsing
try {
  # /S: silent NSIS install into the user's profile.
  $process = Start-Process -FilePath $installer -ArgumentList '/S' -Wait -PassThru
  if ($process.ExitCode -ne 0) { throw "The installer exited with code $($process.ExitCode)." }
} finally {
  Remove-Item $installer -ErrorAction SilentlyContinue
}

Write-Host "Tokai $($release.tag_name) installed. Find it in the Start menu."
Write-Host "Windows may show a SmartScreen notice the first time: the build is not code-signed yet."
