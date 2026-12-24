$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

$target = 'x86_64-pc-windows-msvc'
$archiveName = 'cef_binary_156.0.31+ge603d97+chromium-156.0.8078.100_windows64_minimal.tar.bz2'
$archiveSha256 = 'C691636862B5F6BAB05E76D77BD1B57799659552A25A5BC8B7EAA365DE6E63FD'
$archiveStem = $archiveName.Substring(0, $archiveName.Length - '.tar.bz2'.Length)
$cache = Join-Path $PWD '.cache\cef'
$official = Join-Path $cache $archiveStem
$archive = Join-Path $cache $archiveName
$archiveMetadata = Join-Path $official 'archive.json'
$dist = Join-Path $PWD 'dist'
$staging = Join-Path $dist ('.windows-package-' + [guid]::NewGuid().ToString('N'))
$published = Join-Path $dist 'Jixo Browser Windows x64'

New-Item -ItemType Directory -Path $cache -Force | Out-Null
New-Item -ItemType Directory -Path $dist -Force | Out-Null

if (-not (Test-Path -LiteralPath $archiveMetadata -PathType Leaf)) {
    if ($env:JIXO_CEF_ARCHIVE) {
        $archive = [System.IO.Path]::GetFullPath($env:JIXO_CEF_ARCHIVE)
    } elseif (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
        $url = "https://cef-builds.spotifycdn.com/$archiveName"
        & curl.exe --fail --show-error --silent --location --retry 3 --output $archive $url
        if ($LASTEXITCODE -ne 0) { throw "CEF download failed with exit code $LASTEXITCODE" }
    }

    if (-not (Test-Path -LiteralPath $archive -PathType Leaf)) {
        throw "CEF archive was not found at $archive"
    }
    $actualHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
    if ($actualHash -ne $archiveSha256) {
        throw "CEF archive SHA-256 mismatch. Expected $archiveSha256, got $actualHash"
    }
    & tar.exe -xjf $archive -C $cache
    if ($LASTEXITCODE -ne 0) { throw "CEF extraction failed with exit code $LASTEXITCODE" }

    # cef-dll-sys expects download-cef's layout and archive descriptor even
    # when CEF_PATH points at an already verified, locally unpacked archive.
    Get-ChildItem (Join-Path $official 'Release') -File -Filter '*.dll' |
        Copy-Item -Destination $official -Force
    Get-ChildItem (Join-Path $official 'Resources') -Force |
        Copy-Item -Destination $official -Recurse -Force
    $archiveSha1 = (Get-FileHash -LiteralPath $archive -Algorithm SHA1).Hash.ToLowerInvariant()
    [ordered]@{
        type = 'minimal'
        name = $archiveStem
        sha1 = $archiveSha1
    } | ConvertTo-Json | Set-Content -LiteralPath $archiveMetadata -Encoding utf8NoBOM
}

$release = Join-Path $official 'Release'
$resources = Join-Path $official 'Resources'
$importLibrary = Join-Path $release 'libcef.lib'
if (-not (Test-Path -LiteralPath $importLibrary -PathType Leaf)) {
    throw "The pinned CEF package is missing $importLibrary"
}
if (-not (Test-Path -LiteralPath (Join-Path $resources 'locales') -PathType Container)) {
    throw 'The pinned CEF package is missing its locale resources.'
}
if (-not (Test-Path -LiteralPath (Join-Path $release 'bootstrap.exe') -PathType Leaf)) {
    throw 'The pinned CEF package is missing its official Windows GUI bootstrap.'
}

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path -LiteralPath $vswhere -PathType Leaf)) {
    throw 'Visual Studio Build Tools could not be located. Install the MSVC x64 tools and CMake.'
}
$vsInstall = (& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
if ([string]::IsNullOrWhiteSpace($vsInstall)) {
    throw 'Visual Studio Build Tools with the x64 MSVC compiler are required.'
}
$vsDevCmd = Join-Path $vsInstall 'Common7\Tools\VsDevCmd.bat'
$environmentLines = @(& $env:ComSpec /d /s /c ('call "' + $vsDevCmd + '" -no_logo -arch=x64 -host_arch=x64 && set'))
if ($LASTEXITCODE -ne 0) { throw 'Could not load the Visual Studio x64 build environment.' }
foreach ($line in $environmentLines) {
    $separator = $line.IndexOf('=')
    if ($separator -gt 0) {
        $name = $line.Substring(0, $separator)
        $value = $line.Substring($separator + 1)
        Set-Item -LiteralPath "Env:$name" -Value $value
    }
}

$toolchainFile = Join-Path $PWD 'rust-toolchain.toml'
$toolchainMatch = [regex]::Match(
    (Get-Content -LiteralPath $toolchainFile -Raw),
    '(?m)^\s*channel\s*=\s*"([^"]+)"'
)
$toolchain = $toolchainMatch.Groups[1].Value
if ([string]::IsNullOrWhiteSpace($toolchain)) {
    throw "Could not read the Rust toolchain channel from $toolchainFile"
}
$rustup = Get-Command rustup.exe -ErrorAction Stop
$rustc = & $rustup.Source which rustc --toolchain $toolchain
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($rustc)) {
    throw "Could not resolve rustc for the pinned toolchain $toolchain"
}
$env:RUSTC = $rustc.Trim()

