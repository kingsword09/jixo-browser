param(
    [string]$App = 'dist\Jixo Browser Windows x64\Jixo Browser.exe'
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

$appPath = if ([System.IO.Path]::IsPathRooted($App)) {
    [System.IO.Path]::GetFullPath($App)
} else {
    [System.IO.Path]::GetFullPath((Join-Path $repoRoot $App))
}
if (-not (Test-Path -LiteralPath $appPath -PathType Leaf)) {
    throw "Windows application was not found at $appPath"
}

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class JixoAcceptanceWindows {
    public delegate bool EnumWindowsProc(IntPtr window, IntPtr parameter);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumWindowsProc callback, IntPtr parameter);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr window);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowText(IntPtr window, StringBuilder text, int capacity);

    public static int CountVisibleTitle(string expected) {
        int count = 0;
        EnumWindowsProc callback = (window, parameter) => {
            if (!IsWindowVisible(window)) return true;
            StringBuilder title = new StringBuilder(512);
            GetWindowText(window, title, title.Capacity);
            if (title.ToString() == expected) count++;
            return true;
        };
        EnumWindows(callback, IntPtr.Zero);
        GC.KeepAlive(callback);
        return count;
    }
}
'@

if ([JixoAcceptanceWindows]::CountVisibleTitle('Jixo 桌面') -ne 0) {
    throw 'Close the existing Jixo Browser before running the isolated Windows acceptance.'
}

function Invoke-WindowsBrowser {
    param([string]$Executable, [string[]]$Arguments, [int]$TimeoutSeconds = 30)
    $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $Executable
    $startInfo.UseShellExecute = $false
    foreach ($argument in $Arguments) {
        [void]$startInfo.ArgumentList.Add($argument)
    }
    $process = [System.Diagnostics.Process]::Start($startInfo)
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        & taskkill.exe /PID $process.Id /T /F | Out-Null
        throw "Windows browser command timed out after $TimeoutSeconds seconds"
    }
    if ($process.ExitCode -ne 0) {
        throw "Windows browser command failed with exit code $($process.ExitCode)"
    }
}

