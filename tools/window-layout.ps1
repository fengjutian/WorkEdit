# The places of the parts of the window, as the editor says them.
#
# The editor writes its own layout into a file when the environment names one
# (`CODEWEAVER_LAYOUT_FILE`). The checks read that file instead of counting
# the pixels of the window by hand.
#
# Why: a number that is written down twice goes wrong. The menu bar is thirty
# pixels tall in the editor and was nothing at all in the checks, and a third
# of the window-level checks failed for that reason alone — not because the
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

# The places the checks measure, in the pixels of the window.
function Get-Places($Layout) {
    $places = @{
        ClientWidth = [double]$Layout.clientWidth
        ClientHeight = [double]$Layout.clientHeight
        MenuBarHeight = [double]$Layout.menuBarHeight
        TabBarTop = [double]$Layout.tabBarTop
        TabBarHeight = [double]$Layout.tabBarHeight
        BreadcrumbsHeight = [double]$Layout.breadcrumbsHeight
        TextTop = [double]$Layout.textTop
        TextLeft = [double]$Layout.textLeft
        GutterLeft = 0.0
        GutterTop = 0.0
        GutterWidth = [double]$Layout.gutterWidth
        StatusBarTop = [double]$Layout.statusBarTop
        StatusBarHeight = [double]$Layout.statusBarHeight
        BottomHeight = [double]$Layout.bottomHeight
        SidebarLeft = [double]$Layout.sidebar.x
        SidebarWidth = [double]$Layout.sidebarWidth
        ActivityBarWidth = [double]$Layout.activityBarWidth
        MinimapLeft = 0.0
        MinimapTop = 0.0
        MinimapWidth = 0.0
        MinimapHeight = 0.0
    }
    if ($Layout.columns -and @($Layout.columns).Count -gt 0) {
        $first = @($Layout.columns)[0]
        $places.GutterLeft = [double]$first.gutter.x
        $places.GutterTop = [double]$first.gutter.y
    }
    if ($Layout.minimap) {
        $places.MinimapLeft = [double]$Layout.minimap.x
        $places.MinimapTop = [double]$Layout.minimap.y
        $places.MinimapWidth = [double]$Layout.minimap.width
        $places.MinimapHeight = [double]$Layout.minimap.height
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
