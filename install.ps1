# Suave: a new taskbar, Start menu and window switcher for Windows 11.
#
#   irm https://raw.githubusercontent.com/derekxia1988/Suave/main/install.ps1 | iex
#
# Installs, updates or removes it, for you alone and without administrator rights.
#
# Without any question, for a script of your own: set $env:SUAVE_DO to 'install', 'update' or 'remove' before that line.

# In a block of its own: it runs only when it has arrived whole, and leaves no variables, functions or settings in your window.
& {
    Set-StrictMode -Off
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell spends most of a download on drawing its progress.
    $ProgressPreference = 'SilentlyContinue'

    $releases = 'https://github.com/derekxia1988/Suave/releases'
    $here = Join-Path $env:LOCALAPPDATA 'Programs\Suave\suave.exe'

    function Say([string] $text = '', [string] $colour) {
        if ($colour) { Write-Host "  $text" -ForegroundColor $colour } else { Write-Host "  $text" }
    }
    # One key out of these; the first is what Enter means.
    function Ask([string] $question, [string] $keys, [string] $escape) {
        Write-Host "  $question " -NoNewline -ForegroundColor Cyan
        while ($true) {
            try {
                $k = [Console]::ReadKey($true)
                $c = switch ($k.Key) {
                    'Enter' { $keys[0] }
                    'Escape' { $escape }
                    # The key and not only its letter, which is another one on a Russian, Greek or Turkish keyboard.
                    default { if ($keys.Contains([string] $k.Key)) { [string] $k.Key } else { $k.KeyChar } }
                }
            } catch {
                # A window without a keyboard of its own, such as the ISE.
                $line = "$(Read-Host)".Trim()
                $c = if ($line) { $line[0] } else { $escape }
            }
            $c = ([string] $c).ToUpperInvariant()
            if ($c -and $keys.Contains($c)) {
                Write-Host $c
                return $c
            }
        }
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
    # Three numbers from "0.2.0" or "0.2.0.0", to be compared as numbers; nothing from anything else.
    function Number([string] $text) {
        if ($text -match '^\s*(\d{1,9})\.(\d{1,9})\.(\d{1,9})') { New-Object Version ([int] $Matches[1]), ([int] $Matches[2]), ([int] $Matches[3]) }
    }
    function Installed { Number (Get-Item -LiteralPath $here).VersionInfo.ProductVersion }
    # The newest release, or nothing when GitHub does not say. It sends ".../latest" on to the tag of that release.
    function Get-Newest {
        try {
            $ask = [Net.HttpWebRequest]::Create("$releases/latest")
            $ask.Method = 'HEAD'
            $ask.AllowAutoRedirect = $false
            $ask.Timeout = 15000
            try { $answer = $ask.GetResponse() } catch { $answer = $_.Exception.GetBaseException().Response }
            $to = [string] $answer.Headers['Location']
            $answer.Close()
            if ($to -like "$releases/tag/v*" -and $to -match '/v(\d{1,9}\.\d{1,9}\.\d{1,9})$') { Number $Matches[1] }
        } catch { }
    }
    # A few lines of what CHANGELOG.md of the release says about the versions after $from. Without them it goes on just as well.
    function Show-Changes([string] $folder, [Version] $from, [Version] $to) {
        try {
            $log = Join-Path $folder 'CHANGELOG.md'
            Invoke-WebRequest "$releases/download/v$to/CHANGELOG.md" -OutFile $log -UseBasicParsing -TimeoutSec 15
            $inside = $false
            $things = @()
            $said = @()
            foreach ($line in [IO.File]::ReadAllText($log) -split "`n") {
                # Nothing in it may steer this window.
                $line = $line -replace '[\x00-\x1F\x7F-\x9F]' -replace '[`*]'
                if ($line -match '^## ') {
                    $inside = $false
                    if ($line -match '^## +\[?v?(\d+\.\d+\.\d+)') { $v = Number $Matches[1]; $inside = $v -gt $from -and $v -le $to }
                } elseif ($inside) {
                    if ($line -match '^\s*- +(.+)') { $things += $Matches[1].Trim() }
                    elseif ($things -and $line -match '^\s+\S') { $things[-1] += " $($line.Trim())" }
                    elseif ($line.Trim() -and $line -notmatch '^#') { $said += $line.Trim() }
                }
            }
            if (-not $things) { $things = $said }
            if (-not $things) { return }
            Write-Host
            Say 'What is new:'
            $things | Select-Object -First 6 | ForEach-Object { Say "  - $_" }
            if ($things.Count -gt 6) { Say "  and $($things.Count - 6) more, on $releases" }
        } catch { }
    }
    # A new folder for what is fetched, gone again at the end.
    function New-Folder {
        $folder = Join-Path ([IO.Path]::GetTempPath()) "suave-$([Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory $folder | Out-Null
        $folder
    }
    # That release, or else the newest one, checked, in the folder $folder.
    function Get-Suave([string] $folder, [Version] $version) {
        $source = if ($version) { "$releases/download/v$version" } else { "$releases/latest/download" }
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
        if ($version -and (Number (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion) -ne $version) {
            throw 'The download is not the version it says it is, and was thrown away. Nothing was changed.'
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
        Say 'Suave' 'Cyan'
        Say 'A new taskbar, Start menu and window switcher for Windows 11.'
        Write-Host

        # The registry and not the environment, which has the wrong answer in a 32-bit window.
        $machine = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment').PROCESSOR_ARCHITECTURE
        if ([Environment]::OSVersion.Version.Build -lt 22000) {
            Say 'Suave needs Windows 11, and this is an older Windows. Nothing was changed.' 'Yellow'
            return
        }
        if ($machine -ne 'AMD64') {
            Say "Suave needs a computer with an Intel or AMD processor (x64), and this one is $machine. Nothing was changed." 'Yellow'
            return
        }

        # Set by somebody who wants no questions.
        $wish = "$env:SUAVE_DO".Trim().ToLowerInvariant()
        if ($wish -and 'install', 'update', 'remove' -notcontains $wish) {
            Say "SUAVE_DO is '$env:SUAVE_DO', and it can be 'install', 'update' or 'remove'. Nothing was changed." 'Yellow'
            return
        }
        if ($wish) { Say "SUAVE_DO is '$wish', so nothing is asked." }

        $there = Test-Path -LiteralPath $here
        $have = if ($there) { Installed }
        $new = if ($wish -ne 'remove') { Get-Newest }
        $newer = $have -and $new -and $new -gt $have
        # Newer than every release: built by hand, or a release has been taken back.
        $ahead = $have -and $new -and $new -lt $have
        if ($there) {
            if ($newer) {
                Say "Suave $have is installed, $new is out."
                $folder = New-Folder
                Show-Changes $folder $have $new
            } elseif ($ahead) {
                Say "Suave $have is installed, which is newer than the newest release, $new."
            } elseif ($have -and $new) {
                Say "Suave $have is installed. You have the newest."
            } else {
                if ($have) { Say "Suave $have is installed." } else { Say 'Suave is installed, but its file does not say which version it is.' }
                if ($wish -ne 'remove' -and -not $new) { Say 'GitHub did not say which version is the newest.' }
            }
        }

        if ($wish) {
            $choice = switch ($wish) {
                'remove' { if ($there) { 'R' } }
                # Never to an older one, and nothing at all where that cannot be known.
                'update' { if ($newer) { 'U' } }
                'install' { if (-not $there) { 'I' } elseif ($new -and -not $ahead) { 'U' } }
            }
            if (-not $choice) {
                if (-not $there) { Say 'Suave is not installed. Nothing was changed.' }
                else { Say 'Nothing was changed.' }
                return
            }
        } else {
            if ($there) {
                Write-Host
                if ($newer) { Say "[U]  Update to $new" }
                elseif ($ahead) { Say "[U]  Go back to $new" }
                elseif ($new) { Say "[U]  Repair it: fetch $new once more" }
                else { Say '[U]  Update or repair it' }
                Say '[R]  Remove it and get the taskbar of Windows back'
                Say '[C]  Cancel'
            } else {
                Say 'What it will do:'
                Say '  - put one program in your own folder, AppData\Local\Programs\Suave'
                Say '  - hide the taskbar of Windows and take its place, as well as that of the Start menu and of Alt+Tab'
                Say '  - show notifications itself, in place of the banners of Windows'
                Say '  - start by itself when you sign in'
                Say 'What it will not do: change or delete any file of Windows, touch other users, or ask for administrator rights.'
                Write-Host
                Say 'How to undo it: run this same line again and press R. That puts everything back as it was.'
                Say 'If Suave ever falls, it is started again. The taskbar of Windows is back when you remove Suave. In safe mode Windows does not start it.'
                Write-Host
                Say '[I]  Install Suave'
                Say '[C]  Cancel'
            }
            Write-Host
            # Enter updates when there is something newer, and changes nothing when there is not.
            $keys = if (-not $there) { 'IC' } elseif ($new -and -not $newer) { 'CUR' } else { 'URC' }
            $choice = Ask 'Your choice:' $keys 'C'
        }
        if ($choice -eq 'C') {
            Say 'Nothing was changed.'
            return
        }
        $arguments = '--install'
        if ($choice -eq 'R') {
            $arguments = '--uninstall --keep'
            if (-not $wish -and (Ask 'Keep your settings and to-do list of Suave, in case you come back? [Y]es [N]o' 'YN' 'Y') -eq 'N') { $arguments = '--uninstall' }
        }
        Write-Host

        if ($choice -eq 'R') {
            try {
                Run $here $arguments
            } catch [UnauthorizedAccessException] {
                throw
            } catch {
                # Gone but for something that a fresh copy could not do either?
                if (-not (Test-Path -LiteralPath $here)) { throw }
                Say $_.Exception.Message 'Yellow'
                Say 'Trying again with a fresh copy ...'
                if (-not $folder) { $folder = New-Folder }
                Run (Get-Suave $folder) $arguments
            }
        } else {
            if (-not $folder) { $folder = New-Folder }
            Say ("Fetching " + $(if ($new) { "Suave $new" } else { "the newest Suave" }) + " from GitHub ...")
            try {
                Run (Get-Suave $folder $new) $arguments
            } catch [UnauthorizedAccessException] {
                throw "$($_.Exception.Message) Nothing was changed."
            }
            Write-Host
            $now = Installed
            if ($there) { Say "Suave $now runs now. Your settings are as they were." 'Green' }
            else { Say "Suave $now runs now." 'Green' }
            Say 'To update or remove it, run this same line again.'
        }
    } catch {
        Write-Host
        Say $_.Exception.Message 'Yellow'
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
