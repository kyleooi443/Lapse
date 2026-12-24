<p align="center">
  <img src="brand/logo/readme-header.svg" width="880" alt="Lapse">
</p>

<p align="center">
  <b>Keep what matters. Let the rest go.</b><br>
  Lapse asks how long you need each download, then moves it to the Trash or Recycle Bin on time.
</p>

<p align="center">
  <img src="brand/popup.png" width="540" alt="The Lapse popup asks how long to keep mountain-sunset.jpg. The choices are 1 day, 7 days, 30 days, Never expire and Not now.">
</p>

## How it works

1. Download a file as usual. No browser extension is needed.
2. Lapse asks how long to keep it: 1 day, 7 days, 30 days or forever.
3. When the time is up, the file moves to the Trash. You can restore it until you empty the Trash.

You can change your mind at any time in the Lapse window. It also lets you pick 90 days or your own date.

## What keeps your files safe

- Lapse never deletes a file for good. It only moves files to the Trash or Recycle Bin.
- If a file changed after you chose, or its time passed while the computer was off, Lapse asks you first.
- Files that were in Downloads before you turned Lapse on stay where they are, unless you schedule them.
- There is no account, and your files and their names stay on your computer.

## Get Lapse

Lapse is an early test version and is not signed, so your system may warn you when you open it.

### Mac

You need a Mac with Apple silicon, macOS 14 or later, [Node.js](https://nodejs.org) 24 and [Rust](https://rustup.rs). So far, Lapse has only been tried on macOS 27.

In the Lapse folder, run:

```bash
npm --prefix apps/desktop ci
```

```bash
sh scripts/build-mac.sh
```

Open `target/Lapse.app` and choose **Watch Downloads**. macOS then starts Lapse only for a new file or a deadline.

### Windows

1. Sign in to GitHub, open the newest successful [Windows build](https://github.com/kyleooi443/Lapse/actions/workflows/windows.yml) and download **Lapse-Windows**.
2. Extract the whole zip to a folder that you keep.
3. Open `Lapse.exe`. If Windows warns you, choose **More info**, then **Run anyway**.
4. Choose **Watch Downloads**.

On Windows, a small program, `lapse-agent.exe`, keeps waiting in the background and starts when you sign in.

To move, update or remove Lapse on Windows, first choose **Stop watching** in Settings and close the window.

## What it can't do yet

- It watches only your Downloads folder.
- The Mac app does not run on Intel Macs.
- On Windows, it does not ask about files that you move into Downloads from the same drive.

## Work on Lapse

| Folder | What is in it |
|---|---|
| `crates/lapse-core` | The rules for deadlines and file states |
| `crates/lapse-storage` | The database on your computer |
| `crates/lapse-platform` | File checks, the Trash and the Recycle Bin |
| `crates/lapse-popup` | The popup that asks |
| `crates/lapse-agent` | The part that the system starts |
| `apps/desktop` | The window, built with Tauri and React |
| `landing` | The landing page |
| `brand` | The logo, icons, colors and [how to use them](brand/README.md) |

Run the tests:

```bash
cargo test --workspace
```

```bash
npm --prefix apps/desktop test
```

[Lapse.md](Lapse.md) is the full plan. It also describes features that do not exist yet.

## License

[MIT](LICENSE)
