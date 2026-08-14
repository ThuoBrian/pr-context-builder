#!/usr/bin/env pwsh
#Requires -Version 7.0
# pr-context.ps1 — friendly interactive wrapper for pr-context-builder on Windows/PowerShell
#
# Reads all prompts from the console so stdin remains available for piped diffs.
# All status / UI messages go to the information stream (Write-Host) so stdout is pure JSON.

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Resolve the script's real directory, even if invoked via a symlink/junction.
$scriptPath = $PSCommandPath
if (-not $scriptPath) {
    $scriptPath = $MyInvocation.MyCommand.Path
}
if (Test-Path -PathType Leaf -Path $scriptPath) {
    $scriptPath = (Get-Item $scriptPath).Target
    if (-not $scriptPath) {
        $scriptPath = $PSCommandPath
    }
}
$scriptDir = Split-Path -Parent $scriptPath
$binary = Join-Path $scriptDir 'target' 'release' 'pr-context-builder.exe'
if (-not $IsWindows) {
    $binary = Join-Path $scriptDir 'target' 'release' 'pr-context-builder'
}

if (-not (Test-Path -PathType Leaf $binary)) {
    Write-Host '⚠️  Release binary not found at' $binary
    Write-Host 'Building now with cargo...'
    Push-Location $scriptDir
    try {
        & cargo build --release
    } finally {
        Pop-Location
    }
}

if (-not (Test-Path -PathType Leaf $binary)) {
    Write-Host '❌ Failed to build or locate' $binary
    exit 1
}

# Helper: read a line from the console host so stdin stays free.
function Read-ConsoleLine {
    param(
        [Parameter(Mandatory)]
        [string]$Prompt,

        [switch]$Secret
    )
    if ($Secret) {
        return Read-Host -Prompt $Prompt -AsSecureString | ConvertFrom-SecureString
    }
    return (Read-Host -Prompt $Prompt).Trim()
}

function Test-Affirmative {
    param([string]$value)
    return $value -and ($value.Trim().ToLowerInvariant() -in @('y', 'yes'))
}

function Test-DefaultYes {
    param([string]$value)
    $v = if ($value) { $value.Trim().ToLowerInvariant() } else { 'y' }
    return $v -in @('', 'y', 'yes')
}

Write-Host ''
Write-Host '🧠 PR Context Builder'
Write-Host '====================='
Write-Host ''

# --- Choose data source ---
Write-Host 'Choose a data source:'
Write-Host '  1) GitHub PR'
Write-Host '  2) Local git commit range'
Write-Host '  3) Local working-tree changes'
Write-Host '  4) Diff from stdin'
$source = Read-ConsoleLine 'Selection [1-4]'

$argsList = [System.Collections.Generic.List[string]]::new()
$envExports = @{}  # secret env vars to pass to child only

if ($source -eq '1') {
    $prRef = Read-ConsoleLine 'GitHub PR URL or owner/repo/number'
    if ([string]::IsNullOrWhiteSpace($prRef)) {
        Write-Host '❌ PR reference is required'
        exit 1
    }
    $argsList.Add('--github-pr')
    $argsList.Add($prRef)

    if ($env:GITHUB_TOKEN) {
        Write-Host '✅ Using GITHUB_TOKEN from environment'
    } else {
        $token = Read-ConsoleLine 'GitHub token (optional, press Enter to skip)' -Secret
        if (-not [string]::IsNullOrWhiteSpace($token)) {
            $envExports['GITHUB_TOKEN'] = $token
        }
    }

    $repo = Read-ConsoleLine 'Local repo path for enrichment (optional)'
    if (-not [string]::IsNullOrWhiteSpace($repo)) {
        $argsList.Add('--repo')
        $argsList.Add($repo)
    }
}
elseif ($source -eq '2') {
    $range = Read-ConsoleLine 'Commit range (e.g. main..feature)'
    if ([string]::IsNullOrWhiteSpace($range)) {
        Write-Host '❌ Commit range is required'
        exit 1
    }
    $argsList.Add($range)

    $repo = Read-ConsoleLine 'Repo path (optional, defaults to current dir)'
    if (-not [string]::IsNullOrWhiteSpace($repo)) {
        $argsList.Add('--repo')
        $argsList.Add($repo)
    }
}
elseif ($source -eq '3') {
    $repo = Read-ConsoleLine 'Repo path (optional, defaults to current dir)'
    if (-not [string]::IsNullOrWhiteSpace($repo)) {
        $argsList.Add('--repo')
        $argsList.Add($repo)
    }
}
elseif ($source -eq '4') {
    $argsList.Add('--stdin')
    Write-Host 'Paste the diff below and press Ctrl+Z then Enter when done.'
    Write-Host '(Or pipe a diff into this script.)'
    Write-Host ''
}
else {
    Write-Host '❌ Invalid selection'
    exit 1
}