function New-AppFixture {
    param(
        [System.IO.DirectoryInfo]$Root,
        [string]$Name,
        [string]$Title,
        [string]$Content,
        [string]$Background
    )
    $archive = Join-Path $Root ($Name + '.zip')
    $html = @"
<!doctype html><meta charset=utf-8><title>$Title</title>
<style>body{font:18px system-ui;color:#243551;background:$Background;margin:8%}
h1{font-size:30px}textarea{border:0;outline:none;border-radius:16px;padding:20px;
font:inherit;color:inherit;width:90%;height:45vh}strong{font:300 100px system-ui}</style>
<main><h1>$Title</h1>$Content</main>
"@
    $zip = [System.IO.Compression.ZipFile]::Open(
        $archive,
        [System.IO.Compression.ZipArchiveMode]::Create
    )
    try {
        $entry = $zip.CreateEntry('usr/www/index.html')
        $writer = [System.IO.StreamWriter]::new($entry.Open(), [System.Text.UTF8Encoding]::new($false))
        try { $writer.Write($html) } finally { $writer.Dispose() }
        $iconEntry = $zip.CreateEntry("usr/www/$Name.svg")
        $iconWriter = [System.IO.StreamWriter]::new($iconEntry.Open(), [System.Text.UTF8Encoding]::new($false))
        try {
            $iconWriter.Write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="' + $Background + '"/><circle cx="16" cy="16" r="8" fill="#e11d48"/></svg>')
        } finally { $iconWriter.Dispose() }
    } finally {
        $zip.Dispose()
    }
    $digest = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    $manifest = [ordered]@{
        id = "$Name.demo.dweb"
        name = $Title
        short_name = $Title
        version = '1.0.0'
        bundle_url = "./$Name.zip"
        icons = @(@{ src = "$Name.svg"; type = 'image/svg+xml'; sizes = '32x32' })
        bundle_size = (Get-Item -LiteralPath $archive).Length
        bundle_hash = "sha256:$digest"
    }
    $manifestPath = Join-Path $Root ($Name + '.json')
    $manifest | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $manifestPath -Encoding utf8NoBOM
    Invoke-WindowsBrowser $appPath @(
        "--data-dir=$(Join-Path $Root 'catalogue')",
        "--install-manifest=$manifestPath"
    )
}

$root = Join-Path ([System.IO.Path]::GetTempPath()) ('jixo-windows-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root
$serverJob = $null
$launcherProcess = $null
$browserProcess = $null
$browserProcessId = 0
$duplicateChecked = $false
$logLineCount = 0
$output = [System.Collections.Generic.List[string]]::new()
$started = [System.Diagnostics.Stopwatch]::StartNew()
$keepArtifacts = $false
$previousStartupTrace = [Environment]::GetEnvironmentVariable('JIXO_STARTUP_TRACE', 'Process')
$env:JIXO_STARTUP_TRACE = '1'
try {
    New-AppFixture (Get-Item -LiteralPath $root) 'alpha' '拾光笔记' '<textarea placeholder="记点什么…"></textarea>' '#f8f5eb'
    New-AppFixture (Get-Item -LiteralPath $root) 'beta' '晴雨' '<strong>26°</strong><p>晴朗，微风</p>' '#d5ebff'
    New-AppFixture (Get-Item -LiteralPath $root) 'gamma' '蒲公英' '<strong>向风</strong><p>轻盈生长</p>' '#e6f5dd'
    New-AppFixture (Get-Item -LiteralPath $root) 'delta' '远山' '<strong>山色</strong><p>云起云落</p>' '#efe4d7'
    New-AppFixture (Get-Item -LiteralPath $root) 'epsilon' '星河' '<strong>星河</strong><p>月色如水</p>' '#e8e4f8'

    $portProbe = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
    $portProbe.Start()
    $port = ([System.Net.IPEndPoint]$portProbe.LocalEndpoint).Port
    $portProbe.Stop()
    $serverJob = Start-Job -ArgumentList $port -ScriptBlock {
        param($ListenPort)
        $listener = [System.Net.HttpListener]::new()
        $listener.Prefixes.Add("http://127.0.0.1:$ListenPort/")
        $listener.Start()
        try {
            while ($listener.IsListening) {
                $request = $listener.GetContextAsync()
                while (-not $request.Wait(100)) {}
                $context = $request.GetAwaiter().GetResult()
                $body = [System.Text.Encoding]::UTF8.GetBytes('<!doctype html><meta charset=utf-8><title>Window fixture</title><h1>window fixture</h1>')
                $context.Response.ContentType = 'text/html; charset=utf-8'
                $context.Response.ContentLength64 = $body.Length
                $context.Response.OutputStream.Write($body, 0, $body.Length)
                $context.Response.Close()
            }
        } finally {
            $listener.Close()
        }
    }
    Start-Sleep -Milliseconds 300
    if ($serverJob.State -ne 'Running') {
        Receive-Job -Job $serverJob | Out-String | Write-Error
        throw 'Could not start the loopback fixture server'
    }

    $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $appPath
    $startInfo.UseShellExecute = $false
    foreach ($argument in @(
        "--data-dir=$(Join-Path $root 'profile')",
        "--windows-test=$(Join-Path $root 'catalogue')",
        "--url=http://127.0.0.1:$port/"
    )) {
        [void]$startInfo.ArgumentList.Add($argument)
    }
    $launcherProcess = [System.Diagnostics.Process]::Start($startInfo)
    $applicationName = [System.IO.Path]::GetFileNameWithoutExtension($appPath)
    $logPath = Join-Path (Join-Path $root 'profile') 'windows-acceptance.log'
    $finished = $false
    while (-not $finished) {
        $processes = @(Get-Process -Name $applicationName -ErrorAction SilentlyContinue)
        if (-not $browserProcess) {
            $visible = $processes | Where-Object MainWindowTitle -EQ 'Jixo 桌面' | Select-Object -First 1
            if ($visible) {
                $browserProcessId = $visible.Id
                $browserProcess = Get-Process -Id $browserProcessId
                Write-Output "Windows browser process started with Desk window $browserProcessId"
            }
        }
        if (Test-Path -LiteralPath $logPath -PathType Leaf) {
            $logLines = @(Get-Content -LiteralPath $logPath -Encoding utf8)
            while ($logLineCount -lt $logLines.Count) {
                $line = $logLines[$logLineCount]
                $logLineCount++
                $output.Add($line)
                Write-Output $line
                if ($line -eq 'WINDOW_TEST_SINGLE_INSTANCE' -and -not $duplicateChecked) {
                    $duplicateChecked = $true
                    Invoke-WindowsBrowser $appPath @()
                    Start-Sleep -Milliseconds 350
                    $deskCount = [JixoAcceptanceWindows]::CountVisibleTitle('Jixo 桌面')
                    if ($deskCount -ne 1) {
                        throw "A second launch left $deskCount visible Desk windows"
                    }
                    $output.Add('Single-instance relaunch reused the existing Desk window')
                    Write-Output 'Single-instance relaunch reused the existing Desk window'
                }
                if ($line.StartsWith('Windows acceptance failed:')) {
                    throw $line
                }
                if ($line -eq 'CEF shutdown completed') {
                    $finished = $true
                }
            }
        }
        if ($started.Elapsed.TotalSeconds -gt 180) {
            throw 'Windows acceptance exceeded its three-minute limit'
        }
        if ($browserProcess) {
            $browserProcess.Refresh()
            if ($browserProcess.HasExited -and -not $finished) {
                throw "Windows browser process exited early with code $($browserProcess.ExitCode)"
            }
        } elseif ($launcherProcess.HasExited -and $launcherProcess.ExitCode -ne 38 -and $processes.Count -eq 0) {
            throw "Windows bootstrap exited with code $($launcherProcess.ExitCode) before creating the Desk window`n$($output -join [Environment]::NewLine)"
        }
        if (-not $finished) { Start-Sleep -Milliseconds 100 }
    }
    if (-not $browserProcess) {
        throw 'Windows acceptance finished without a tracked browser process'
    }
    if (-not $browserProcess.WaitForExit(15000)) {
        throw 'Windows browser process did not exit after CEF shutdown'
    }
    $browserExitCode = $null
    try { $browserExitCode = $browserProcess.ExitCode } catch { }
    if ($null -ne $browserExitCode -and $browserExitCode -ne 0) {
        throw "Windows browser process exited with code $browserExitCode"
    }
    if (-not $duplicateChecked) {
        throw 'The acceptance run did not reach its single-instance check'
    }
    foreach ($event in @(
        'Windows Desk grid, bundled icons, search and one-window startup confirmed',
        'Windows floating taskbar is topmost, non-activating and linked to the browser',
        'Packaged ALPHA icon reached its Solid Glass titlebar',
        'Secondary app window registered with an independent live browser view',
        'Windows acceptance BETA was the active shell surface before clicking the ALPHA titlebar icon',
        'Windows acceptance sent a native pointer click to the alpha.demo.dweb titlebar icon',
        'Windows acceptance titlebar icon opened settings only for its owning installed app surface',
        'Windows acceptance sent a native Space key to the focused ALPHA titlebar icon',
        'Windows acceptance keyboard-opened settings for the titlebar''s owning app',
        'Windows acceptance sent native pointer drag through the NSH titlebar drag region',
        'NSH titlebar drag moved the window and kept CEF below the titlebar',
        'Windows acceptance sent native pointer drag to the NSH right resize border',
        'NSH resize border changed the window and CEF viewport while preserving titlebar airspace',
        'Windows acceptance sent the native Win+Left snap chord',
        'Windows snap changed the native window and retained the CEF viewport below the titlebar',
        'NSH entered fullscreen from snapped ALPHA and retained CEF viewport geometry',
        'NSH entered fullscreen for the owning ALPHA window',
        'NSH exited fullscreen and restored the titlebar and CEF viewport',
        'Windows acceptance clicked the NSH maximize caption control',
        'Windows NSH maximize caption control maximized the owning window',
        'Windows acceptance clicked the NSH minimize caption control',
        'Windows NSH minimize caption control minimized the owning window',
        'Windows acceptance clicked the NSH close caption control for DELTA',
        'Windows NSH close caption request completed CEF lifecycle approval',
        'Windows acceptance clicked the NSH close caption control for GAMMA',
        'Windows acceptance clicked the NSH close caption control for Desk',
        'Taskbar showed five independent app windows within a bounded native switcher',
        'Taskbar Desk control hid all five app windows without closing them',
        'Taskbar restored the original browser workspace and retained all five app windows',
        'Taskbar restored a minimized application window',
        'Closing the app retired its taskbar entry and preserved the other windows',
        'Closing Desk restored the remaining browser workspace and removed the taskbar',
        'CEF shutdown completed'
    )) {
        if (-not ($output -match [regex]::Escape($event))) {
            throw "Missing Windows acceptance evidence '$event'"
        }
    }
    $startupTracePath = Join-Path $root 'profile\startup-trace.jsonl'
    if (-not (Test-Path -LiteralPath $startupTracePath -PathType Leaf)) {
        $keepArtifacts = $true
        Write-Output "Windows acceptance artifacts retained at $root"
        throw 'Windows acceptance startup trace was not created.'
    }
    $traceEvents = Get-Content -LiteralPath $startupTracePath | ForEach-Object {
        try { $_ | ConvertFrom-Json } catch { $null }
    }
    $deferredHostDisposal = $traceEvents | Where-Object {
        $_.event -eq 'native.nsh_hidden_host.deferred'
    } | Select-Object -First 1
    $immediateHostDisposals = 0
    $disposedHostCount = 0
    $lastClose = -1
    $finalDisposal = -1
    $loopEnd = -1
    $createdBrowserCount = 0
    $beforeCloseBrowserCount = 0
    $closedBrowserCount = 0
    $lastBrowserCountAfter = -1
    $createdSurfaceCount = 0
    $disposedContainerCount = 0
    $failedContainerDisposals = 0
    foreach ($traceEvent in $traceEvents) {
        if ($traceEvent.event -eq 'native.surface.created') {
            $createdSurfaceCount++
        }
        if ($traceEvent.event -eq 'native.container.disposed') {
            $disposedContainerCount++
            if (-not $traceEvent.details.destroyed) {
                $failedContainerDisposals++
            }
        }
        if ($traceEvent.event -eq 'browser.created') {
            $createdBrowserCount++
        }
        if ($traceEvent.event -eq 'browser.before_close') {
            $beforeCloseBrowserCount++
            $lastClose = $traceEvent.elapsed_us
        }
        if ($traceEvent.event -eq 'browser.closed') {
            $closedBrowserCount++
            $lastBrowserCountAfter = [int]$traceEvent.details.state.browser_count_after
        }
        if ($traceEvent.event -eq 'native.loop.end') {
            $loopEnd = $traceEvent.elapsed_us
        }
        if ($traceEvent.event -eq 'native.nsh_hidden_host.disposed_immediate') {
            $immediateHostDisposals += [int]$traceEvent.details.count
        }
        if ($traceEvent.event -eq 'native.nsh_hidden_hosts.disposed') {
            $disposedHostCount += [int]$traceEvent.details.count
            $finalDisposal = $traceEvent.elapsed_us
        }
    }
    if (-not $deferredHostDisposal -or $disposedHostCount -lt 1 -or $immediateHostDisposals -lt 1) {
        $keepArtifacts = $true
        Write-Output "Windows acceptance artifacts retained at $root"
        throw "NSH hidden-host cleanup evidence incomplete (immediate $immediateHostDisposals, deferred $disposedHostCount)."
    }
    if ($lastClose -lt 0 -or $finalDisposal -lt $lastClose -or $loopEnd -lt $finalDisposal) {
        throw "Unexpected Windows shutdown order (CEF close $lastClose, NSH cleanup $finalDisposal, loop end $loopEnd)."
    }
    if ($createdBrowserCount -lt 1 -or
        $beforeCloseBrowserCount -ne $createdBrowserCount -or
        $closedBrowserCount -ne $createdBrowserCount -or
        $lastBrowserCountAfter -ne 0) {
        $keepArtifacts = $true
        Write-Output "Windows acceptance artifacts retained at $root"
        throw "CEF browser lifecycle incomplete (created $createdBrowserCount, before-close $beforeCloseBrowserCount, closed $closedBrowserCount, final count $lastBrowserCountAfter)."
    }
    if ($createdSurfaceCount -lt 1 -or
        $disposedContainerCount -ne $createdSurfaceCount -or
        $failedContainerDisposals -ne 0) {
        $keepArtifacts = $true
        Write-Output "Windows acceptance artifacts retained at $root"
        throw "Native container lifecycle incomplete (created $createdSurfaceCount, disposed $disposedContainerCount, failed $failedContainerDisposals)."
    }
    Write-Output 'Windows x64 acceptance passed with one Desk window, five app entries, taskbar switching, workspace restore and single-instance startup.'
    Write-Output "NSH immediate hidden-host cleanup confirmed ($immediateHostDisposals)."
    Write-Output "NSH hidden host disposal after CEF close confirmed ($disposedHostCount)."
    Write-Output "CEF browser lifecycle confirmed ($createdBrowserCount browsers closed)."
    Write-Output "CEF container lifecycle confirmed ($disposedContainerCount containers destroyed)."
} catch {
    $keepArtifacts = $true
    if (Test-Path -LiteralPath $root -PathType Container) {
        Write-Output "Windows acceptance artifacts retained at $root"
        Get-ChildItem -LiteralPath $root -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.Name -in @('chrome_debug.log', 'windows-acceptance.log', 'startup-trace.jsonl')) {
                Write-Output "=== $($_.FullName) ==="
                if ($_.Name -eq 'startup-trace.jsonl') {
                    Get-Content -LiteralPath $_.FullName | ForEach-Object {
                        try { $_ | ConvertFrom-Json } catch { $null }
                    } | Where-Object {
                        $_.event -in @(
                            'windows.dpi.awareness',
                            'nsh.component.window',
                            'nsh.component.prop',
                            'nsh.viewport.scale',
                            'nsh.viewport.placed',
                            'native.browser.placed',
                            'page.load.start',
                            'page.load.end',
                            'page.load.error'
                        )
                    } | Select-Object -First 20 | ForEach-Object {
                        "{0} {1}" -f $_.event, ($_.details | ConvertTo-Json -Compress)
                    }
                } else {
                    Get-Content -LiteralPath $_.FullName -Tail 120
                }
            }
        }
    }
    throw
} finally {
    if ($null -eq $previousStartupTrace) {
        Remove-Item Env:JIXO_STARTUP_TRACE -ErrorAction SilentlyContinue
    } else {
        $env:JIXO_STARTUP_TRACE = $previousStartupTrace
    }
    if ($launcherProcess -and $launcherProcess.HasExited -and $launcherProcess.ExitCode -ne 0 -and -not $finished) {
        $keepArtifacts = $true
        Write-Output "Windows acceptance artifacts retained at $root"
        Get-ChildItem -LiteralPath $root -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
            if ($_.Name -in @('chrome_debug.log', 'windows-acceptance.log')) {
                Write-Output "=== $($_.FullName) ==="
                Get-Content -LiteralPath $_.FullName -Tail 100
            }
        }
    }
    if ($browserProcess -and -not $browserProcess.HasExited) {
        $null = $browserProcess.CloseMainWindow()
        if (-not $browserProcess.WaitForExit(5000)) {
            & taskkill.exe /PID $browserProcess.Id /T /F | Out-Null
            $browserProcess.WaitForExit()
        }
    }
    if ($launcherProcess -and -not $launcherProcess.HasExited) {
        & taskkill.exe /PID $launcherProcess.Id /T /F | Out-Null
        $launcherProcess.WaitForExit()
    }
    if ($serverJob) {
        Stop-Job -Job $serverJob -ErrorAction SilentlyContinue
        Remove-Job -Job $serverJob -Force -ErrorAction SilentlyContinue
    }
    if (-not $keepArtifacts -and (Test-Path -LiteralPath $root)) {
        $resolvedTemp = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\') + '\'
        $resolvedRoot = [System.IO.Path]::GetFullPath($root)
        if (-not $resolvedRoot.StartsWith($resolvedTemp, [System.StringComparison]::OrdinalIgnoreCase) -or
            -not [System.IO.Path]::GetFileName($resolvedRoot).StartsWith('jixo-windows-', [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'Refusing to remove a temporary directory outside the test root.'
        }
        $removed = $false
        for ($attempt = 0; $attempt -lt 6 -and -not $removed; $attempt++) {
            try {
                Remove-Item -LiteralPath $resolvedRoot -Recurse -Force
                $removed = $true
            } catch {
                Start-Sleep -Milliseconds 250
            }
        }
        if (-not $removed) {
            Write-Warning "Temporary acceptance files remain at $resolvedRoot"
        }
    }
}
