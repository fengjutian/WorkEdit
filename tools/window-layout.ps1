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
        StatusBarTop = Get-Number $Layout 'statusBarTop'
        StatusBarHeight = Get-Number $Layout 'statusBarHeight'
        BottomHeight = Get-Number $Layout 'bottomHeight'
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
