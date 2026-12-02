"""Connects the theme to the drawing code of lib.rs.

The file is CRLF and has no BOM, so every pattern carries the line ending
explicitly and the file is written back with `newline=""`.
"""

import io
import sys

PATH = r"D:\github\DocuFlowAI\editor\crates\platform\src\lib.rs"

with io.open(PATH, "r", encoding="utf-8", newline="") as handle:
    text = handle.read()

NL = "\r\n"


def lines(*parts):
    return NL.join(parts)


EDITS = []


def edit(old, new, note):
    EDITS.append((old, new, note))


# 1. The application holds the theme that is in force.
edit(
    lines(
        "    /// The last save or load error, shown in the status line.",
        "    status: Option<String>,",
    ),
    lines(
        "    /// The last save or load error, shown in the status line.",
        "    status: Option<String>,",
        "    /// The theme the window is drawn with.",
        "    ///",
        "    /// The colors of the window come from it: a theme says what every",
        "    /// part of the window looks like, so that the look of the editor",
        "    /// can be changed without touching the code.",
        "    theme: theme::Theme,",
    ),
    "NativeApplication.theme field",
)

# 2. The theme that is in force when the editor starts.
edit(
    lines(
        "            commands,",
        "            palette: None,",
    ),
    lines(
        "            commands,",
        "            theme: theme::builtin::registry().default_theme().clone(),",
        "            palette: None,",
    ),
    "NativeApplication::new initializes the theme",
)

# 3. The chrome carries the colors of the theme.
edit(
    lines(
        "struct Chrome<'a> {",
        "    replace_review: Option<&'a ReplaceReview>,",
    ),
    lines(
        "struct Chrome<'a> {",
        "    /// The colors of the window, from the theme that is in force.",
        "    theme: &'a theme::Palette,",
        "    replace_review: Option<&'a ReplaceReview>,",
    ),
    "Chrome.theme field",
)

# 4. The chrome is given the theme of the application.
edit(
    lines(
        "                    Chrome {",
        "                        replace_review: self.replace_review.as_ref(),",
    ),
    lines(
        "                    Chrome {",
        "                        theme: &self.theme.palette,",
        "                        replace_review: self.replace_review.as_ref(),",
    ),
    "Chrome is built with the palette of the application",
)

# 5. The scene is drawn with the colors of the theme.
edit(
    lines(
        "    let viewport = Rect::new(0.0, 0.0, size.width, size.height);",
        "    let mut scene = FrameScene::default();",
    ),
    lines(
        "    let viewport = Rect::new(0.0, 0.0, size.width, size.height);",
        "    let mut scene = FrameScene::default();",
        "",
        "    // The colors of the window come from the theme that is in force:",
        "    // every part of the window is drawn with them.",
        "    let theme = chrome.theme;",
    ),
    "build_scene takes the palette of the chrome",
)

# 6. The chrome of a column is drawn with the theme.
edit(
    lines(
        "    crumbs: &[breadcrumbs::Crumb],",
        "    ui_measurer: &mut RendererMeasurer,",
        ") {",
        "    let strip = shell::TabStrip::layout(tabs, active, layout.tab_bar, ui_measurer);",
    ),
    lines(
        "    crumbs: &[breadcrumbs::Crumb],",
        "    ui_measurer: &mut RendererMeasurer,",
        "    theme: &theme::Palette,",
        ") {",
        "    let strip = shell::TabStrip::layout(tabs, active, layout.tab_bar, ui_measurer);",
    ),
    "push_the_chrome_of_a_column takes the palette",
)

edit(
    "    breadcrumbs::draw(scene, viewport, layout.breadcrumbs, &pieces);",
    "    breadcrumbs::draw(scene, viewport, layout.breadcrumbs, &pieces, theme);",
    "breadcrumbs::draw is given the palette",
)

edit(
    lines(
        "                &pane.crumbs,",
        "                &mut ui_measurer,",
        "            );",
    ),
    lines(
        "                &pane.crumbs,",
        "                &mut ui_measurer,",
        "                theme,",
        "            );",
    ),
    "the chrome of a column is given the palette",
)

# 7. The text of a column is drawn with the theme.
edit(
    lines(
        "    breakpoints: &[BreakpointMark],",
        "    input: &TextInputState,",
        "    measurer: &mut RendererMeasurer,",
        ") {",
    ),
    lines(
        "    breakpoints: &[BreakpointMark],",
        "    input: &TextInputState,",
        "    measurer: &mut RendererMeasurer,",
        "    theme: &theme::Palette,",
        ") {",
    ),
    "push_the_text_of_a_column takes the palette",
)

edit(
    lines(
        "        view.zoom().gutter_font_size(),",
        "        view.zoom().line_height(),",
        "        measurer,",
        "    );",
    ),
    lines(
        "        view.zoom().gutter_font_size(),",
        "        view.zoom().line_height(),",
        "        measurer,",
        "        theme,",
        "    );",
    ),
    "gutter::draw is given the palette",
)

