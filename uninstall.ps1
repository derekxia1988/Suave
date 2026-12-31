# Removes Suave and gives the taskbar and the Start menu of Windows back.
#
#   irm https://raw.githubusercontent.com/derekxia1988/Suave/main/uninstall.ps1 | iex
#
# Your settings of Suave stay. "install.ps1" asks about them.

# In a block of its own: it runs only when it has arrived whole, and leaves no variables, functions or settings in your window.
& {
    Set-StrictMode -Off
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'

    $source = 'https://github.com/derekxia1988/Suave/releases/latest/download'
    $here = Join-Path $env:LOCALAPPDATA 'Programs\Suave\suave.exe'

    function Say([string] $text = '', [string] $colour) {
        if ($colour) { Write-Host "  $text" -ForegroundColor $colour } else { Write-Host "  $text" }
    }
    # Runs suave.exe in this window and waits for it, but not for what it starts.
    function Run([string] $exe, [string] $arguments) {
        $how = New-Object System.Diagnostics.ProcessStartInfo $exe, $arguments
        $how.UseShellExecute = $false
        try {
            $p = [System.Diagnostics.Process]::Start($how)
        } catch {
            # The numbers by which Windows says that somebody forbids it. A kind of error of its own: a fresh copy would fare no better.
            $why = switch ($_.Exception.GetBaseException().NativeErrorCode) {
                { $_ -in 4551, 4556, 4557, 4558, 4559, 4580, 4581, 4582, 4583 } {
                    'Smart App Control, or a rule of your organisation, blocks programs without a known signature. See Windows Security > App & browser control.'
                }
                1260 { 'A rule of your organisation does not allow it.' }
                { $_ -in 225, 226 } { 'Your virus scanner has blocked it. Its log says why.' }
            }
            if ($why) { throw (New-Object UnauthorizedAccessException "Windows did not let Suave start. $why") }
            throw
        }
        if (-not $p.WaitForExit(60000)) { throw 'Suave does not answer. Please try again.' }
        if ($p.ExitCode -ne 0) { throw 'Not everything worked; the lines above say why.' }
    }
    # The newest release, checked, in the folder $folder.
    function Get-Suave([string] $folder) {
        $exe = Join-Path $folder 'suave.exe'
        try {
            Invoke-WebRequest "$source/suave.exe" -OutFile $exe -UseBasicParsing
            Invoke-WebRequest "$source/suave.exe.sha256" -OutFile "$exe.sha256" -UseBasicParsing
        } catch {
            if ([int] $_.Exception.Response.StatusCode -eq 404) { throw 'There is no finished release of Suave to fetch at the moment. Please try again later.' }
            throw "Suave could not be fetched from GitHub: $($_.Exception.Message)"
        }
        $right = [regex]::Match([IO.File]::ReadAllText("$exe.sha256"), '\b[0-9A-Fa-f]{64}\b').Value
        # Not Get-FileHash: a Windows PowerShell that was started from PowerShell 7 does not find it.
        $sha = [Security.Cryptography.SHA256]::Create()
        $file = [IO.File]::OpenRead($exe)
        try { $is = [BitConverter]::ToString($sha.ComputeHash($file)) -replace '-' } finally { $file.Dispose(); $sha.Dispose() }
        if (-not $right -or $is -ne $right) {
            throw 'The download is damaged and was thrown away. Please try again in a minute.'
        }
        return $exe
    }

    # Hardly anything below works there, not even tidying up.
    if ($ExecutionContext.SessionState.LanguageMode -ne 'FullLanguage') {
        Say 'This computer only runs scripts and programs that its organisation has approved, so Suave cannot be installed or removed from here. Nothing was changed.' 'Yellow'
        return
    }

    $folder = $null
    try {
        Write-Host
        $done = $false
        if (Test-Path -LiteralPath $here) {
            try {
                Run $here '--uninstall --keep'
                $done = $true
            } catch [UnauthorizedAccessException] {
                throw
            } catch {
                # Gone but for something that a fresh copy could not do either?
                if (-not (Test-Path -LiteralPath $here)) { throw }
                Say $_.Exception.Message 'Yellow'
                Say 'Trying again with a fresh copy ...'
            }
        } else {
            # Has somebody deleted the program by hand? What it changed can still be put back.
            # Not Get-ScheduledTask: some computers do not let PowerShell load what it is in.
            $task = $false
            try { & "$env:SystemRoot\System32\schtasks.exe" /query /tn Suave *> $null; $task = $LASTEXITCODE -eq 0 } catch { }
            $left = (Test-Path (Join-Path $env:LOCALAPPDATA 'Suave\taskbar')) -or (Test-Path (Join-Path $env:LOCALAPPDATA 'Suave\banners')) -or
                (Test-Path 'HKCU:\Software\Classes\Directory\shell\SuavePin') -or
                (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).Suave -or $task
            if (-not $left) {
                Say 'Suave is not installed. Nothing was changed.'
                return
            }
        }
        if (-not $done) {
            $folder = Join-Path ([IO.Path]::GetTempPath()) "suave-$([Guid]::NewGuid().ToString('N'))"
            New-Item -ItemType Directory $folder | Out-Null
            Run (Get-Suave $folder) '--uninstall --keep'
        }
    } catch {
        Write-Host
        Say $_.Exception.Message 'Yellow'
        Say 'If the taskbar of Windows is still missing: sign out and in again, and run this line once more.'
    } finally {
        # A program that removes itself can only move out of the way.
        foreach ($f in [IO.Path]::GetTempPath(), (Join-Path $env:LOCALAPPDATA 'Programs')) {
            Remove-Item (Join-Path $f 'suave-removed-*.tmp') -Force -ErrorAction SilentlyContinue
        }
        # A scanner for viruses may still be looking at it.
        for ($i = 0; $folder -and $i -lt 10 -and (Test-Path -LiteralPath $folder); $i++) {
            if ($i) { Start-Sleep -Milliseconds 300 }
            Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
        }
        Write-Host
    }
}
