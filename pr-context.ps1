<#
.SYNOPSIS
    pr-context.ps1 - friendly interactive wrapper for pr-context-builder.exe (native PowerShell)

.DESCRIPTION
    Mirrors pr-context.sh for users running native Windows PowerShell instead of
    Git Bash/WSL. Prompts you through data source selection, optional PR metadata,
    and LLM backend choice, then runs the built binary.

    All prompts/status go to the host (via Write-Host), never into the success
    stream, so stdout stays pure JSON - `./pr-context.ps1 > out.json` works the
    same way the bash script's `>&2` redirects do.

    Secrets (API key, GitHub token) are passed only into the child process's own
    environment block, never into $env: of this PowerShell session, so they don't
    leak into your interactive shell after the script exits.

.NOTES
    Requires a native Windows build of pr-context-builder.exe (built with either
    the MSVC or GNU Rust toolchain plus a matching C toolchain, since the `git2`
    dependency compiles libgit2 from source). If `cargo build --release` fails
    here with a linker error, you likely don't have Visual Studio Build Tools
    (C++ workload) or mingw-w64 installed - see README.md.

    If this file was downloaded rather than cloned, Windows may block it as
    coming from the internet. Run `Unblock-File .\pr-context.ps1` first, and if
    your execution policy blocks unsigned scripts:
      Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -File .\pr-context.ps1
#>

# Capture any piped input (e.g. `git diff | .\pr-context.ps1`) immediately, before
# any Read-Host prompt runs. $input is a one-shot forward-only enumerator; if
# nothing was piped this yields an empty collection right away (non-blocking).
$stdinDiff = (@($input) -join "`n")

$ErrorActionPreference = 'Stop'

# --- Resolve binary, auto-build if missing ---
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Binary = Join-Path $ScriptDir 'target\release\pr-context-builder.exe'

if (-not (Test-Path $Binary)) {
    Write-Host "Release binary not found at $Binary"
    Write-Host 'Building now with cargo...'
    $manifest = Join-Path $ScriptDir 'Cargo.toml'
    & cargo build --release --manifest-path $manifest
    if ($LASTEXITCODE -ne 0) {
        Write-Host 'Failed to build pr-context-builder (cargo build --release failed).'
        exit 1
    }
}

if (-not (Test-Path $Binary)) {
    Write-Host "Failed to build or locate $Binary"
    exit 1
}

