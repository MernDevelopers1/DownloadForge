<#
.SYNOPSIS
Registers DownloadForge Native Messaging Hosts in the Windows Registry for Chrome, Edge, Brave, and Firefox.
#>
[CmdletBinding()]
param(
  [ValidateSet('Chrome','Edge','Brave','Firefox')][string]$Browser = 'Chrome',
  [string]$ExtensionId,
  [string]$HostPath = (Join-Path $PSScriptRoot '..\target\release\downloadforge-bridge.exe')
)

$ErrorActionPreference = 'Stop'
$resolvedHost = (Resolve-Path -LiteralPath $HostPath -ErrorAction SilentlyContinue)
if (-not $resolvedHost) {
  $resolvedHost = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\debug\downloadforge-bridge.exe')).Path
} else {
  $resolvedHost = $resolvedHost.Path
}

$hostName = 'com.downloadforge.nativehost'
$installDirectory = Join-Path $env:USERPROFILE '.downloadforge\NativeMessaging'
New-Item -ItemType Directory -Path $installDirectory -Force | Out-Null

$allowedIdsPath = Join-Path $PSScriptRoot '..\extension\allowed-ids.json'
$allowedIds = if (Test-Path $allowedIdsPath) { (Get-Content $allowedIdsPath -Raw | ConvertFrom-Json) } else { $null }

$manifestPath = Join-Path $installDirectory "$Browser.json"
$manifest = [ordered]@{
  name = $hostName
  description = 'DownloadForge Native Host Bridge'
  path = $resolvedHost
  type = 'stdio'
}

if ($Browser -eq 'Firefox') {
  $ffList = if ($allowedIds -and $allowedIds.firefox) { @($allowedIds.firefox) } else { @('downloadforge@native.local', 'awesome-downloader@morluto.local') }
  if ($ExtensionId) { $ffList = @($ExtensionId) + $ffList }
  $manifest.allowed_extensions = ($ffList | Select-Object -Unique)
  $key = "HKCU:\Software\Mozilla\NativeMessagingHosts\$hostName"
} else {
  $crList = if ($allowedIds -and $allowedIds.chromium) { @($allowedIds.chromium) } else { @('knldjmfmopnpolahpmmgbagdohdnhkik', 'enfndmailbgoackchcchkpnemhakhoci', 'dbnjkkbpijeedjeobakkomeninodanfi') }
  if ($ExtensionId) { $crList = @($ExtensionId) + $crList }
  $origins = ($crList | Select-Object -Unique) | ForEach-Object { "chrome-extension://$_/" }
  $manifest.allowed_origins = $origins
  if ($Browser -eq 'Edge') {
    $key = "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\$hostName"
  } elseif ($Browser -eq 'Brave') {
    $key = "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\$hostName"
  } else {
    $key = "HKCU:\Software\Google\Chrome\NativeMessagingHosts\$hostName"
  }
}

$newContent = $manifest | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText($manifestPath, $newContent, [System.Text.UTF8Encoding]::new($false))
New-Item -Path $key -Force | Out-Null
Set-Item -LiteralPath $key -Value $manifestPath
Write-Output "[DownloadForge] Registered $Browser bridge at $manifestPath"
