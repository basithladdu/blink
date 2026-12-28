# Microsoft Store: what to paste where

Checked against Microsoft's Store policies and listing pages on 28 December 2026.

## Before the package is made

1. In Partner Center, create a new app (MSIX) and reserve the name **Blink**. If it is taken, reserve **Blink by WEDEVIT**. The Store wants a name nobody else has, without words like "best" or "free".
2. Open Product identity and copy two lines: `Package/Identity/Name` and `Package/Identity/Publisher`.
3. Make the final package with them, on a Windows machine with the Windows SDK:
   `pack.ps1 -Exe Blink.exe -Version 0.5.0 -Out Blink-Store.msix -Name "..." -Publisher "CN=..." -Title "Blink"`

Upload it as it is. Microsoft signs it. The Store does not accept a version that starts with 0, so Blink 0.5.0 is 1.5.0.0 there.

## Pricing and availability

Free. All markets. Shown in the Store.

## Properties

- Category: Productivity
- Does it access, collect or transmit personal information? **Yes** (a screenshot can show some, and it stays on the PC)
- Privacy policy: https://blink.wedevit.in/privacy
- Website: https://blink.wedevit.in
- Support contact: workwithdevit@gmail.com
- Hardware: keyboard and mouse
- No purchases and no donation button in the app. "Built on enquadre, by Microck" in the menu opens the original project in the browser.

## Age ratings

Answer no to every question about violence, fear, sex, drugs, gambling, bad language, chat between users, sharing location and buying digital goods. The app is a utility.

## Description

Blink takes a screenshot, copies it, and gets it into the app you are working in.

Press your shortcut and the screen freezes. Drag a box, or click a window. The moment you let go, the screenshot is copied and saved. A small picture appears in the corner: click it to paste into the app you were using, or drag it into a chat, an email or a document.

What you can take:
• A part of the screen, a window, a freehand shape, one screen or all screens
• The same area again, or a picture after three seconds
• A whole web page, scrolled for you
• A long page in any app
• Several screenshots in one go, then drag them all together
• A recording of a part of the screen, a window or a full screen, as an MP4 video or a GIF, without sound

What you can do with it:
• Draw arrows, boxes, circles, lines, steps and text, highlight, blur and crop
• Cover emails, phone numbers, card numbers, passwords and secret keys with one click. Please check the picture before you share it, because it can miss some
• Copy the words in a picture, or the link in a QR code
• Make a picture fit a file limit, such as 50 KB, or an exact size
• Put screenshots into one PDF, a Word file with numbered steps, or an Excel file
• Copy a table from a picture into Excel, or add up its numbers. Blink marks a number it is not sure of with a ?
• Write the date on a picture, or "Only for my bank loan" across an ID
• Pin a screenshot on top of your other windows
• Find every screenshot and recording again in the gallery

You choose the keys. If you want Win + Shift + S and Print Screen to open Blink, switch that on in Blink. It is off until you do, and those keys go back to Windows when you switch it off, close Blink or uninstall it.

Blink has no account, no ads and no tracking, and it sends nothing to us unless you ask for a date that others can check. Then it sends the picture's fingerprint, never the picture. Your screenshots stay in your Pictures folder.

Blink is open source under the AGPL-3.0 licence. It is built on enquadre by Microck, and most of the app code is theirs.

To remove Blink, open Windows Settings, then Apps, then Installed apps, and uninstall it. Your screenshots stay.

## Short description

Freeze the screen, drag a box, and the screenshot is ready to paste. Mark it up, cover private details, copy its words, pin it, or record the screen as a video or GIF. Free, with no account and no tracking.

## Product features

- Take an area, a window, a freehand shape, a full screen or a long page
- Take several screenshots and drag them out together
- Click the small picture to paste, or drag it into any app
- Record the screen as an MP4 video or a GIF, without sound
- Draw, highlight, blur, crop and number the steps
- Cover emails, numbers, passwords and secret keys in one click
- Copy the words or the QR code in a picture
- Pin a screenshot on top of other windows
- Find everything again in the gallery
- Choose your own keys

## Search terms (seven at most, no names of other products)

screenshot, screen capture, screen recorder, GIF recorder, annotate, copy text from image, QR code

## Copyright and licence

- Copyright: © 2026 WEDEVIT PRIVATE LIMITED. Built on enquadre, © Microck and contributors.
- Additional licence terms: Blink is free software under the GNU Affero General Public License, version 3. You may use, study, share and change it under that licence. The full licence is inside the app's folder and at https://www.gnu.org/licenses/agpl-3.0.html. The source code is at https://github.com/basithladdu/blink. This licence applies instead of the Standard Application License Terms.

## Why the app needs runFullTrust

Blink is a Win32 desktop app written in Rust. It needs full trust to do what a screenshot tool does: read the pixels of the screen and of other windows when the user takes a screenshot or presses Record, show a frozen picture over all screens, register global shortcuts, stay near the clock, and paste a screenshot into the window the user was working in after they click its small picture. It does not need administrator rights, installs no driver or service, and sends nothing over the internet.

## Notes for certification

No account or server is needed.

1. Start Blink. A small window shows the shortcut and two switches. Press Done. Blink now sits near the clock.
2. Press Ctrl + Print Screen. The screen freezes. Drag a box and press Enter. The screenshot is copied and saved in Pictures, in the Blink folder.
3. A small picture shows in the corner. Click it to paste into the app you were using.
4. To record, press Ctrl + Print Screen, choose Record in the row at the top, drag a box, choose Video or GIF, and press Stop when done.
5. Right-click Blink near the clock for the gallery, settings and Quit.

"Use Win + Shift + S and Print Screen" and "Start at login" are both off until the user turns them on. The first uses a keyboard hook only while Blink runs. It changes no Windows setting. The second is a normal Windows startup task, also shown in Windows Settings.

"Add a date that others can check" sends the SHA-256 of the picture (64 characters, never the picture) to blink.wedevit.in, which signs it with the time. It asks first, and only runs when the person chooses it.

## Pictures

In order, 1920 x 1080 PNG, with a caption each.

1. `1-drag-a-box.png`: The screen freezes. Drag a box around the part you want.
2. `2-ready-to-paste.png`: The screenshot is already copied. Click the small picture to paste it, or drag it into any app.
3. `3-draw-on-it.png`: Draw arrows and boxes, write on it, or cover a part.
4. `4-hide-private-details.png`: Cover emails, phone numbers, passwords and keys in one click. Check the picture before you share it.
5. `5-gallery.png`: Find every screenshot and recording again in the gallery.
6. `6-record.png`: Record a part of the screen as a video or a GIF, without sound.
7. `7-tools.png`: Pick a window, a full screen, a long page, the words in a picture, or several boxes at once.

`tools/store-pictures.ps1` takes them again on a clean Windows machine, over made-up content.
