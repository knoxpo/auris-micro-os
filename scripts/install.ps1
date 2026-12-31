# Installs the `auris` command from a release on GitHub, for Windows on x64:
#
#   irm https://github.com/knoxpo/auris-micro-os/releases/latest/download/install.ps1 | iex
#
# The script on the page of a preview installs that preview. See docs/install.md.
# Works in Windows PowerShell 5.1 and newer. Options are variables, because `iex` takes none:
#
#   $env:AURIS_VERSION = '0.1.0'     this release instead of the latest one, or a preview: '0.1.0-preview.1'
#   $env:AURIS_HOME = 'D:\auris'     the folder for everything, by default .auris in your home folder
#   $env:AURIS_MODIFY_PATH = '1'     add it to your PATH without asking. '0': do not
#   $env:AURIS_NO_INPUT = '1'        never ask. $env:CI = '1' does the same
#   $env:AURIS_UNINSTALL = '1'       remove the command and what `auris setup` put beside it
#   $env:AURIS_BASE_URL              for tests: load the files of AURIS_VERSION from this address
#
# It all is one block, so half a download does nothing. It never uses `exit`, which would close
# the window.
& {
    $ErrorActionPreference = 'Stop'
    # The progress bar makes downloads in PowerShell 5.1 many times slower.
    $ProgressPreference = 'SilentlyContinue'
    $releases = 'https://github.com/knoxpo/auris-micro-os/releases'
    # scripts/release.py writes the version here, only in the copy that belongs to a preview.
    $preview = ''

    # Loads an address into a file. $missing says what it means if the address does not exist.
    function Get-Address([string]$address, [string]$file, [string]$missing) {
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $address -OutFile $file
        } catch {
            $response = $_.Exception.Response
            if ($response -and [int]$response.StatusCode -eq 404) { throw "auris install: $missing" }
            throw "auris install: could not load $address. $($_.Exception.Message)"
        }
    }

    # The version that a program reports, or nothing.
    function Get-ProgramVersion([string]$program) {
        try { $line = & $program --version | Select-Object -First 1 } catch { return $null }
        if ("$line" -match '^auris (\S+)') { return $Matches[1] }
    }

    # True if this entry of PATH is the folder. Entries may hold variables or a last backslash.
    function Test-Entry([string]$entry, [string]$folder) {
        [Environment]::ExpandEnvironmentVariables($entry).Trim().TrimEnd('\') -eq $folder
    }

    # Changes the user's PATH in the registry. `[Environment]::SetEnvironmentVariable` alone would
    # write entries such as %USERPROFILE%\bin back with the variable replaced.
    function Set-UserPath([string]$folder, [bool]$add) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        try {
            $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
            if ($key.GetValueNames() -contains 'Path') { $kind = $key.GetValueKind('Path') }
            $old = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $new = (@($old -split ';') | Where-Object { -not (Test-Entry $_ $folder) }) -join ';'
            if ($add) { $new = if ($new) { "$folder;$new" } else { $folder } }
            if ($new -eq $old) { return }
            $key.SetValue('Path', $new, $kind)
        } finally {
            $key.Close()
        }
        # Setting and removing a variable tells the running programs to read them again.
        $name = 'AURIS_INSTALL_' + [Guid]::NewGuid().ToString('N')
        [Environment]::SetEnvironmentVariable($name, '1', 'User')
        [Environment]::SetEnvironmentVariable($name, [NullString]::Value, 'User')
    }

    function Test-UserPath([string]$folder) {
        $path = [string][Environment]::GetEnvironmentVariable('Path', 'User')
        [bool](@($path -split ';') | Where-Object { Test-Entry $_ $folder })
    }

    if ($env:OS -ne 'Windows_NT') {
        throw "auris install: this script is for Windows. On macOS and Linux: curl -fsSL $releases/latest/download/install.sh | sh"
    }

    $auris = $env:AURIS_HOME
    if (-not $auris) { $auris = Join-Path $env:USERPROFILE '.auris' }
    if ($auris -notmatch '^([A-Za-z]:[\\/]|\\\\)') { throw "auris install: AURIS_HOME has to be a full path, not '$auris'" }
    if ($auris.Contains(';')) { throw "auris install: AURIS_HOME cannot have a semicolon in it: $auris" }
    $auris = [IO.Path]::GetFullPath($auris)
    if ($auris -eq [IO.Path]::GetPathRoot($auris) -or $auris.TrimEnd('\') -eq $env:USERPROFILE.TrimEnd('\')) {
        throw "auris install: AURIS_HOME cannot be $auris. It has to be a folder only for Auris"
    }
    $auris = $auris.TrimEnd('\')
    $bin = Join-Path $auris 'bin'
    $command = Join-Path $bin 'auris.exe'

    if ($env:AURIS_UNINSTALL -eq '1') {
        Set-UserPath $bin $false
        # The compilers that `auris setup` installed, and their names in rustup. A folder counts only with
        # the mark of Auris in it. A name counts if it is a link into this folder, or if this folder lists it
        # and it leads where Auris makes links. Another AURIS_HOME and everybody else keep theirs.
        $rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
        # Links hold the full path, and RUSTUP_HOME may have a short one, such as C:\Users\RUNNER~1.
        $names = [IO.Path]::GetFullPath((Join-Path $rustup 'toolchains'))
        $compilers = Join-Path $auris 'toolchains'
        # AURIS_HOME can be a link, and a name can lead to the real folder.
        $real = $compilers
        if (Test-Path -LiteralPath $auris) {
            $home_ = Get-Item -LiteralPath $auris -Force
            if ($home_.LinkType) { $real = Join-Path "$($home_.Target)" 'toolchains' }
        }
        $listed = Join-Path $auris 'rustup-names'
        $listed = @(if (Test-Path -LiteralPath $listed) { Get-Content -LiteralPath $listed })
        # `auris setup` installs rustup without changing PATH.
        $program = (Get-Command rustup -ErrorAction SilentlyContinue).Source
        if (-not $program) {
            $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
            $candidate = Join-Path $cargo 'bin\rustup.exe'
            if (Test-Path -LiteralPath $candidate) { $program = $candidate }
        }
        $removed = $false
        if (Test-Path -LiteralPath $names) {
            foreach ($link in @(Get-ChildItem -LiteralPath $names -Force | Where-Object { $_.Name -like 'auris-esp32-*' -or $_.Name -like 'auris-path-*' })) {
                if (-not $link.LinkType) { continue }
                $to = "$($link.Target)"
                $own = $to.StartsWith("$compilers\", [StringComparison]::OrdinalIgnoreCase) -or
                    $to.StartsWith("$real\", [StringComparison]::OrdinalIgnoreCase) -or
                    ($listed -contains $link.Name -and ($link.Name -like 'auris-path-*' -or $to -eq (Join-Path $names 'esp')))
                if (-not $own) { continue }
                if ($program) {
                    foreach ($line in @(& $program override list)) {
                        $path, $name = $line -split "`t", 2
                        if ($name -and $name.Trim() -eq $link.Name) {
                            # rustup fills the path with spaces up to a width, and says so if the folder is gone.
                            $path = $path.TrimEnd() -replace ' \((not exist|not a directory)\)$', ''
                            & $program override unset --path $path.TrimEnd() | Out-Null
                        }
                    }
                }
                $removed = $true
                # Only the link. Remove-Item in an old PowerShell can also empty the folder behind it.
                [IO.Directory]::Delete($link.FullName, $false)
            }
        }
        if ($removed -and -not $program) {
            Write-Host 'rustup was not found, so it may still name removed compilers for some folders. `rustup override list` shows those.'
        }
        if (Test-Path -LiteralPath $compilers) {
            Get-ChildItem -LiteralPath $compilers -Force |
                Where-Object { $_.Name -like '.download-*' -or (Test-Path -LiteralPath (Join-Path $_.FullName 'auris-tool.toml')) } |
                ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force }
        }
        # What `auris setup` loaded into `tools`, and what this computer has chosen. All other files stay.
        foreach ($path in 'bin\auris.exe', 'export-esp.sh', 'export-esp.ps1', 'tools.toml', 'tools.lock', 'rustup-names', 'shell.zsh', 'shell.bash') {
            $path = Join-Path $auris $path
            if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Force }
        }
        $tools = Join-Path $auris 'tools'
        if (Test-Path -LiteralPath $tools) {
            # A folder of espup or espflash counts with the mark of Auris in it, or with only the program, as
            # an older Auris left it.
            Get-ChildItem -LiteralPath $tools -Force |
                Where-Object {
                    $program = "$(($_.Name -split '-')[0]).exe"
                    $_.Name -like '.download-*' -or (($_.Name -like 'espup-*' -or $_.Name -like 'espflash-*') -and
                        ((Test-Path -LiteralPath (Join-Path $_.FullName 'auris-tool.toml')) -or
                            -not (Get-ChildItem -LiteralPath $_.FullName -Force | Where-Object { $_.Name -ne $program })))
                } |
                ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force }
        }
        if (Test-Path -LiteralPath $bin) {
            Get-ChildItem -LiteralPath $bin -Filter 'auris-old-*.exe' | Remove-Item -Force
        }
        foreach ($folder in $bin, $tools, $compilers, $auris) {
            if ((Test-Path -LiteralPath $folder) -and -not (Get-ChildItem -LiteralPath $folder -Force)) {
                Remove-Item -LiteralPath $folder
            }
        }
        if (Test-Path -LiteralPath $auris) {
            Write-Host "Removed Auris. $auris stays, because it holds other files."
        } else {
            Write-Host "Auris is removed from $auris"
        }
        Write-Host ''
        Write-Host 'Rust stays, and so does every toolchain that Auris did not install, because other projects may use them.'
        Write-Host 'An older Auris installed its ESP32 compiler under the name esp. If nothing else uses that, remove it with:'
        Write-Host '  rustup toolchain uninstall esp'
        return
    }

    # The processor of the computer. $env:PROCESSOR_ARCHITECTURE is that of this program.
    $machine = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
    $processor = (Get-ItemProperty $machine).PROCESSOR_ARCHITECTURE
    if ($processor -eq 'ARM64') { throw 'auris install: Windows on ARM is not supported yet, only x64' }
    if ($processor -ne 'AMD64') { throw "auris install: there is no auris for Windows on $processor, only for x64" }
    $triple = 'x86_64-pc-windows-msvc'

    $version = "$env:AURIS_VERSION" -replace '^v', ''
    if (-not $version) { $version = $preview }
    $number = '(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}(?:-preview\.[1-9][0-9]*)?'
    if ($version -and $version -cnotmatch "\A$number\z") {
        throw "auris install: '$version' is not a version, such as 0.1.0 or 0.1.0-preview.1"
    }
    $missing = "Auris has no normal release yet. The previews are on $releases"
    if ($version) { $missing = "there is no release $version of Auris" }
    if ($env:AURIS_BASE_URL) {
        if (-not $version) { throw 'auris install: AURIS_BASE_URL needs AURIS_VERSION too' }
        $list = $env:AURIS_BASE_URL
    } elseif ($version) {
        $list = "$releases/download/v$version"
    } else {
        $list = "$releases/latest/download"
    }

    # Older systems do not offer TLS 1.2 by themselves, and GitHub needs it.
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $work = Join-Path ([IO.Path]::GetTempPath()) ('auris-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $work | Out-Null
    $new = $null
    try {
        $sums = Join-Path $work 'SHA256SUMS'
        Get-Address "$list/SHA256SUMS" $sums $missing
        # Only a plain name of the expected form, so nothing can land outside the temporary folder.
        $pattern = '\A([0-9a-f]{64})  (auris-(' + $number + ')-' + $triple + '\.zip)\z'
        $entries = @(Get-Content -LiteralPath $sums | Where-Object { $_ -cmatch $pattern })
        if ($entries.Count -ne 1) { throw "auris install: this release has no single file for $triple" }
        $null = $entries[0] -cmatch $pattern
        $sum, $archive, $found = $Matches[1], $Matches[2], $Matches[3]
        if ($version -and $found -ne $version) { throw "auris install: release $version has a file for version $found" }
        # GitHub calls no preview the latest release, unless somebody forgot to mark it as one.
        if (-not $version -and $found -like '*-preview.*') {
            throw "auris install: the latest release is a preview. To get it, ask for it: `$env:AURIS_VERSION = '$found'"
        }
        $version = $found

        # From exactly this version, because a new release may have come since the list was loaded.
        $files = $env:AURIS_BASE_URL
        if (-not $files) { $files = "$releases/download/v$version" }
        Write-Host "Loading auris $version for $triple"
        $zip = Join-Path $work $archive
        Get-Address "$files/$archive" $zip "release $version has no file $archive, although its list names it"
        if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $sum) {
            throw "auris install: $archive is damaged: its checksum is wrong. Nothing was changed. Try again"
        }
        $unpacked = Join-Path $work 'unpacked'
        Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
        $program = Join-Path $unpacked 'auris.exe'
        if (-not (Test-Path -LiteralPath $program -PathType Leaf)) {
            throw "auris install: $archive does not hold auris.exe. Nothing was changed"
        }

        # The old command stays until the new one has run, in the folder where it will be.
        New-Item -ItemType Directory -Force -Path $bin | Out-Null
        $new = Join-Path $bin "auris-new-$PID.exe"
        Copy-Item -LiteralPath $program -Destination $new -Force
        if ((Get-ProgramVersion $new) -ne $version) {
            throw "auris install: the new auris does not run here, or is not version $version. Nothing was changed"
        }
        # Windows does not overwrite a program that runs, but it can be renamed.
        Get-ChildItem -LiteralPath $bin -Filter 'auris-old-*.exe' | Remove-Item -Force -ErrorAction SilentlyContinue
        $old = $null
        if (Test-Path -LiteralPath $command) {
            $old = Join-Path $bin ('auris-old-' + [Guid]::NewGuid().ToString('N') + '.exe')
            Move-Item -LiteralPath $command -Destination $old
        }
        try {
            Move-Item -LiteralPath $new -Destination $command
        } catch {
            if ($old) { Move-Item -LiteralPath $old -Destination $command }
            throw
        }
        # If it still runs, the next update or uninstall removes it.
        if ($old) { Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue }
        Write-Host "Installed auris $version in $bin"
    } finally {
        if ($new -and (Test-Path -LiteralPath $new)) { Remove-Item -LiteralPath $new -Force -ErrorAction SilentlyContinue }
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }

    $ready = Test-UserPath $bin
    if (-not $ready) {
        $answer = $env:AURIS_MODIFY_PATH
        if ($answer -ne '1' -and $answer -ne '0') {
            $answer = '0'
            # The same rule as for `auris`: nobody is asked if one of these is set.
            $quiet = @($env:CI, $env:AURIS_NO_INPUT) | Where-Object { $_ -and $_ -ne '0' -and $_ -ne 'false' }
            if (-not $quiet -and [Environment]::UserInteractive -and -not [Console]::IsInputRedirected -and -not [Console]::IsOutputRedirected) {
                # Fails in a PowerShell that was started without questions. Then nothing is changed.
                try { if ((Read-Host "Add $bin to your PATH? [Y/n]") -match '^\s*(y|yes)?\s*$') { $answer = '1' } } catch { }
            }
        }
        if ($answer -eq '1') {
            Set-UserPath $bin $true
            $ready = $true
            Write-Host 'Added it to your PATH.'
        } else {
            Write-Host "Your PATH was not changed. To start it as ``auris``, add this folder: $bin"
        }
    }
    $other = Get-Command auris -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($other -and $other.Source -ne $command) {
        Write-Host "Note: another auris comes first in PATH: $($other.Source)"
    }
    # For this window. New ones read it from the registry.
    $start = "& '$($command -replace "'", "''")'"
    if ($ready) {
        $start = 'auris'
        if (-not (@($env:Path -split ';') | Where-Object { Test-Entry $_ $bin })) { $env:Path = "$bin;$env:Path" }
    }
    Write-Host ''
    if ($env:AURIS_HOME) { Write-Host "Keep AURIS_HOME set to $auris. ``auris setup``, updates and uninstalling need it." }
    Write-Host 'For completion, add this line to the file that $PROFILE names:'
    Write-Host "  $start completion powershell | Out-String | Invoke-Expression"
    Write-Host 'Next:'
    Write-Host "  $start setup   get the compiler and tools for the ESP32"
    Write-Host "  $start new     create a project"
}
