# The places of the parts of the window, as the editor says them.
#
# The editor writes its own layout into a file when the environment names one
# (`CODEWEAVER_LAYOUT_FILE`). The checks read that file instead of counting
# the pixels of the window by hand.
#
# Why: a number that is written down twice goes wrong. The menu bar is thirty
# pixels tall in the editor and was nothing at all in the checks, and a third
# of the window-level checks failed for that reason alone - not because the
# editor was wrong. The numbers are written down once now, in the editor, and
# the checks read them.
#
# The script is written without a byte order mark on purpose: it has no
# Chinese in it, and a script with Chinese in it has to have one, or Windows
# PowerShell reads it as something else.

# The file the layout is written into. The file that is there is the one of
# the run before, and it is thrown away: the layout of this run is the one
# that counts.
function New-LayoutFile([string]$Path) {
    if (Test-Path $Path) {
        Remove-Item -Force $Path -ErrorAction SilentlyContinue
    }
    return $Path
}

# Waits for the editor to write its layout, and reads it.
function Get-WindowLayout([string]$Path) {
    for ($attempt = 0; $attempt -lt 60; $attempt++) {
        if (Test-Path $Path) {
            try {
                $layout = Get-Content -Path $Path -Raw -Encoding UTF8 | ConvertFrom-Json
                if ($layout -and $layout.textTop -ne $null) {
                    return $layout
                }
            } catch {
                # The file is half written: it is read again in a moment.
            }
        }
        Start-Sleep -Milliseconds 250
    }
    throw "the editor did not write its layout into $Path"
}

# The layout of the window as it is now.
#
# The editor writes the layout when the window changes, and a check resizes
# the window before it looks at it. The layout that is on the disk may be
# the one of the window as it was before the resize, so the layout that
# belongs to a window of the given height is the one that is looked for.
function Get-LayoutOf([string]$Path, [double]$clientHeight, [double]$tolerance = 2.0) {
    for ($attempt = 0; $attempt -lt 40; $attempt++) {
        $layout = Get-WindowLayout $Path
        $height = [double]$layout.clientHeight
        if ([Math]::Abs($height - $clientHeight) -le $tolerance) {
            return $layout
        }
        Write-Host "the layout on the disk is of a window that is $height tall, and the window is $clientHeight tall"
        Start-Sleep -Milliseconds 250
    }
    throw "the editor did not write a layout for a window that is $clientHeight tall"
}

# One number of the layout.
#
# A number that is not on the disk is a number the check cannot measure
# with: the editor on the disk is older than the checks, and the check says
# so instead of measuring with a zero and saying something that is not true.
function Get-Number($Layout, [string]$name) {
    $value = $Layout.$name
    if ($null -eq $value) {
        throw "the layout on the disk does not say what the $name is; the editor is older than the checks"
    }
    return [double]$value
}

