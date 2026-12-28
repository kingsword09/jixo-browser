param([switch]$Fallback,[switch]$Large,[switch]$ProbeTimeout)
if ($Fallback -and $ProbeTimeout) { throw 'Choose one fallback mode.' }
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$binary = Join-Path $repo 'dist/Jixo Browser Windows x64/Jixo Browser.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) ('jixo-ipc-' + [guid]::NewGuid().ToString('N'))
$store = Join-Path $root 'store'
$profile = Join-Path $root 'profile'
$processName = [IO.Path]::GetFileNameWithoutExtension($binary)
if (Get-Process -Name $processName -ErrorAction SilentlyContinue) {
    throw "Close the existing $processName before running the isolated Windows IPC acceptance."
}
New-Item -ItemType Directory -Path $root | Out-Null
function Invoke-IpcBrowser([string[]]$Arguments) {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $binary
    $start.UseShellExecute = $false
    $start.Environment['JIXO_STARTUP_TRACE'] = '1'
    if ($Fallback) { $start.Environment['JIXO_IPC_DISABLE_RING'] = '1' }
    if ($ProbeTimeout) { $start.Environment['JIXO_IPC_TEST_DROP_PROBE_ACK'] = '1' }
    foreach ($item in $Arguments) { $start.ArgumentList.Add($item) }
    $process = [Diagnostics.Process]::Start($start)
    if (!($Arguments -like '--ipc-test=*')) {
        if (!$process.WaitForExit(100000)) {
            $process.Kill($true)
            throw "IPC timeout. See $profile"
        }
        if ($process.ExitCode -ne 0) {
            throw "Browser exited with $($process.ExitCode). See $root"
        }
        return
    }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $peak = 0
    $cpu = @{}
    do {
        Start-Sleep -Milliseconds 100
        $running = @(Get-Process -Name $processName -ErrorAction SilentlyContinue | Where-Object Path -EQ $binary)
        if ($running.Count) {
            $peak = [Math]::Max([long]$peak, [long]($running | Measure-Object WorkingSet64 -Sum).Sum)
            foreach ($item in $running) { $cpu[$item.Id] = $item.CPU }
        } elseif ($timer.Elapsed.TotalSeconds -ge 2 -or (Test-Path (Join-Path $profile 'ipc-result.txt'))) {
            break
        }
        if ($timer.Elapsed.TotalSeconds -gt 100) { throw "IPC timeout. See $profile" }
    } while ($true)
    if ($process.ExitCode -notin 0,38) { throw "Bootstrap exited with $($process.ExitCode). See $profile" }
    Write-Output "Sampled CPU seconds $(($cpu.Values | Measure-Object -Sum).Sum), peak aggregate working set $peak bytes"
    if (!(Test-Path (Join-Path $profile 'ipc-result.txt'))) {
        throw "Browser exited before IPC acceptance produced a result. See $profile"
    }
}
function Install-IpcFixture([string]$Module,[string]$Grant,[string]$Script) {
    $file = Join-Path $root 'app.zip'
    $archive = [IO.Compression.ZipFile]::Open($file,'Create')
    try {
        $page = '<!doctype html><title>starting</title><body><script>function check(value,name){if(!value)throw Error(name)};(async()=>{' + [Environment]::NewLine + $Script + [Environment]::NewLine + '})().catch(e=>document.title="ipc-error "+e.message+" "+e.stack)</script>'
        foreach ($name in 'index.html','child.html') {
            $entry = $archive.CreateEntry("usr/www/$name")
            $writer = [IO.StreamWriter]::new($entry.Open(),[Text.UTF8Encoding]::new($false))
            try { if ($name -eq 'index.html') { $writer.Write($page) } else { $writer.Write('<title>child</title>') } } finally { $writer.Dispose() }
        }
    } finally { $archive.Dispose() }
    $manifest = Join-Path $root 'metadata.json'
    @{
        id=$Module
        name=$Module
        version='1.0'
        bundle_url='./app.zip'
        bundle_size=(Get-Item $file).Length
        bundle_hash='sha256:' + (Get-FileHash $file).Hash.ToLowerInvariant()
        dweb_permissions=@($Grant)
    } | ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding utf8NoBOM
    Invoke-IpcBrowser -Arguments @("--data-dir=$store","--install-manifest=$manifest")
    Remove-Item -LiteralPath $manifest,$file
}
$provider = Get-Content -Raw (Join-Path $PSScriptRoot 'ipc-provider.js')
$client = Get-Content -Raw (Join-Path $PSScriptRoot 'ipc-client.js')
$sizes = @(1024,65536,1048576,16777216)
if ($Large) { $sizes += 268435456 }
$client = $client.Replace('SIZES',($sizes | ConvertTo-Json -Compress)).Replace('LARGE_SOURCE',"'pieces'").Replace('EXPECT_RING',(!$Fallback -and !$ProbeTimeout).ToString().ToLowerInvariant())
Install-IpcFixture 'photos.demo.dweb' 'ipc-accept:editor.demo.dweb:media.read:stream:shared-memory' $provider
Install-IpcFixture 'editor.demo.dweb' 'ipc:photos.demo.dweb:media.read:stream:shared-memory' $client
$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
$port = $listener.LocalEndpoint.Port
$server = Start-ThreadJob -ArgumentList $listener -ScriptBlock {
    param($Listener)
    $body = "<script>document.title=window.dweb?.ipc?'ipc-error exposed':'ordinary-isolated'</script>"
    $reply = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: text/html`r`nContent-Length: $($body.Length)`r`nConnection: close`r`n`r`n$body")
    while ($Listener.Server.IsBound) {
        $client = $Listener.AcceptTcpClient()
        try {
            $stream = $client.GetStream()
            $stream.ReadTimeout = 2500
            $reader = [IO.StreamReader]::new($stream)
            while ($reader.ReadLine()) {}
            $stream.Write($reply)
        } catch { Write-Verbose $_ } finally { $client.Dispose() }
    }
}
try {
    Invoke-IpcBrowser -Arguments @("--data-dir=$profile","--ipc-test=$store","--url=http://127.0.0.1:$port/")
} finally {
    $listener.Stop()
    Remove-Job -Job $server -Force
}
$result = Get-Content -Raw (Join-Path $profile 'ipc-result.txt')
$rows = Get-Content (Join-Path $profile 'startup-trace.jsonl') | ConvertFrom-Json
$leases = @($rows | Where-Object event -EQ 'ipc.ring.release' | ForEach-Object details)
$storage = @($rows | Where-Object event -EQ 'ipc.storage' | ForEach-Object { $_.details.bytes })
Write-Output $result
Write-Output ($leases | ConvertTo-Json -Compress)
$crashes = @($rows | Where-Object event -EQ 'renderer.terminated')
$editor = $crashes[0].details.browser
$connections = @($rows | Where-Object event -EQ 'ipc.connected' | ForEach-Object details)
$reclaimed = @($rows | Where-Object { $_.event -eq 'ipc.storage' -and $_.details.revoked -eq $editor -and $_.details.bytes -eq 0 })
if (!$result.StartsWith('ipc-done ') -or $rows.event -notcontains 'ipc.shutdown') {
    throw "IPC acceptance or shutdown failed. See $profile"
}
if (!($rows | Where-Object { $_.event -eq 'cef.initialize.begin' -and $_.details.sandbox }) -or
    @($connections.browser | Sort-Object -Unique).Count -ne 2 -or
    @($connections | Where-Object { !$_.binary -or !$_.blob -or $_.shared }).Count) {
    throw "IPC capability mismatch at $profile"
}
if ($crashes.Count -ne 1 -or @($connections | Where-Object browser -EQ $editor).Count -ne 2 -or !$reclaimed.Count) {
    throw "Renderer recovery failed at $profile"
}
if (!$storage.Count -or $storage[-1] -ne 0 -or ($storage | Measure-Object -Maximum).Maximum -ne $sizes[-1]) {
    throw "IPC data mismatch at $profile"
}
$metrics = $result.Substring('ipc-done '.Length) | ConvertFrom-Json
$timeouts = @($rows | Where-Object event -EQ 'ipc.ring.timeout' | ForEach-Object details)
if ($ProbeTimeout) {
    if ($timeouts.Count -ne 3 -or $leases.Count -ne 3 -or
        @($timeouts | Where-Object consumed -NE 1).Count -or
        @($leases | Where-Object { $_.active -or $_.bytes -or $_.slots }).Count) {
        throw "Probe fallback mismatch at $profile"
    }
} elseif ($timeouts.Count) {
    throw "Unexpected probe timeout at $profile"
} elseif ($Fallback) {
    if ($leases.Count) { throw "Unexpected ring at $profile" }
} elseif ($leases.Count -ne 3 -or $leases[0].active -ne 0 -or $leases[0].bytes -ne 262144 -or
    $leases[0].slots -ne 1 -or $leases[1].active -ne 1 -or $leases[1].bytes -or $leases[1].slots -or
    $leases[-1].active -ne 0 -or $leases[-1].bytes -ne $metrics.ring.bytes -or
    $leases[-1].slots -ne $metrics.ring.slots) {
    throw "IPC ring mismatch at $profile"
}
Remove-Item -LiteralPath $root -Recurse -Force
Write-Output "Windows IPC passed. Fallback=$Fallback ProbeTimeout=$ProbeTimeout"
