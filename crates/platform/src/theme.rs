//! The colors of the editor.
//!
//! They are the colors of the dark theme VS Code ships with ("Dark
//! Modern"). Every color here is the value of a theme token of VS Code, and
//! the token it comes from is written next to it. The values are read from
//! `vscode-main/src/vs/workbench/services/themes/common/workbenchThemeService.ts`
//! of the VS Code sources — the file that holds the themes VS Code ships
//! with. The menu tokens are defined in
//! `vscode-main/src/vs/platform/theme/common/colors/menuColors.ts`.
//!
//! The colors live here and not in the modules that draw them: a color that
//! is written in two places is a color that drifts apart in two places, and
//! the window is one thing.

use codeweaver_render::Color;

/// A theme token of VS Code, written the way VS Code writes it.
const fn hex(value: u32) -> Color {
    Color::rgb(
        ((value >> 16) & 0xFF) as f32 / 255.0,
        ((value >> 8) & 0xFF) as f32 / 255.0,
        (value & 0xFF) as f32 / 255.0,
    )
}

/// A theme token of VS Code that is not fully opaque.
const fn hexa(value: u32, alpha: f32) -> Color {
    Color {
        r: ((value >> 16) & 0xFF) as f32 / 255.0,
        g: ((value >> 8) & 0xFF) as f32 / 255.0,
        b: (value & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

/// The bar of the application menu. `titleBar.activeBackground`.
pub const TITLE_BAR_BACKGROUND: Color = hex(0x181818);
/// The name of a title of the bar. `titleBar.activeForeground`.
pub const TITLE_BAR_FOREGROUND: Color = hex(0xCCCCCC);
/// The line under the bar. `titleBar.border`.
pub const TITLE_BAR_BORDER: Color = hex(0x2B2B2B);
/// The color of the frame around the title of the menu that is open.
/// `focusBorder` — VS Code frames the open title the same way.
pub const FOCUS_BORDER: Color = hex(0x0078D4);

/// The ground of a menu that opens under a title. `menu.background`.
pub const MENU_BACKGROUND: Color = hex(0x1F1F1F);
/// The name of a thing of a menu. `menu.foreground`.
pub const MENU_FOREGROUND: Color = hex(0xCCCCCC);
/// The line around a menu. `menu.border`.
pub const MENU_BORDER: Color = hex(0x454545);
/// The thing of a menu that is picked. `menu.selectionBackground`.
pub const MENU_SELECTION_BACKGROUND: Color = hex(0x0078D4);
/// The name of the thing of a menu that is picked. `menu.selectionForeground`.
pub const MENU_SELECTION_FOREGROUND: Color = hex(0xFFFFFF);
/// The line between two things of a menu. `menu.separatorBackground`.
pub const MENU_SEPARATOR: Color = hex(0x454545);
/// The keys of a thing of a menu, written a little quieter than the name.
pub const MENU_KEY_FOREGROUND: Color = hexa(0xCCCCCC, 0.8);
/// A thing that cannot be used now. `disabledForeground` (`#CCCCCC80`).
pub const MENU_DISABLED_FOREGROUND: Color = hexa(0xCCCCCC, 0.5);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_the_color_vs_code_writes() {
        // #1F1F1F is the ground of a menu in VS Code.
        let color = hex(0x1F1F1F);
        assert_eq!((color.r * 255.0).round(), 31.0);
        assert_eq!((color.g * 255.0).round(), 31.0);
        assert_eq!((color.b * 255.0).round(), 31.0);
        assert_eq!(color.a, 1.0);
    }

    #[test]
    fn a_token_that_is_not_opaque_keeps_its_own_transparency() {
        let color = hexa(0xCCCCCC, 0.5);
        assert_eq!((color.r * 255.0).round(), 204.0);
        assert_eq!(color.a, 0.5);
    }
}
