//! Where a tooltip goes: centred on the thing it describes, on the side
//! away from the screen edge the dock sits at, and always fully on screen.

use crate::geometry::Rect;

/// Place a tooltip of `size` for `anchor` (screen pixels). `above` puts it
/// above the anchor (dock at the bottom), else below. `gap` is the space
/// between the two. The result never leaves `screen`.
pub fn place(anchor: Rect, size: (i32, i32), screen: Rect, above: bool, gap: i32) -> Rect {
    let (w, h) = size;
    let x = anchor.x + anchor.w / 2 - w / 2;
    let y = if above {
        anchor.y - gap - h
    } else {
        anchor.bottom() + gap
    };
    let x = x.min(screen.right() - w).max(screen.x);
    let y = y.min(screen.bottom() - h).max(screen.y);
    Rect::new(x, y, w, h)
}

/// A tooltip's text from what an app gave: trimmed, blank lines dropped,
/// and the program's name when the app gave nothing.
pub fn app_text(tip: &str, program: &str) -> String {
    let lines: Vec<&str> = tip.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        program.to_owned()
    } else {
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    #[test]
    fn centred_above_the_dock_icon() {
        let icon = Rect::new(1800, 1040, 32, 32);
        let r = place(icon, (120, 28), SCREEN, true, 8);
        assert_eq!(r, Rect::new(1756, 1040 - 8 - 28, 120, 28));
    }

    #[test]
    fn kept_on_screen_at_the_edges() {
        let corner = Rect::new(1900, 1050, 20, 20);
        let r = place(corner, (300, 40), SCREEN, true, 8);
        assert_eq!(r.right(), 1920);
        let top = Rect::new(0, 0, 20, 20);
        let r = place(top, (300, 40), SCREEN, true, 8);
        assert_eq!((r.x, r.y), (0, 0));
        // Dock at the top: below the icon.
        let r = place(Rect::new(500, 0, 32, 32), (100, 20), SCREEN, false, 8);
        assert_eq!(r.y, 40);
    }

    #[test]
    fn app_text_is_cleaned_or_falls_back() {
        assert_eq!(app_text("  Discord  ", "Discord.exe"), "Discord");
        assert_eq!(app_text("Steam\n\n  Online ", "steam"), "Steam\nOnline");
        assert_eq!(app_text("   ", "Cryptomator"), "Cryptomator");
    }
}
