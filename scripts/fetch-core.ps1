# Downloads the latest Mihomo core into ./resources/mihomo.exe so it can be
# bundled directly inside the Windows installer (no manual download on first run).
param(
    [string]$Mirror = "",
    [string]$Arch = "amd64"
)

$ErrorActionPreference = "Stop"
$Repo = "https://github.com/MetaCubeX/mihomo/releases"
function Apply-Mirror([string]$Url) {
    if ([string]::IsNullOrWhiteSpace($Mirror)) { return $Url }
    return "$($Mirror.TrimEnd('/'))/$Url"
}

$versionUrl = Apply-Mirror "$Repo/latest/download/version.txt"
Write-Host "Fetching latest Mihomo version from $versionUrl ..."
$version = (Invoke-RestMethod -Uri $versionUrl).Trim()
$flavor = if ($Arch -eq "amd64") { "-compatible" } else { "" }
$asset = "mihomo-windows-$Arch$flavor-$version.zip"
$downloadUrl = Apply-Mirror "$Repo/download/$version/$asset"

$outDir = Join-Path $PSScriptRoot "..\resources"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$tmpZip = Join-Path $env:TEMP $asset
Write-Host "Downloading $downloadUrl ..."
Invoke-WebRequest -Uri $downloadUrl -OutFile $tmpZip

$tmpExtract = Join-Path $env:TEMP "mihomo-extract-$version"
if (Test-Path $tmpExtract) { Remove-Item -Recurse -Force $tmpExtract }
Expand-Archive -Path $tmpZip -DestinationPath $tmpExtract -Force
$exe = Get-ChildItem -Path $tmpExtract -Filter "*.exe" | Select-Object -First 1
if (-not $exe) { throw "No .exe found inside $asset" }

$dest = Join-Path $outDir "mihomo.exe"
Copy-Item -Path $exe.FullName -Destination $dest -Force
Remove-Item -Force $tmpZip
Remove-Item -Recurse -Force $tmpExtract
Write-Host "Bundled Mihomo $version -> $dest"

# Bundle GeoIP / GeoSite databases so Mihomo starts cleanly offline without hitting GitHub.
$GeoRepo = "https://github.com/MetaCubeX/meta-rules-dat/releases/latest/download"
foreach ($geo in @("geoip.metadb", "geoip.dat", "geosite.dat", "country.mmdb")) {
    $geoDest = Join-Path $outDir $geo
    if (-not (Test-Path $geoDest)) {
        $geoUrl = Apply-Mirror "$GeoRepo/$geo"
        Write-Host "Downloading $geoUrl ..."
        Invoke-WebRequest -Uri $geoUrl -OutFile $geoDest
    }
}
