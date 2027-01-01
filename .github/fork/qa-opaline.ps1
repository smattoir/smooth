# Local Windows smoke test. Uses only the off-screen renderer with demo data.
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [switch]$Extended
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new directory for the results.' }
$root = (New-Item -ItemType Directory -Path $OutputDirectory).FullName
Add-Type -AssemblyName System.Drawing
$views = @(
    'home', 'month', 'calendar', 'notes-many', 'player', 'activities', 'activities=full', 'activities=live', 'activities=private', 'activities=empty',
    'smart-drop', 'clips', 'clips-picture', 'quick-action', 'quick-layout', 'shelf', 'shelf-pick', 'workspace', 'workspaces',
    'modes', 'mode', 'mode-audio', 'mode-volume', 'mode-import', 'mode-stream', 'mode-work', 'smart-dock', 'privacy', 'private-home', 'ocr', 'plus-text', 'plus-links', 'plus-image',
    'plus-gray', 'transfer', 'transfer-qr', 'transfer-peer', 'transfer-send', 'transfer-done', 'desktop=clock', 'desktop=weather',
    'desktop=music', 'desktop=system', 'themes', 'themes-shared', 'themes-trial', 'scenes', 'scenes=trial', 'scenes=hub',
    'scenes=studio', 'scenes=catalog', 'downloads', 'downloads=full', 'sound', 'sound-guide', 'mic-guide', 'routing', 'soundbar', 'settings-extras', 'bar'
)
$cases = foreach ($size in '1366x768', '960x540', '768x432', '683x384') {
    @{Name = $size; Options = @("screen=$size"); Views = $views}
}
if ($Extended) {
    $subset = @('home', 'month', 'activities=full', 'private-home', 'downloads=full', 'themes-trial', 'scenes', 'scenes=studio',
                'transfer-qr', 'mode', 'sound-guide', 'mic-guide', 'settings-extras', 'bar')
    $cases += @(
        @{Name = 'light'; Options = @('light', '12h', 'scale=1.5', 'screen=960x540'); Views = $subset},
        @{Name = 'contrast'; Options = @('contrast', 'scale=2', 'screen=683x384'); Views = $subset},
        @{Name = 'scroll'; Options = @('scroll=1000', 'screen=683x384'); Views = @('settings-extras', 'mode', 'mode-audio', 'mode-volume', 'mode-stream', 'mode-work', 'smart-dock', 'themes', 'sound-guide', 'activities=full')}
    )
    foreach ($size in '683x384', '768x432', '960x540') {
        $cases += @{Name = "settings-$size"; Options = @("screen=$size"); Views = @(
            'settings-general', 'settings-look', 'settings-bar', 'settings-islands', 'settings-apps', 'settings-home',
            'settings-quick', 'settings-search', 'settings-alerts', 'settings-keys', 'settings-ai', 'settings-feeds',
            'settings-privacy', 'settings-about'
        )}
    }
    $presets = @('Liquid Glass', 'Soft Clay', 'Aurora', 'Obsidian', 'Cyberpunk', 'Paper', 'Bubble', 'Frutiger Aero', 'Pixel', 'Zen',
                 'Wallpaper', 'Neon', 'Night', 'Sunset', 'Forest', 'Dracula', 'Nord', 'Catppuccin', 'Daylight', 'Rose')
    foreach ($preset in $presets) {
        $cases += @{Name = "theme-$preset"; Options = @('screen=1366x768', "preset=$preset", 'seconds=1.5'); Views = @('home', 'bar', 'activities=full')}
    }
    # Deterministic editor poses: rest and Win+L share the editor, but have separate options.
    # Keep these in the extended pass so the existing smoke-test views stay unchanged.
    $restLockPoses = @(
        @{View = 'rest'; Scroll = 0}, @{View = 'rest-portrait'; Scroll = 0}, @{View = 'rest-ultrawide'; Scroll = 0},
        @{View = 'rest-three'; Scroll = 78}, @{View = 'rest-four'; Scroll = 1000},
        @{View = 'rest-week'; Scroll = 624}, @{View = 'rest-screen'; Scroll = 195},
        @{View = 'lock'; Scroll = 1000}, @{View = 'lock-portrait'; Scroll = 0},
        @{View = 'lock-ultrawide'; Scroll = 0}, @{View = 'lock-three'; Scroll = 1000},
        @{View = 'lock-four'; Scroll = 117}
    )
    foreach ($size in '683x384', '1366x768') {
        foreach ($pose in $restLockPoses) {
            $cases += @{
                Name = "editor-$($pose.View)-$size"
                Options = @("screen=$size", "scroll=$($pose.Scroll)")
                Views = @("walls=$($pose.View)")
            }
        }
    }
}
function Invoke-OpalineRender($View, $File, $Language, $Options) {
    # Windows PowerShell wraps native stderr in ErrorRecord when using 2>&1.
    $ErrorActionPreference = 'Continue'
    $messages = @(& $Exe --render $View $File $Language @Options 2>&1 | ForEach-Object { $_.ToString() })
    $code = $LASTEXITCODE
    $ErrorActionPreference = 'Stop'
    $width = $height = 0
    try {
        $picture = [System.Drawing.Image]::FromFile($File)
        try {
            $width = $picture.Width
            $height = $picture.Height
        } finally { $picture.Dispose() }
    } catch { $messages += $_.Exception.Message }
    # One deliberately long clipboard item is ellipsized in its single-line history row.
    $unexpected = @($messages | Where-Object {
        $View -notin 'clips', 'clips-picture' -or $_ -notlike 'does not fit: The harbour office opens at eight.*'
    })
    [PSCustomObject]@{
        View = $View; Language = $Language; Options = $Options -join ' '; Width = $width; Height = $height
        ExitCode = $code; Messages = $messages -join ' | '
        Passed = ($code -eq 0 -and $width -gt 0 -and $height -gt 0 -and $unexpected.Count -eq 0)
    }
}
$results = foreach ($case in $cases) {
    foreach ($lang in 'fr', 'en') {
        $folder = (New-Item -ItemType Directory -Path (Join-Path $root "$($case.Name)-$lang")).FullName
        foreach ($view in $case.Views) {
            Invoke-OpalineRender $view (Join-Path $folder "$view.png") $lang $case.Options
        }
    }
}
$results | Export-Csv (Join-Path $root 'results.csv') -Encoding UTF8 -NoTypeInformation
$issues = @($results | Where-Object { -not $_.Passed })
"$($results.Count) renders, $($issues.Count) unexpected results"
if ($issues.Count) {
    $issues | Select-Object -First 10 | Format-Table View, Language, Options, ExitCode, Messages -Wrap
    throw "Check results.csv in $root"
}
