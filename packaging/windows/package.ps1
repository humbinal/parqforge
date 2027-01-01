#Requires -Version 7.3
param(
    [Parameter(Mandatory)]
    [ValidateSet('x86_64', 'aarch64')]
    [string] $Architecture,
    [string] $Tag
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$metadata = cargo metadata --locked --format-version 1 --no-deps | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -eq 'parqforge-desktop').version
if ($Tag -and $Tag -cne "v$version") {
    throw "Release tag $Tag does not match desktop version $version"
}

$target = "$Architecture-pc-windows-msvc"
$targetArgs = @()
$output = $metadata.target_directory
if ($target -ne (rustc --print host-tuple) -or $env:CARGO_BUILD_TARGET) {
    $targetArgs = @('--target', $target)
    $output = Join-Path $output $target
}
$bin = Join-Path $output 'release'
$dist = New-Item -ItemType Directory -Force -Path "$($metadata.workspace_root)/target/dist"
$base = Join-Path $dist.FullName "ParqForge-v$version-windows-$Architecture"
$machine, $platform = if ($Architecture -eq 'aarch64') { 'Arm64', 'Arm64' } else { 'Amd64', 'x64' }

cargo build --locked --release @targetArgs -p parqforge-desktop -p parqforge-cli

# Both packages must contain the same native executables, even when cross-compiling.
$files = @{
    'ParqForge.exe' = Join-Path $bin 'ParqForge.exe'
    'bin/pqx.exe'   = Join-Path $bin 'pqx.exe'
}
foreach ($path in $files.Values) {
    $pe = [System.Reflection.PortableExecutable.PEReader]::new([IO.File]::OpenRead($path))
    try {
        $actual = $pe.PEHeaders.CoffHeader.Machine.ToString()
        if ($actual -ne $machine) { throw "$path targets $actual, expected $machine" }
    } finally {
        $pe.Dispose()
    }
}

cargo wix -p parqforge-desktop @targetArgs --no-build --nocapture --output "$base.msi"
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase("$base.msi", 0)
$query = $database.OpenView("SELECT Value FROM Property WHERE Property = 'ProductVersion'")
$query.Execute()
$productVersion = $query.Fetch().StringData(1)
$query.Close()
if ($productVersion -ne $version) { throw "MSI version $productVersion does not match $version" }
$summary = $database.SummaryInformation(0)
# PID_TEMPLATE contains the platform and language. PID_PAGECOUNT is the minimum installer version.
if (($summary.Property(7) -split ';')[0] -ne $platform) { throw "Expected a $platform MSI" }
if ($platform -eq 'Arm64' -and $summary.Property(14) -lt 500) { throw 'Arm64 requires Windows Installer 5.0' }

$zip = [IO.Compression.ZipArchive]::new([IO.File]::Create("$base.zip"), 'Create')
try {
    foreach ($entry in $files.GetEnumerator()) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $entry.Value, $entry.Key) | Out-Null
    }
} finally {
    $zip.Dispose()
}
