# Is Blink safe?

Blink is open: you can read all of its code here. This page says what we checked, what we did not, and what the app does on your PC.

## Why Windows may warn you

"Windows protected your PC" means Windows has not seen this file often enough yet and nobody has signed it. It does not mean a virus was found. A certificate costs money every year, and [Microsoft says](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation) that even signed new apps get the warning until enough people have used them.

Windows Defender on Windows 11 found nothing in our installer or app on 27 December 2026.

## What we checked in enquadre before building on it

Version 0.1.21, commit `80570383`, on 27 December 2026.

| Check | Result |
|---|---|
| Install and build scripts | They pack fonts and icons. The installer needs no admin rights |
| Internet use | An update check, which Blink has switched off, and an optional download for reading words (PaddleOCR), only if you choose it in Settings |
| Running commands | Only the "After capture" command that you type in Settings yourself |
| Spying signs | No password, cookie or wallet access, and no hidden code found |
| Four changed libraries in `vendor/` | Compared with the official copies. The added lines hold no new network or program-launch code |
| 821 other libraries | All from the official Rust registry. No known malware |

Not checked: every line of all 821 libraries.

## What Blink does on your PC

- **Keyboard:** while Blink runs, it listens for Win+Shift+S and Print Screen so they open Blink. It keeps and sends no keys. Closing Blink gives the keys back.
- **Pasting:** only when you click the small picture. Blink then presses Ctrl+V (Shift+Insert in some terminals) in the window you were using. It never presses Enter.
- **Clipboard:** a screenshot is copied when you let go. While a terminal is in front, the file path is put beside the picture, and taken away when you leave the terminal.
- **Long page:** Blink turns the mouse wheel over the part you picked. Esc stops it.
- **Record:** Blink films only the part you pick, after you press Record, until you press Stop. No sound. The video stays in Pictures.
- **Copy words:** Windows reads the words on your PC. Nothing is sent.
- **Files:** screenshots are kept in Pictures, in the Blink folder.
- **Start-up:** Blink starts with Windows. You can switch that off in the first window or in Settings.

Found something wrong? [Tell us](https://github.com/basithladdu/blink/issues).