$env:CEF_PATH = $official
$env:JIXO_CEF_WINDOWS_LIB_DIR = $release
$env:JIXO_CEF_WINDOWS_BOOTSTRAP = '1'
Write-Output "Building $target with Rust $toolchain and the pinned CEF 156.0.31 bootstrap runtime."
& $rustup.Source run $toolchain cargo build --locked --release --target $target --lib
if ($LASTEXITCODE -ne 0) { throw "Cargo build failed with exit code $LASTEXITCODE" }

$metadataJson = & $rustup.Source run $toolchain cargo metadata --locked --format-version 1 --no-deps
if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed.' }
$metadata = $metadataJson | ConvertFrom-Json
$library = Join-Path $metadata.target_directory "$target\release\jixo_browser.dll"
if (-not (Test-Path -LiteralPath $library -PathType Leaf)) {
    throw "The release library was not produced at $library"
}
$exports = & dumpbin.exe /exports $library
if ($LASTEXITCODE -ne 0 -or -not ($exports | Select-String -SimpleMatch 'RunWinMain')) {
    throw 'The CEF GUI bootstrap entry point RunWinMain is missing from the Windows library.'
}

New-Item -ItemType Directory -Path $staging | Out-Null
try {
    $bootstrap = Join-Path $staging 'Jixo Browser.exe'
    $manifest = Join-Path $staging '.jixo-browser.manifest'
    $manifestTool = Get-Command mt.exe -ErrorAction Stop
    Copy-Item -LiteralPath (Join-Path $release 'bootstrap.exe') -Destination $bootstrap

    & $manifestTool.Source "-inputresource:$bootstrap;#1" "-out:$manifest"
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
        throw 'Could not extract the CEF bootstrap application manifest.'
    }
    [xml]$applicationManifest = Get-Content -LiteralPath $manifest -Raw
    $namespaces = [System.Xml.XmlNamespaceManager]::new($applicationManifest.NameTable)
    $namespaces.AddNamespace('asm', 'urn:schemas-microsoft-com:asm.v1')
    $namespaces.AddNamespace('asmv3', 'urn:schemas-microsoft-com:asm.v3')
    $identity = $applicationManifest.SelectSingleNode(
        '/asm:assembly/asm:assemblyIdentity',
        $namespaces
    )
    if (-not $identity) {
        $identity = $applicationManifest.CreateElement(
            'assemblyIdentity',
            'urn:schemas-microsoft-com:asm.v1'
        )
        $identity.SetAttribute('type', 'win32')
        $identity.SetAttribute('name', 'com.jixoai.browser')
        $identity.SetAttribute('version', '0.1.0.0')
        $identity.SetAttribute('processorArchitecture', 'amd64')
        [void]$applicationManifest.DocumentElement.InsertBefore(
            $identity,
            $applicationManifest.DocumentElement.FirstChild
        )
    }
    $application = $applicationManifest.SelectSingleNode(
        '/asm:assembly/asmv3:application',
        $namespaces
    )
    if (-not $application) {
        $application = $applicationManifest.CreateElement('application', 'urn:schemas-microsoft-com:asm.v3')
        [void]$applicationManifest.DocumentElement.AppendChild($application)
    }
    $windowsSettings = $application.SelectSingleNode('asmv3:windowsSettings', $namespaces)
    if (-not $windowsSettings) {
        $windowsSettings = $applicationManifest.CreateElement('windowsSettings', 'urn:schemas-microsoft-com:asm.v3')
        [void]$application.AppendChild($windowsSettings)
    }
    foreach ($setting in @(
        @{ Name = 'dpiAware'; Namespace = 'http://schemas.microsoft.com/SMI/2005/WindowsSettings'; Value = 'true/pm' },
        @{ Name = 'dpiAwareness'; Namespace = 'http://schemas.microsoft.com/SMI/2016/WindowsSettings'; Value = 'PerMonitorV2,PerMonitor' }
    )) {
        $element = $windowsSettings.SelectSingleNode("*[local-name()='$($setting.Name)']")
        if (-not $element) {
            $element = $applicationManifest.CreateElement($setting.Name, $setting.Namespace)
            [void]$windowsSettings.AppendChild($element)
        }
        $element.InnerText = $setting.Value
    }
    $applicationManifest.Save($manifest)
    $validationArguments = @('-manifest', $manifest, '-validate_manifest')
    & $manifestTool.Source @validationArguments
    if ($LASTEXITCODE -ne 0) {
        throw 'The Windows bootstrap manifest did not pass manifest validation.'
    }
    $manifestArguments = @(
        '-manifest',
        $manifest,
        "-outputresource:$bootstrap;#1"
    )
    & $manifestTool.Source @manifestArguments
    if ($LASTEXITCODE -ne 0) {
        throw 'Could not apply the Per-Monitor V2 manifest to the Windows bootstrap.'
    }
    Remove-Item -LiteralPath $manifest -Force

    Copy-Item -LiteralPath $library -Destination (Join-Path $staging 'Jixo Browser.dll')
    Get-ChildItem -LiteralPath $release -File | Where-Object {
        $_.Extension -notin @('.lib', '.pdb', '.exp', '.obj', '.ilk')
    } | Copy-Item -Destination $staging
    Get-ChildItem -LiteralPath $resources -Force | Copy-Item -Destination $staging -Recurse -Force
    Copy-Item -LiteralPath (Join-Path $official 'LICENSE.txt') -Destination (Join-Path $staging 'CEF-LICENSE.txt')
    $credits = Join-Path $official 'CREDITS.html'
    if (Test-Path -LiteralPath $credits -PathType Leaf) {
        Copy-Item -LiteralPath $credits -Destination (Join-Path $staging 'CEF-CREDITS.html')
    }
    @'
