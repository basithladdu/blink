# Start here

A short handover for anyone, person or AI, who opens this code for the first time. Written 29 December 2026.

## What Blink is
Blink is a free screenshot app for Windows 10 and 11, 64-bit. Win + Shift + S opens Blink instead of the Snipping Tool. You drag a box, the picture is copied, and a small preview waits in the corner to be pasted, dragged or edited.

Blink is a fork of [enquadre](https://github.com/Microck/enquadre) by Microck, and most of the app code is theirs. Both are under the AGPL-3.0 licence. Microck does not run or check Blink.

- Website and download: https://blink.wedevit.in
- Guides, one for each use: https://blink.wedevit.in/uses
- Check a signed date: https://blink.wedevit.in/check
- Code: https://github.com/basithladdu/blink, branch `blink`

## Where things are
| Folder or file | What is in it |
|---|---|
| `src/win/` | The Windows app: capture screen, corner preview, gallery, recording, whole web page |
| `src/office.rs` | The More menu: file limits, PDF, Word, Excel, dates and so on |
| `landing/` | The website: plain files in `public/`, and `worker.js` for feature requests and signed dates |
| `packaging/windows/` | The installer and the Microsoft Store package |
| `docs/USES.md` | 25 problems people have with screenshots, with sources and marks |
| `docs/WHOLE-PAGE.md` | How the whole web page capture works, and what it cannot do |
| `BENCHMARKS.md` | Our own speed test, and how to run it |
| `website/`, `bench/` | From enquadre: its docs site and its speed records |

## What works in 0.7.0
Area, window, freehand, full screen, same area again, several at once, a timer, long pages and whole web pages. Copy words and QR codes. A pile of screenshots you can drag out together, a gallery grouped by time, pin, an editor, hiding private details, and recording as MP4 (with sound if switched on) or GIF. 16 of the 25 uses in `docs/USES.md` are built, and seven more were added in 0.7.0. See `CHANGELOG.md`.

## What is not done
- Nine of the 25 uses: a GIF small enough to attach, the right size in Outlook, old screenshots that clear themselves, search by the words in a picture, pictures not kept after one chat, a picture at each slide change, finding a word on the screen, a picture at every click, and a wide sheet in one picture.
- The app is not signed yet, so Windows may show a warning at install.
- Not tested: dragging into the WhatsApp and Outlook apps, and pasting a copied table into Excel itself.
- Hide private details can miss something, so check the picture before you share it.

## Build and test
```sh
cargo test --locked
cargo build --profile dist-windows --locked
makensis -DVERSION=0.7.0 -DARCH=x64 -DEXE=<Blink.exe> -DLICENSE=<LICENSE> -DICON=<blink.ico> -DSIDE=<setup.bmp> -DOUTPUT=<Blink-Setup.exe> packaging/windows/installer.nsi
```
`.github/workflows/windows.yml` installs Blink on a clean Windows machine, uses it, and removes it again. The icon and the picture for the installer are in `assets/logo/`, and every path must be a full one.

## Rules for changes
- Keep the licence, the notices and the credit to Microck.
- The app sends nothing out by itself. A date that others can check sends the picture's fingerprint, never the picture. Checking for updates (off until switched on) reads `latest.json` from our site: change its version at every release.
- Speed claims come from our own test, and say how it was done. Do not use enquadre's numbers as ours.
- Pictures for the site and the readme use made-up people and `example.com`.
