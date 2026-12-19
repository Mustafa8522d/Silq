<#
.SYNOPSIS
  Stitches a raw Windows recording (left) and a Silq-exported video (right) into a
  synchronized side-by-side Before/After MP4 (60fps) and GitHub-ready <9.5 MB GIF.

.EXAMPLE
  .\scripts\make-before-after.ps1 `
    -RawPath "$env:LOCALAPPDATA\Silq\Projects\my-clip\raw.mp4" `
    -SilqPath "$env:USERPROFILE\Videos\Silq\my-clip.mp4" `
    -OutDir "docs\media"
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$RawPath,

    [Parameter(Mandatory = $true)]
    [string]$SilqPath,

    [Parameter(Mandatory = $false)]
    [string]$OutDir = "docs\media",

    [Parameter(Mandatory = $false)]
    [int]$Width = 1920,

    [Parameter(Mandatory = $false)]
    [int]$Height = 540,

    [Parameter(Mandatory = $false)]
    [int]$Fps = 60,

    [Parameter(Mandatory = $false)]
    [double]$MaxDurationSec = 0
)

$ErrorActionPreference = "Stop"

if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    throw "ffmpeg was not found on PATH. Install via: winget install Gyan.FFmpeg"
}

$resolvedRaw = (Resolve-Path $RawPath).Path
$resolvedSilq = (Resolve-Path $SilqPath).Path

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$resolvedOutDir = (Resolve-Path $OutDir).Path

# Ensure final width is divisible by 4 (so each half-pane is even for yuv420p) and height is even
$paneW = [int]([Math]::Floor($Width / 2))
if ($paneW % 2 -ne 0) { $paneW -= 1 }
$Width = $paneW * 2
if ($Height % 2 -ne 0) { $Height += 1 }
$dividerX = $paneW - 1

$mp4Out = Join-Path $resolvedOutDir "silq-before-after.mp4"
$gifOut = Join-Path $resolvedOutDir "silq-before-after.gif"
$paletteTmp = Join-Path $env:TEMP ("silq_ba_pal_" + [guid]::NewGuid().ToString("N") + ".png")

# Use Segoe UI Bold on Windows when available for clean corner pill labels
$fontSpec = ""
if (Test-Path "C:\Windows\Fonts\segoeuib.ttf") {
    $fontSpec = ":fontfile='C\:/Windows/Fonts/segoeuib.ttf'"
}

$filterGraph = @(
    # Left pane (RAW CAPTURE): even pane dimensions (e.g. 960x540 = exact 16:9) + top-left pill
    "[0:v]fps=$Fps,scale=${paneW}:${Height}:force_original_aspect_ratio=decrease:flags=lanczos,pad=${paneW}:${Height}:(ow-iw)/2:(oh-ih)/2:color=#050B18,setsar=1," +
        "drawbox=x=16:y=14:w=132:h=28:color=#0A1631@0.88:t=fill," +
        "drawbox=x=16:y=14:w=132:h=28:color=#D8E2F0@0.22:t=1," +
        "drawtext=text='RAW CAPTURE'${fontSpec}:fontsize=13:fontcolor=#B9BFCB:x=28:y=22[left]"
    # Right pane (SILQ): even pane dimensions + top-right pill
    "[1:v]fps=$Fps,scale=${paneW}:${Height}:force_original_aspect_ratio=decrease:flags=lanczos,pad=${paneW}:${Height}:(ow-iw)/2:(oh-ih)/2:color=#050B18,setsar=1," +
        "drawbox=x=w-92:y=14:w=76:h=28:color=#1B3A73@0.92:t=fill," +
        "drawbox=x=w-92:y=14:w=76:h=28:color=#D8E2F0@0.38:t=1," +
        "drawtext=text='SILQ'${fontSpec}:fontsize=13:fontcolor=#D8E2F0:x=w-68:y=22[right]"
    # Stack side-by-side stopping at shortest input, with crisp 2px vertical center divider
    "[left][right]hstack=inputs=2:shortest=1,drawbox=x=${dividerX}:y=0:w=2:h=ih:color=#1B3A73:t=fill[vout]"
) -join ";"

$mp4Args = @(
    "-y",
    "-hide_banner",
    "-loglevel", "warning",
    "-i", $resolvedRaw,
    "-i", $resolvedSilq
)
if ($MaxDurationSec -gt 0) {
    $mp4Args += @("-t", ("{0:F3}" -f $MaxDurationSec))
}
$mp4Args += @(
    "-filter_complex", $filterGraph,
    "-map", "[vout]",
    "-c:v", "libx264",
    "-preset", "slow",
    "-crf", "17",
    "-pix_fmt", "yuv420p",
    "-r", "$Fps",
    "-an",
    "-movflags", "+faststart",
    $mp4Out
)

Write-Host "Rendering side-by-side MP4 (${Width}x${Height} @ ${Fps}fps)..."
& ffmpeg @mp4Args
if ($LASTEXITCODE -ne 0) {
    throw "FFmpeg failed while rendering $mp4Out (exit code $LASTEXITCODE)"
}

$mp4Mb = [Math]::Round((Get-Item $mp4Out).Length / 1MB, 2)
Write-Host "Created MP4: $mp4Out ($mp4Mb MB)"

# Adaptive two-pass palettegen/paletteuse GIF budget ladder strictly < 9.5 MB for GitHub README
$targetBytes = [int64](9.5 * 1024 * 1024)
$rungs = @(
    @{ w = 1280; fps = 20; colors = 256 },
    @{ w = 1120; fps = 18; colors = 256 },
    @{ w = 960;  fps = 15; colors = 224 },
    @{ w = 840;  fps = 14; colors = 192 },
    @{ w = 720;  fps = 12; colors = 160 },
    @{ w = 640;  fps = 10; colors = 128 }
)

try {
    $chosenNote = ""
    foreach ($rung in $rungs) {
        $gw = [Math]::Min($Width, $rung.w)
        if ($gw % 2 -ne 0) { $gw -= 1 }
        $gfps = $rung.fps
        $gcol = $rung.colors

        $palFilter = "fps=${gfps},scale=${gw}:-1:flags=lanczos,palettegen=max_colors=${gcol}:stats_mode=diff"
        & ffmpeg -y -hide_banner -loglevel error -i $mp4Out -vf $palFilter $paletteTmp
        if ($LASTEXITCODE -ne 0) {
            throw "FFmpeg palettegen failed (exit code $LASTEXITCODE)"
        }

        $useFilter = "[0:v]fps=${gfps},scale=${gw}:-1:flags=lanczos[x];[x][1:v]paletteuse=dither=sierra2_4a:diff_mode=rectangle"
        & ffmpeg -y -hide_banner -loglevel error -i $mp4Out -i $paletteTmp -lavfi $useFilter -loop 0 $gifOut
        if ($LASTEXITCODE -ne 0) {
            throw "FFmpeg paletteuse failed (exit code $LASTEXITCODE)"
        }

        $gifBytes = (Get-Item $gifOut).Length
        $gifMb = [Math]::Round($gifBytes / 1MB, 2)
        $chosenNote = "${gw}px @ ${gfps}fps (${gcol} colors) -> ${gifMb} MB"
        Write-Host "  GIF attempt: $chosenNote"

        if ($gifBytes -le $targetBytes) {
            break
        }
    }

    Write-Host "Created GIF: $gifOut ($chosenNote)"
}
finally {
    if (Test-Path $paletteTmp) {
        Remove-Item -Force $paletteTmp -ErrorAction SilentlyContinue
    }
}