# The places the checks measure, in the pixels of the window.
function Get-Places($Layout) {
    $places = @{
        ClientWidth = Get-Number $Layout 'clientWidth'
        ClientHeight = Get-Number $Layout 'clientHeight'
        MenuBarHeight = Get-Number $Layout 'menuBarHeight'
        TabBarTop = Get-Number $Layout 'tabBarTop'
        TabBarHeight = Get-Number $Layout 'tabBarHeight'
        BreadcrumbsHeight = Get-Number $Layout 'breadcrumbsHeight'
        TextTop = Get-Number $Layout 'textTop'
        TextLeft = Get-Number $Layout 'textLeft'
        GutterLeft = 0.0
        GutterTop = 0.0
        GutterWidth = Get-Number $Layout 'gutterWidth'
        BodyWidth = 0.0
        StatusBarTop = Get-Number $Layout 'statusBarTop'
        StatusBarHeight = Get-Number $Layout 'statusBarHeight'
        BottomHeight = Get-Number $Layout 'bottomHeight'
        BottomLeft = Get-Number $Layout.bottomPanel 'x'
        BottomTop = Get-Number $Layout.bottomPanel 'y'
        BottomWidth = Get-Number $Layout.bottomPanel 'width'
        SidebarLeft = Get-Number $Layout.sidebar 'x'
        SidebarTop = Get-Number $Layout.sidebar 'y'
        SidebarWidth = Get-Number $Layout 'sidebarWidth'
        SidebarTitleHeight = Get-Number $Layout 'sidebarTitleHeight'
        SidebarRowHeight = Get-Number $Layout 'sidebarRowHeight'
        LineHeight = Get-Number $Layout 'lineHeight'
        ActivityBarWidth = Get-Number $Layout 'activityBarWidth'
        ActivityTop = Get-Number $Layout.activityBar 'y'
        ActivityItemHeight = Get-Number $Layout 'activityItemHeight'
        AgentPanelLeft = Get-Number $Layout.agentPanel 'x'
        AgentPanelTop = Get-Number $Layout.agentPanel 'y'
        AgentPanelWidth = Get-Number $Layout.agentPanel 'width'
        AgentPanelHeight = Get-Number $Layout.agentPanel 'height'
        Gap = Get-Number $Layout 'gap'
        BreadcrumbsPadding = Get-Number $Layout 'breadcrumbsPadding'
        MinimapLeft = 0.0
        MinimapTop = 0.0
        MinimapWidth = 0.0
        MinimapHeight = 0.0
    }
    if ($Layout.columns -and @($Layout.columns).Count -gt 0) {
        $first = @($Layout.columns)[0]
        $places.GutterLeft = Get-Number $first.gutter 'x'
        $places.GutterTop = Get-Number $first.gutter 'y'
        # The width of the text itself. The width of the window is not the
        # width of the text: the map of the document stands on the right of
        # it, and a check that measures past the text measures the map.
        if ($first.body -and $first.body.width -ne $null) {
            $places.BodyWidth = [double]$first.body.width
        }
    }
    if ($Layout.minimap) {
        $places.MinimapLeft = Get-Number $Layout.minimap 'x'
        $places.MinimapTop = Get-Number $Layout.minimap 'y'
        $places.MinimapWidth = Get-Number $Layout.minimap 'width'
        $places.MinimapHeight = Get-Number $Layout.minimap 'height'
    }
    return $places
}

# The places of every column of the window, in the pixels of the window.
#
# A window that is split has a column of its own for every part: its own strip
# of tabs, its own row that says where the file is, its own line numbers, its
# own text. A check that clicks in the text of the second column has to know
# where that column is, and it must not work it out from the first one.
function Get-Columns($Layout) {
    $columns = @()
    foreach ($column in @($Layout.columns)) {
        $columns += [pscustomobject]@{
            index = $columns.Count
            column = $column.column
            tabBar = $column.tabBar
            breadcrumbs = $column.breadcrumbs
            gutter = $column.gutter
            body = $column.body
            minimap = $column.minimap
        }
    }
    return $columns
}


# The size of the window of a check.
#
# A check wants a window that is big enough for everything it looks at, but
# a window that hangs over the edge of the screen cannot be clicked on the
# part that hangs over: the runner of the CI has a screen of 1024 by 768 and
# the window was 1201 by 751 at the point (40, 40), so the map of the
# document on the right of the text and the bar at the bottom of the window
# were off the screen. A click on them landed somewhere else, and the check
# said that the editor was wrong. The window is made as big as the screen
# allows.
function Get-CheckWindow([int]$width, [int]$height) {
    $margin = 40
    $screen = Get-ScreenSize
    if ($screen) {
        $widest = $screen.Width - (2 * $margin)
        $highest = $screen.Height - (2 * $margin)
        if ($width -gt $widest) { $width = $widest }
        if ($height -gt $highest) { $height = $highest }
    }
    # A window that is too small for the editor is no good either.
    if ($width -lt 700) { $width = 700 }
    if ($height -lt 500) { $height = 500 }
    return @{ X = $margin; Y = $margin; Width = $width; Height = $height }
}

# The size of the screen of this machine.
#
# The screen is asked of Windows itself, so the number is the number of the
# machine the check runs on, and not a number that was written down once.
function Get-ScreenSize {
    if (-not ('CheckScreen' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class CheckScreen {
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
}
'@
    }
    $width = [CheckScreen]::GetSystemMetrics(0)
    $height = [CheckScreen]::GetSystemMetrics(1)
    if ($width -le 0 -or $height -le 0) { return $null }
    return @{ Width = $width; Height = $height }
}

# Puts the window of a check where the check can reach all of it.
#
# The window is put on top of the others, so that the click of the check
# lands on the editor and not on the window that was there before.
function Set-CheckWindow([IntPtr]$handle, [int]$width = 1201, [int]$height = 751) {
    $place = Get-CheckWindow $width $height
    $topmost = [IntPtr](-1)
    $show = 0x0040
    [Win32]::SetWindowPos($handle, $topmost, $place.X, $place.Y, $place.Width, $place.Height, $show) | Out-Null
}