edit(
    "        minimap::draw(scene, viewport, minimap, map, first_line, visible_lines);",
    lines(
        "        minimap::draw(",
        "            scene,",
        "            viewport,",
        "            minimap,",
        "            map,",
        "            first_line,",
        "            visible_lines,",
        "            theme,",
        "        );",
    ),
    "minimap::draw is given the palette",
)

edit(
    lines(
        "                &column.breakpoints,",
        "                input,",
        "                &mut measurer,",
        "            );",
    ),
    lines(
        "                &column.breakpoints,",
        "                input,",
        "                &mut measurer,",
        "                theme,",
        "            );",
    ),
    "the text of a column is given the palette",
)

# 8. The panels that cover the window.
edit(
    "        command_palette::draw(&mut scene, viewport, palette, &mut ui_measurer);",
    "        command_palette::draw(&mut scene, viewport, palette, &mut ui_measurer, theme);",
    "command_palette::draw is given the palette",
)

edit(
    "        launch::draw(&mut scene, viewport, size, picker, &mut ui_measurer);",
    "        launch::draw(&mut scene, viewport, size, picker, &mut ui_measurer, theme);",
    "launch::draw is given the palette",
)

edit(
    "        search::draw_panel(&mut scene, viewport, size, panel, &mut ui_measurer);",
    "        search::draw_panel(&mut scene, viewport, size, panel, &mut ui_measurer, theme);",
    "search::draw_panel is given the palette",
)

# 9. The bars of the window.
edit(
    lines(
        "    menu_bar::draw(",
        "        &mut scene,",
        "        viewport,",
        "        layout.menu_bar,",
        "        chrome.app_menu.map(|menu| menu.index()),",
        "    );",
    ),
    lines(
        "    menu_bar::draw(",
        "        &mut scene,",
        "        viewport,",
        "        layout.menu_bar,",
        "        chrome.app_menu.map(|menu| menu.index()),",
        "        theme,",
        "    );",
    ),
    "menu_bar::draw is given the palette",
)

edit(
    "        activity_bar::draw(&mut scene, viewport, layout.activity_bar, &bar.items);",
    "        activity_bar::draw(&mut scene, viewport, layout.activity_bar, &bar.items, theme);",
    "activity_bar::draw is given the palette",
)

edit(
    "        activity_bar::draw_settings(&mut scene, viewport, layout.activity_bar);",
    "        activity_bar::draw_settings(&mut scene, viewport, layout.activity_bar, theme);",
    "activity_bar::draw_settings is given the palette",
)

edit(
    lines(
        "            chrome.sidebar_rows,",
        "            &mut ui_measurer,",
        "        );",
    ),
    lines(
        "            chrome.sidebar_rows,",
        "            &mut ui_measurer,",
        "            theme,",
        "        );",
    ),
    "sidebar::draw is given the palette",
)

edit(
    lines(
        "        layout.status_bar,",
        "        &chrome.status,",
        "        &mut ui_measurer,",
        "    );",
    ),
    lines(
        "        layout.status_bar,",
        "        &chrome.status,",
        "        &mut ui_measurer,",
        "        theme,",
        "    );",
    ),
    "status_bar::draw is given the palette",
)

# 10. The panels that float over the window.
edit(
    "        symbol_panel::draw_panel(&mut scene, viewport, size, body, panel, &mut ui_measurer);",
    lines(
        "        symbol_panel::draw_panel(",
        "            &mut scene,",
        "            viewport,",
        "            size,",
        "            body,",
        "            panel,",
        "            &mut ui_measurer,",
        "            theme,",
        "        );",
    ),
    "symbol_panel::draw_panel is given the palette",
)

edit(
    "        quick_open::draw(&mut scene, viewport, body, panel, &mut ui_measurer);",
    "        quick_open::draw(&mut scene, viewport, body, panel, &mut ui_measurer, theme);",
    "quick_open::draw is given the palette",
)

edit(
    "            BottomTab::Problems => sidebar::draw_rows(&mut scene, body, body, chrome.problems, &mut ui_measurer),",
    lines(
        "            BottomTab::Problems => {",
        "                sidebar::draw_rows(",
        "                    &mut scene,",
        "                    body,",
        "                    body,",
        "                    chrome.problems,",
        "                    &mut ui_measurer,",
        "                    theme,",
        "                )",
        "            }",
    ),
    "sidebar::draw_rows is given the palette",
)

edit(
    lines(
        "        menu_bar::draw_menu(",
        "            &mut scene,",
        "            viewport,",
        "            layout.menu_bar,",
        "            menu,",
        "            &mut ui_measurer,",
        "        );",
    ),
    lines(
        "        menu_bar::draw_menu(",
        "            &mut scene,",
        "            viewport,",
        "            layout.menu_bar,",
        "            menu,",
        "            &mut ui_measurer,",
        "            theme,",
        "        );",
    ),
    "menu_bar::draw_menu is given the palette",
)

for old, new, note in EDITS:
    found = text.count(old)
    if found != 1:
        sys.exit("the anchor of %r is there %d times" % (note, found))
    text = text.replace(old, new)

with io.open(PATH, "w", encoding="utf-8", newline="") as handle:
    handle.write(text)

print("%d edits written" % len(EDITS))
