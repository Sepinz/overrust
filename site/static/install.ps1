# Installs the OverRust compiler (overrust.exe) from a GitHub release.
#
#   irm https://sepinz.github.io/overrust/install.ps1 | iex
#
# Environment:
#   OVERRUST_VERSION         release tag, such as v1.0.0-rc.4 (default: the newest)
#   OVERRUST_HOME            install folder (default: ~\.overrust); the binary goes in bin\
#   OVERRUST_NO_MODIFY_PATH  set to 1 to leave the user PATH alone
#
# The archive is checked against the release's SHA256SUMS.txt before
# anything is installed.

# A script block, not a function: under `irm | iex` the script runs in
# the caller's session, which must keep its own preferences and names.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $repo = 'Sepinz/overrust'
    $api = if ($env:OVERRUST_API) { $env:OVERRUST_API } else { "https://api.github.com/repos/$repo" }
    $downloads = if ($env:OVERRUST_DOWNLOADS) { $env:OVERRUST_DOWNLOADS } else { "https://github.com/$repo/releases/download" }
    $home_dir = if ($env:OVERRUST_HOME) { $env:OVERRUST_HOME } else { Join-Path $HOME '.overrust' }
    $bin = Join-Path $home_dir 'bin'
    $triple = if ($env:OVERRUST_TARGET) { $env:OVERRUST_TARGET } else { 'x86_64-pc-windows-msvc' }

    if (-not $env:OVERRUST_TARGET -and [Environment]::Is64BitOperatingSystem -eq $false) {
        throw 'overrust: no prebuilt binary for 32-bit Windows; build from source: cargo install --git https://github.com/Sepinz/overrust overrust-cli'
    }

    $version = $env:OVERRUST_VERSION
    if (-not $version) {
        # Every release so far is a pre-release, which /releases/latest
        # skips: take the newest release that is not a draft.
        $releases = Invoke-RestMethod -Uri "$api/releases?per_page=20" -Headers @{ 'User-Agent' = 'overrust-installer' }
        $version = ($releases | Where-Object { -not $_.draft } | Select-Object -First 1).tag_name
        if (-not $version) { throw "overrust: could not find a release of $repo" }
    }

    $name = "overrust-$version-$triple"
    Write-Host "overrust: installing OverRust $version ($triple) into $bin"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("overrust-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $zip = Join-Path $tmp "$name.zip"
        $sums = Join-Path $tmp 'SHA256SUMS.txt'
        Invoke-WebRequest -UseBasicParsing -Uri "$downloads/$version/$name.zip" -OutFile $zip
        Invoke-WebRequest -UseBasicParsing -Uri "$downloads/$version/SHA256SUMS.txt" -OutFile $sums

        $line = Get-Content $sums | Where-Object { $_ -match "^([0-9a-fA-F]{64})\s+\*?$([regex]::Escape("$name.zip"))$" } | Select-Object -First 1
        if (-not $line) { throw "overrust: SHA256SUMS.txt has no line for $name.zip" }
        $expected = ($line -split '\s+')[0].ToLower()
        $actual = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash.ToLower()
        if ($expected -ne $actual) { throw "overrust: checksum mismatch for $name.zip (expected $expected, got $actual)" }

        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $exe = Join-Path (Join-Path $tmp $name) 'overrust.exe'
        if (-not (Test-Path $exe)) { throw 'overrust: the archive has no overrust.exe' }
        New-Item -ItemType Directory -Force -Path $bin | Out-Null
        $target = Join-Path $bin 'overrust.exe'
        # A running overrust.exe cannot be overwritten, but it can be
        # renamed: move it aside, and it keeps running.
        if (Test-Path $target) {
            $old = "$target.old"
            Remove-Item -Force $old -ErrorAction SilentlyContinue
            if (Test-Path $old) { $old = "$target.$([Guid]::NewGuid()).old" }
            Move-Item -Force $target $old
        }
        Copy-Item -Force $exe $target
    }
    finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }

    $installed = & (Join-Path $bin 'overrust.exe') --version
    Write-Host "overrust: installed $installed"

    if ($env:OVERRUST_NO_MODIFY_PATH -eq '1') {
        if (-not (($env:Path -split ';') -contains $bin)) { Write-Host "overrust: add $bin to your PATH to run overrust" }
        return
    }
    # The user PATH as stored, without expanding entries such as
    # %USERPROFILE%\bin, written back as an expandable string, so that the
    # other entries are kept exactly as they were.
    $key = (Get-Item 'HKCU:\').OpenSubKey('Environment', $true)
    try {
        $user_path = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $parts = @($user_path -split ';' | Where-Object { $_ })
        if ($parts -contains $bin) { return }
        $key.SetValue('Path', (($parts + $bin) -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString)
    }
    finally {
        $key.Close()
    }
    # Tell running programs (Explorer, new terminals) that it changed.
    [Environment]::SetEnvironmentVariable('OVERRUST_PATH_UPDATE', '1', 'User')
    [Environment]::SetEnvironmentVariable('OVERRUST_PATH_UPDATE', $null, 'User')
    $env:Path = "$env:Path;$bin"
    Write-Host "overrust: added $bin to your user PATH; open a new terminal to use overrust"
}