# --- Optional metadata ---
Write-Host ''
$title = Read-ConsoleLine 'PR title (optional)'
if (-not [string]::IsNullOrWhiteSpace($title)) {
    $argsList.Add('--title')
    $argsList.Add($title)
}

$author = Read-ConsoleLine 'PR author (optional)'
if (-not [string]::IsNullOrWhiteSpace($author)) {
    $argsList.Add('--author')
    $argsList.Add($author)
}

$descFile = Read-ConsoleLine 'PR description file path (optional)'
if (-not [string]::IsNullOrWhiteSpace($descFile)) {
    if (Test-Path -PathType Leaf $descFile) {
        $description = Get-Content -Raw $descFile
        $argsList.Add('--description')
        $argsList.Add($description)
    } else {
        Write-Host "⚠️  Description file not found: $descFile"
    }
}

# --- LLM mode ---
Write-Host ''
$briefing = Read-ConsoleLine 'Generate LLM briefing? [y/N]'
if (Test-Affirmative $briefing) {
    $argsList.Add('--briefing')

    Write-Host 'Choose LLM backend:'
    Write-Host '  1) OpenAI-compatible (requires API key)'
    Write-Host '  2) Local Ollama'
    $llm = Read-ConsoleLine 'Selection [1-2]'

    if ($llm -eq '1') {
        if ($env:OPENAI_API_KEY) {
            Write-Host '✅ Using OPENAI_API_KEY from environment'
        } else {
            $apiKey = Read-ConsoleLine 'OpenAI API key' -Secret
            if (-not [string]::IsNullOrWhiteSpace($apiKey)) {
                $envExports['OPENAI_API_KEY'] = $apiKey
            }
        }

        $model = Read-ConsoleLine 'Model [gpt-4o-mini]'
        if (-not [string]::IsNullOrWhiteSpace($model)) {
            $argsList.Add('--model')
            $argsList.Add($model)
        }
    }
    elseif ($llm -eq '2') {
        $argsList.Add('--ollama')

        $ollamaUrl = Read-ConsoleLine 'Ollama URL [http://localhost:11434]'
        if (-not [string]::IsNullOrWhiteSpace($ollamaUrl)) {
            $argsList.Add('--ollama-url')
            $argsList.Add($ollamaUrl)
        }

        $ollamaModel = Read-ConsoleLine 'Ollama model [llama3.1]'
        if (-not [string]::IsNullOrWhiteSpace($ollamaModel)) {
            $argsList.Add('--ollama-model')
            $argsList.Add($ollamaModel)
        }

        $promptStyle = Read-ConsoleLine 'Prompt style [default/local]'
        if (-not [string]::IsNullOrWhiteSpace($promptStyle)) {
            $argsList.Add('--prompt')
            $argsList.Add($promptStyle)
        }
    }
    else {
        Write-Host '❌ Invalid LLM backend'
        exit 1
    }
}

# --- Output options ---
Write-Host ''
$pretty = Read-ConsoleLine 'Pretty-print JSON output? [Y/n]'
if (Test-DefaultYes $pretty) {
    $argsList.Add('--pretty')
}

# --- Run ---
Write-Host ''
Write-Host '▶ Running pr-context-builder...'
Write-Host ''

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $binary
$psi.Arguments = ($argsList | ForEach-Object { '"' + $_.Replace('"', '""') + '"' }) -join ' '
$psi.UseShellExecute = $false
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true

foreach ($kv in $envExports.GetEnumerator()) {
    $psi.Environment[$kv.Key] = $kv.Value
}

$proc = [System.Diagnostics.Process]::Start($psi)
$stdoutTask = $proc.StandardOutput.ReadToEndAsync()
$stderrTask = $proc.StandardError.ReadToEndAsync()
[void]$proc.WaitForExit()

$stdout = $stdoutTask.Result
$stderr = $stderrTask.Result

if ($stderr) {
    # Forward status/progress output to the host stream, not stdout.
    $stderr -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host $_ }
}

Write-Output $stdout

Write-Host ''
Write-Host '✅ Done'