function ConvertTo-EscapedArgument {
    # Windows PowerShell 5.1 Desktop's ProcessStartInfo has no .ArgumentList
    # property (that's .NET Core/5+ only), so arguments must be joined into a
    # single command-line string ourselves. This implements the same escaping
    # algorithm CommandLineToArgvW expects (and that .NET's own ArgumentList
    # uses internally), so values containing spaces/quotes/backslashes (e.g. a
    # multi-line --description) round-trip correctly.
    param([string]$Value)

    if ($Value -eq '') { return '""' }
    if ($Value -notmatch '[\s"]') { return $Value }

    $sb = New-Object System.Text.StringBuilder
    [void]$sb.Append('"')
    $i = 0
    while ($i -lt $Value.Length) {
        $backslashCount = 0
        while ($i -lt $Value.Length -and $Value[$i] -eq '\') {
            $backslashCount++
            $i++
        }

        if ($i -eq $Value.Length) {
            # Trailing backslashes precede the closing quote: double them.
            [void]$sb.Append('\' * ($backslashCount * 2))
        } elseif ($Value[$i] -eq '"') {
            # Backslashes followed by a literal quote: double them, then escape the quote.
            [void]$sb.Append('\' * ($backslashCount * 2 + 1))
            [void]$sb.Append('"')
            $i++
        } else {
            # Backslashes not followed by a quote: pass through unchanged.
            [void]$sb.Append('\' * $backslashCount)
            [void]$sb.Append($Value[$i])
            $i++
        }
    }
    [void]$sb.Append('"')
    return $sb.ToString()
}

function Read-Prompt {
    param(
        [string]$Text,
        [switch]$Secret
    )
    if ($Secret) {
        $secure = Read-Host -Prompt $Text -AsSecureString
        $bstr = [System.Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
        try {
            return [System.Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
        } finally {
            [System.Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
        }
    }
    return (Read-Host -Prompt $Text)
}

Write-Host ''
Write-Host 'PR Context Builder'
Write-Host '==================='
Write-Host ''

$ArgsList = New-Object System.Collections.Generic.List[string]
$EnvVars = @{}

# --- Choose data source ---
Write-Host 'Choose a data source:'
Write-Host '  1) GitHub PR'
Write-Host '  2) Local git commit range'
Write-Host '  3) Local working-tree changes'
Write-Host '  4) Diff from stdin'
$source = (Read-Prompt 'Selection [1-4]').Trim()

switch ($source) {
    '1' {
        $prRef = (Read-Prompt 'GitHub PR URL or owner/repo/number').Trim()
        if (-not $prRef) {
            Write-Host 'PR reference is required'
            exit 1
        }
        $ArgsList.Add('--github-pr'); $ArgsList.Add($prRef)

        if ($env:GITHUB_TOKEN) {
            Write-Host 'Using GITHUB_TOKEN from environment'
        } else {
            $token = Read-Prompt 'GitHub token (optional, press Enter to skip)'
            if ($token) { $EnvVars['GITHUB_TOKEN'] = $token }
        }

        $repo = (Read-Prompt 'Local repo path for enrichment (optional)').Trim()
        if ($repo) { $ArgsList.Add('--repo'); $ArgsList.Add($repo) }
    }
    '2' {
        $range = (Read-Prompt 'Commit range (e.g. main..feature)').Trim()
        if (-not $range) {
            Write-Host 'Commit range is required'
            exit 1
        }
        $ArgsList.Add($range)

        $repo = (Read-Prompt 'Repo path (optional, defaults to current dir)').Trim()
        if ($repo) { $ArgsList.Add('--repo'); $ArgsList.Add($repo) }
    }
    '3' {
        $repo = (Read-Prompt 'Repo path (optional, defaults to current dir)').Trim()
        if ($repo) { $ArgsList.Add('--repo'); $ArgsList.Add($repo) }
    }
    '4' {
        $ArgsList.Add('--stdin')
        if ($stdinDiff) {
            Write-Host 'Using diff piped into this script.'
        } else {
            Write-Host 'Paste the diff below and press Ctrl+Z then Enter when done.'
            $stdinDiff = [Console]::In.ReadToEnd()
        }
        Write-Host ''
    }
    default {
        Write-Host 'Invalid selection'
        exit 1
    }
}

# --- Optional metadata ---
Write-Host ''
$title = Read-Prompt 'PR title (optional)'
if ($title) { $ArgsList.Add('--title'); $ArgsList.Add($title) }

$author = Read-Prompt 'PR author (optional)'
if ($author) { $ArgsList.Add('--author'); $ArgsList.Add($author) }

$descFile = (Read-Prompt 'PR description file path (optional)').Trim()
if ($descFile) {
    if (Test-Path $descFile) {
        $ArgsList.Add('--description'); $ArgsList.Add((Get-Content -Raw $descFile))
    } else {
        Write-Host "Description file not found: $descFile"
    }
}

# --- LLM mode ---
Write-Host ''
$briefing = Read-Prompt 'Generate LLM briefing? [y/N]'
if ($briefing -match '^[Yy]$') {
    $ArgsList.Add('--briefing')

    Write-Host 'Choose LLM backend:'
    Write-Host '  1) OpenAI-compatible (requires API key)'
    Write-Host '  2) Local Ollama'
    $llm = (Read-Prompt 'Selection [1-2]').Trim()

    if ($llm -eq '1') {
        if ($env:OPENAI_API_KEY) {
            Write-Host 'Using OPENAI_API_KEY from environment'
        } else {
            $apiKey = Read-Prompt 'OpenAI API key' -Secret
            if ($apiKey) { $EnvVars['OPENAI_API_KEY'] = $apiKey }
        }

        $model = Read-Prompt 'Model [gpt-4o-mini]'
        if ($model) { $ArgsList.Add('--model'); $ArgsList.Add($model) }
    } elseif ($llm -eq '2') {
        $ArgsList.Add('--ollama')

        $ollamaUrl = Read-Prompt 'Ollama URL [http://localhost:11434]'
        if ($ollamaUrl) { $ArgsList.Add('--ollama-url'); $ArgsList.Add($ollamaUrl) }

        $ollamaModel = Read-Prompt 'Ollama model [llama3.1]'
        if ($ollamaModel) { $ArgsList.Add('--ollama-model'); $ArgsList.Add($ollamaModel) }
    } else {
        Write-Host 'Invalid LLM backend'
        exit 1
    }
}

# --- Output options ---
Write-Host ''
$pretty = (Read-Prompt 'Pretty-print JSON output? [Y/n]').Trim().ToLowerInvariant()
if (-not $pretty -or $pretty -eq 'y' -or $pretty -eq 'yes') {
    $ArgsList.Add('--pretty')
}

# --- Run ---
Write-Host ''
Write-Host 'Running pr-context-builder...'
Write-Host ''

# Invoke via ProcessStartInfo (not the `&` call operator) so secrets can be
# injected into the child's environment block only, never into this session's
# $env:, and so we can feed a captured/pasted diff into the child's stdin
# without needing the process's own OS stdin handle to still be connected.
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $Binary
$psi.UseShellExecute = $false
$psi.RedirectStandardOutput = $false
$psi.RedirectStandardError = $false
$psi.RedirectStandardInput = ($source -eq '4')
$psi.Arguments = ($ArgsList | ForEach-Object { ConvertTo-EscapedArgument $_ }) -join ' '

foreach ($key in $EnvVars.Keys) {
    $psi.EnvironmentVariables[$key] = $EnvVars[$key]
}

$proc = [System.Diagnostics.Process]::Start($psi)

if ($source -eq '4') {
    $proc.StandardInput.Write($stdinDiff)
    $proc.StandardInput.Close()
}

$proc.WaitForExit()

Write-Host ''
if ($proc.ExitCode -eq 0) {
    Write-Host 'Done'
} else {
    Write-Host "pr-context-builder exited with code $($proc.ExitCode)"
}
exit $proc.ExitCode