Jixo Browser Windows x64

Run Jixo Browser.exe. Keep its matching DLL, CEF runtime files, resource packs and locales folder together.
The official CEF GUI bootstrap supplies the sandbox information without opening a console window.
'@ | Set-Content -LiteralPath (Join-Path $staging 'README.txt') -Encoding utf8

    if (Test-Path -LiteralPath $published -PathType Container) {
        $previous = Join-Path $dist ('.windows-package-previous-' + [guid]::NewGuid().ToString('N'))
        Move-Item -LiteralPath $published -Destination $previous
        try {
            Move-Item -LiteralPath $staging -Destination $published
        } catch {
            Move-Item -LiteralPath $previous -Destination $published
            throw
        }
        $resolvedDist = [System.IO.Path]::GetFullPath($dist).TrimEnd('\') + '\'
        $resolvedPrevious = [System.IO.Path]::GetFullPath($previous)
        if (-not $resolvedPrevious.StartsWith($resolvedDist, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'Refusing to remove a previous package outside dist.'
        }
        Remove-Item -LiteralPath $resolvedPrevious -Recurse -Force
    } else {
        Move-Item -LiteralPath $staging -Destination $published
    }
    Write-Output "Package written to $published"
} finally {
    if (Test-Path -LiteralPath $staging -PathType Container) {
        $resolvedDist = [System.IO.Path]::GetFullPath($dist).TrimEnd('\') + '\'
        $resolvedStaging = [System.IO.Path]::GetFullPath($staging)
        if ($resolvedStaging.StartsWith($resolvedDist, [System.StringComparison]::OrdinalIgnoreCase)) {
            Remove-Item -LiteralPath $resolvedStaging -Recurse -Force
        }
    }
}
