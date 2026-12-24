# Lapse brand

![Preview of the logo, icons and palette](preview.png)

## The mark

A page whose turned corner is a quarter of a dial. The page is the file. The orange quarter is its time limit, and the gap between them sits like two clock hands at three o'clock. `logo-options.png` shows the numbered alternatives, and `previous/` holds the earlier mark.

**Do**

- Use `mark` or `lockup` on light backgrounds and the `on-dark` versions on dark ones. Use black or white when only one color is available.
- Leave clear space of at least one quarter of the mark's height on every side.
- Keep the mark at least 16 px tall and the lockup at least 24 px tall. Below 32 px, use the menu bar or tray files, which are drawn to the pixel grid.

**Don't**

- Recolor, rotate, stretch, outline or add shadows to the mark, or use `mark.svg` on dark (too little contrast).
- Close the gap, move the quarter or change its size: it is not a progress chart.
- Use the orange in the app window. It belongs to the icon; the window stays grey and white.
- Use the paused icon for anything except paused automation.

## App icons

- **macOS:** `Lapse.icon` is the Icon Composer source and gives the default, dark, clear and tinted looks. `Lapse.icns` is already shaped, for tools that need a plain icon file; it shows only the default look. It holds 64 px and up on purpose: macOS 27 puts 16 and 32 px images from an `.icns` on a grey plate, but scales the 64 px one cleanly. `icon-master` is a full square on purpose: the system rounds its corners.
- **Windows:** `Lapse.ico` holds 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px, each drawn to its own pixel grid. It has no tile, and its page is mid slate (`#717883`) because one file must show on both light and dark taskbars.
- **Menu bar:** `lapseTemplate` files are 18 pt template images. Load them as templates so macOS colors them.
- **Tray:** choose the file by taskbar theme. `dark-taskbar` files are white and `light-taskbar` files are near black.
- Pair the paused icon with the tooltip or menu text "Automatic expiration is paused."

## Color

`tokens.css` holds the light and dark values. The two `--lapse-mark` values are for the logo only. Accent is for the primary action, links and focus. Amber means expiring soon, and red means the user must look at something. Always pair amber and red with words. Follow the system's high-contrast colors when they are on.

Measured WCAG contrast. Text needs 4.5 and control borders need 3.

| Pair | Light | Dark |
|---|---|---|
| Text on background | 15.42 | 14.82 |
| Muted text on background | 6.16 | 7.95 |
| Accent on background | 5.55 | 8.50 |
| Button label on accent | 5.93 | 7.92 |
| Accent on soft accent | 5.01 | 5.99 |
| Expiring soon on its soft fill | 5.46 | 6.87 |
| Review on its soft fill | 5.73 | 6.42 |
| Control border on background | 3.74 | 4.78 |
| Control border on surface | 4.00 | 4.23 |

`--lapse-divider` is decoration and must not be the only edge of a control.

## Type

The app uses the system font: San Francisco on macOS, Segoe UI on Windows. The wordmark is Lexend Deca Medium (SIL Open Font License 1.1, © 2019 The Lexend Project Authors), converted to outlines. Do not set other text in it.

## Voice

Calm, short and exact. Say what happened, where the file is and what the user can do. Never joke about losing files, and never say "deleted" when the file went to Trash.

| Moment | Say | Avoid |
|---|---|---|
| First run | Keep what matters. Let the rest go. | Supercharge your cleanup! |
| New download | How long do you need this file? | New file detected. |
| Scheduled | Scheduled to move to Trash on Jan 23, 10:00 AM. | Timer set. |
| Reminder | This file expires tomorrow. Keep it longer? | Last chance! |
| Moved | Moved to Trash. | Deleted. You freed 2 GB! |
| File changed | This file changed. Review it before removal. | Error: identity mismatch. |
| Trash failed | Couldn't move this file to Trash. It's still in Downloads. | Something went wrong. |

On Windows, write "Recycle Bin" instead of "Trash".

## Files

| Path | Contents |
|---|---|
| `logo/` | `mark` and `lockup` as SVG in color, `on-dark`, `black` and `white`; color PNGs |
| `app-icon/` | `icon-master` (SVG and 1024 px PNG), `Lapse.icon`, `Lapse.icns`, `Lapse.ico` |
| `menu-bar/` | `lapseTemplate` and `lapsePausedTemplate` as SVG, 1x and 2x PNG |
| `tray/` | `active` and `paused` for light and dark taskbars, as ICO and SVG |
| `tokens.css` | Color and font variables |
| `preview.png` | Everything on one sheet |
| `logo-options.png` | The six ideas that were compared, numbered |
| `previous/` | Copy of the brand files before this icon |

## Name

"Lapse" is already used by other software, including a well-known photo app. This was a quick search on December 24, 2026, not legal clearance. Get a trademark check before launch.

- [Lapse - Disposable Camera](https://apps.apple.com/us/app/id1636699256), iPhone social photo app by Lapse Ltd, which has [US trademark filings](https://trademark.justia.com/owners/lapse-ltd-4957800)
- [LAPSE word mark](https://trademarks.justia.com/884/44/lapse-88444976.html), registered in the US for mobile game software
- [Lapse](https://www.producthunt.com/products/lapse-2), time-lapse screen recorder for macOS and Windows
- [Lapse It](https://apps.apple.com/us/app/lapse-it/id1483205435), time-lapse editor on the Mac App Store
- [Lapse: Never miss what matters](https://apps.apple.com/app/id6761615657), iPhone app for recurring tasks
- [Hack Club Lapse](https://github.com/hackclub/lapse), time tracking through time-lapses
