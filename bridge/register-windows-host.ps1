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

$manifestPath = Join-Path $installDirectory "$Browser.json"
$manifest = [ordered]@{
  name = $hostName
  description = 'DownloadForge Native Host Bridge'
  path = $resolvedHost
  type = 'stdio'
}

if ($Browser -eq 'Firefox') {
  $id = if ($ExtensionId) { $ExtensionId } else { 'downloadforge@native.local' }
  $manifest.allowed_extensions = @($id, 'awesome-downloader@morluto.local')
  $key = "HKCU:\Software\Mozilla\NativeMessagingHosts\$hostName"
} elseif ($Browser -eq 'Edge') {
  $manifest.allowed_origins = @("chrome-extension://$ExtensionId/")
  $key = "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\$hostName"
} elseif ($Browser -eq 'Brave') {
  $manifest.allowed_origins = @("chrome-extension://$ExtensionId/")
  $key = "HKCU:\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\$hostName"
} else {
  $manifest.allowed_origins = @("chrome-extension://$ExtensionId/")
  $key = "HKCU:\Software\Google\Chrome\NativeMessagingHosts\$hostName"
}

$newContent = $manifest | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText($manifestPath, $newContent, [System.Text.UTF8Encoding]::new($false))
New-Item -Path $key -Force | Out-Null
Set-Item -LiteralPath $key -Value $manifestPath
Write-Output "[DownloadForge] Registered $Browser bridge at $manifestPath"
