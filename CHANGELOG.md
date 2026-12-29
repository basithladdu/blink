# Changelog

Blink's own changes come first. Everything from 0.1.21 down is enquadre's changelog, by Microck.

## Blink

### 0.10.0, 29 December 2026

- Cut a recording shorter: after recording a video, press Cut and drag the two yellow ends. For a GIF, press More, then "Cut it shorter...". The part in between becomes a new file, with its sound, and the whole recording stays in the gallery.

### 0.9.0, 29 December 2026

- A picture of every slide: press Record, then "Every slide". Blink takes one picture each time a new slide stops moving.
- A picture at every click: press Record, then "Every click". A red ring shows where you clicked. More, then "Word file with numbered steps" makes a guide of them.
- A wide sheet in one picture: press Long page, hold Shift and click the sheet. Blink scrolls to the right by itself. Tried on a table in a Windows program, not in Excel itself.
- Find a word on the screen: press Ctrl + F on the capture screen and type it. Blink puts a yellow frame round every place.
- A pasted picture now says how big it was on your screen, so that Outlook and Word can show it at that size. Not tried in Outlook itself.

### 0.8.0, 29 December 2026

- Find a screenshot by the words in it: open the gallery and type. Blink reads the pictures on your PC the first time you look for something, and remembers the words so the next time is quick. Words need a Windows language with text recognition.
- Old screenshots can clear themselves. Switch it on in Settings, and gallery screenshots older than 30 days go to the Recycle Bin once a day. Recordings, documents and pictures you put there yourself stay. It is off until you switch it on.
- Paste a screenshot without keeping it: More, then "Paste it, and don't keep the file". The file goes to the Recycle Bin.
- Make a GIF small enough to attach: press More after recording it and choose under 2, 5, 10 or 25 MB.

### 0.7.1, 29 December 2026

- Blink’s puppy eyes no longer cry.

### 0.7.0, 29 December 2026

- Record with sound: what the PC plays, your microphone, or both. Both are off until you switch them on, on the bar before you record.
- A 3, 2, 1 before a recording begins, and a Pause button. The time you pause is not in the file.
- Video: Blink asks Windows for its encoder in three ways before it gives up, and the message says what Windows answered.
- Pin and Copy words are on the bar beside your selection.
- The menu near the clock starts Freehand, Full screen, Copy words and Record directly, and pins a copied picture.
- Pinned pictures: hold Ctrl and scroll to see through one. Right-click for "Let clicks go through it", Copy and Close.
- A cross on the capture screen closes it, on the row at the top and beside your selection. Before, only the Esc key did.
- The menus always take the keyboard, and close when you click elsewhere, even when Windows holds the front window back.
- Delete is in the small window after a screenshot or a recording. It moves the picture on top to the Recycle Bin, takes it off the clipboard and leaves the rest of a pile alone.
- The bars on the capture screen are yellow, like the website.
- A new look: the yellow, the dark ink and the eyes from the website, in every window and on every bar.
- Make a CSV file of a table in a screenshot.
- Check for updates: Blink asks blink.wedevit.in for the newest version when you press it, or once a day if you switch that on. It never installs anything by itself.
- The editor's texts and its GitHub button say Blink. The installer's version number is the same as the app's.

### 0.6.0, 28 December 2026

- Add a date that others can check: blink.wedevit.in signs the picture's fingerprint with the time on its own clock, and anyone can check the file at blink.wedevit.in/check. The picture is never sent. Blink asks before the first time.
- Clean up a signature: cuts the ink out of a photo of a signature and puts it on white.
- Fill an A4 page with passport photos, 35 x 45 mm or 2 x 2 inches, with lines to cut along.
- Mark what changed between two screenshots, in red.
- Make a dark picture light, for printing.
- Add a thin border, so a white screenshot has an edge on a white page.
- Copy a table as Markdown.
- The More menu is in groups now: for a form, for proof, for a report, copy the words or numbers.
- "Buy me a coffee" is gone from the menu. "Built on enquadre, by Microck" is there in its place.

### 0.5.0, 28 December 2026

- Whole web page: in a browser, one click captures the page from top to bottom, however long it is. Blink scrolls by itself. The picture has every dot the screen showed.
- More, on the small picture and in the gallery: make it fit a file limit, one PDF on A4 pages, Word file with numbered steps, Excel file with the pictures, side by side, one below another, cut for WhatsApp, exact size, date and window name, "Only for ...", black out a word, copy as a table, copy the total, copy words without line breaks, copy a payment number, copy the file's fingerprint.
- A setting to put the window's name in the file name. It is off until you switch it on.
- Long page joins pages with repeating rows, fixed headers and pictures that load late more reliably. Very long pictures are written to disk in pieces, so they do not fill the memory.
- What we learned the page scrolling from is written in docs/WHOLE-PAGE.md.

### 0.4.0, 28 December 2026

- Record: a part of the screen, a window or a full screen, as an MP4 video or a GIF. A small bar shows the time and a Stop button, and is left out of the recording. No sound is recorded.
- The gallery shows recordings beside screenshots, and plays them.
- Win+Shift+S opens Blink as soon as it is installed. Before, it opened the Snipping Tool until you pressed Done in the welcome window. Enter now presses Done too.
- Uninstalling also removes Blink's temporary copies and one empty file it used to leave behind.

### 0.3.0, 28 December 2026

- Pin: keep a screenshot on top of your other windows. Drag to move it, scroll to resize it.
- Hide private details: covers emails, phone, card and ID numbers, passwords and secret keys in one click.
- Copy words also reads QR codes. The link is copied, never opened.
- From enquadre: circles, lines, filled shapes, a background behind text, crosshair guides, and a question before Esc throws your edits away. In Blink the guides are on L, because G opens the gallery.
- Built on enquadre's code of 28 December 2026.

### 0.2.0, 27 December 2026

First public version, built on enquadre 0.1.21. Windows only.

- Win+Shift+S and Print Screen open Blink instead of the Snipping Tool.
- A row of tools: area or window, freehand, full screen, all screens, same area, long page, copy words, several, and in 3 seconds.
- Every screenshot is copied when you let go. A small picture in the corner pastes with a click, or drags into any app. Terminals get the file path.
- A gallery of every screenshot, with copy, edit, show in folder and delete.
- Change keys, from the menu near the clock.
- A Windows installer. Uninstalling gives Win+Shift+S back to the Snipping Tool.
- Blink never checks enquadre's server for updates.

## enquadre

### After 0.1.22, not released by enquadre yet

- Press G on the capture screen to show or hide crosshair guides. They follow the pointer while you frame a region.
- On X11, selecting and copying a capture no longer rearranges tiled windows while the editor is prepared.
- Text annotations keep the same letter size and baseline when a line includes emoji, Chinese, Japanese, or Korean characters.
- On Linux, 😀, ❤️ and other emoji in text annotations keep their colors when Noto Color Emoji is installed.

### 0.1.22

- On X11, shortcuts on the capture screen follow the active keyboard layout, even if you switch layouts during a capture.
- On X11, dragging to the right or bottom edge now includes the last column or row of pixels.
- On macOS, Snap to windows now highlights and selects the window under the pointer even when the Dock is visible.
- On X11, press R to reuse the last region when you start a new capture with `Enquadre --capture`.

### 0.1.21

- On macOS, the capture overlay keeps the crosshair cursor when started from a background shortcut and restores the normal pointer outside the capture panel.
- Clicking the painted wing of an arrow in the editor now selects it, not just the shaft.
- Pasted image layers stay aligned when you flip or rotate the canvas after dragging or resizing them at high zoom.
- Repositioning a capture selection with Space now applies the final pointer position on mouse release, even without an extra move event.

### 0.1.20

- On Windows, the editor opens faster when you open an image file or choose Edit right after a capture.

### 0.1.19

- Drag editor sliders and the color picker more smoothly. The preview returns to full resolution when you release the mouse.
- Keep every spotlight bright, even when spotlights overlap. The background dims only once.
- Keep settings changes when the tray and editor save at the same time.
- Start a new selection even if the capture bar missed the previous mouse release. Buttons also stop highlighting when you release the mouse elsewhere.
- Keep Quick Copy and Quick Save shortcuts distinct from the main shortcut when using modifier names like Option and Control.
- Show the correct rounded corners after cropping a framed image.
- Ignore invalid update versions with leading zeros in numeric version or prerelease identifiers.

### 0.1.18

- After selecting a capture, press Ctrl+S to save or Ctrl+E to edit. On macOS, use Command+S or Command+E.
- Drag editor sliders to adjust settings. Crop handles now appear at corners and edge midpoints, and the cursor shows which way you can resize.
- Extend a crop past the screenshot to add transparent space. Moving or resizing a pasted image beyond the canvas expands it automatically.
- Draw across the frame and choose custom gradient colors for its background.
- Redact everything outside a selection to keep just that area visible.
- On Wayland, the capture screen opens sooner and redraws less while you select or use the action bar.

### 0.1.17

- On Linux, screenshots appear sooner in the editor, and window controls now sit in its header.
- The Linux editor redraws faster while annotating and avoids redrawing unchanged frames on Wayland.
- Windows HDR screenshots now preserve normal brightness instead of appearing overexposed.
- On Windows, the capture overlay keeps a hidden window ready and prepares the dimmed frame before taking focus, reducing first-press capture time.
- On Windows x64, the editor uses a software renderer and releases its backing bitmap while idle, reducing editing memory and installed size.

### 0.1.16

- During capture, the magnifier shows the hex color of the pixel under the pointer. Press `C` to copy the hex code and close the capture overlay.
- On Windows, the editor prepares the selected image before you click Edit, so the screenshot appears sooner.
- On Windows Arm64, the editor uses less memory while open and frees the screenshot when you close it.

- Fixed Copy (Ctrl+C) in the Linux editor on Wayland, which left an empty clipboard instead of the image when the capture was started from a `--capture` shortcut rather than the tray.

### 0.1.15

- Added an optional Capture sounds toggle in Settings (off by default) that plays a short shutter click on capture confirmation and a completion chime after copying, saving, or copying text with OCR. Both cues are synthesized on first play, so there are no bundled audio files and no audio runtime overhead while sound is off.
- On Linux, the Copied and Saved notifications follow the Notifications setting, which is off by default, as on Windows. Errors still show.

### 0.1.14

- On macOS, enquadre now hides its Dock icon by default and lives in the menu bar. Turn on Show Dock icon in Settings or the menu bar menu to keep it in the Dock.
- Added an Ask where to save toggle and Save folder option in Settings so you can save screenshots straight to a chosen folder without a file dialog. Use Save as... or Ctrl+Shift+S (Cmd+Shift+S on macOS) in the editor to pick a different folder for a single image.
- Anchored the editor's OCR chooser directly under the Copy text (OCR) button and replaced the reset button in Settings with a direct Text recognition selector (Windows native, macOS native, or Tesseract vs. PaddleOCR) with inline PaddleOCR download support.

### 0.1.13

- Fixed rebinding the capture shortcut to shifted digit combinations (such as Cmd+Shift+1 or Ctrl+Shift+1) in Settings across keyboard layouts on Windows, macOS and Linux.
- Added an opt-in `--debug` (or `--debug=<path>`) launch flag that writes a JSONL timing trace of captures, slow frames, editor opens, exports and OCR for diagnosing lag. Without the flag, debug logging stays off with no background thread or files.

### 0.1.12

- Editors open faster on macOS and Linux by preparing their windows while you select a region.
- Linux editing uses less memory with a native software renderer; closing the editor keeps the tray and shortcut available.
- macOS editing uses less graphics memory and prepares its editor controls before showing the window.
- Right-click cancels a capture on Windows, macOS, X11 and Wayland.
- Copy and Save from a standalone macOS or Linux editor now run the configured after-capture command.

### 0.1.11

- Fixed sideways or stretched capture overlays on rotated Hyprland displays.
- Wayland now redraws the capture overlay at most once per display frame, making the magnifier follow the pointer smoothly.
- The editor uses Ioskeley Mono for measurements, shortcuts, and other monospaced text.
- Update checks use enquadre.micr.dev and avoid GitHub API rate limits on shared networks.
- Enquadre is now licensed under AGPLv3.

### 0.1.10

- On macOS, enquadre no longer asks for permission to control other apps when it shows a notification. Notifications now go through Notification Center.
- On macOS, enquadre no longer touches screen capture at launch, so the Screen Recording prompt appears only when you take your first screenshot.

### 0.1.9

- On Windows, the capture screen freezes faster and the editor opens faster with less memory.
- Smaller installs on every platform: about 4.2 MB installed on Windows, 3.9 MB on macOS and 12.4 MB on Linux.

### 0.1.8

- Smaller downloads. The macOS disk image is about 2.4 MB, down from 4.4 MB, and takes about 6 MB once installed. The Linux archive is now `.tar.xz`, about 4.4 MB instead of 8.3 MB.

### 0.1.7

- On macOS, the capture screen now shows when enquadre was started hidden, for example at login. Before, the shortcut opened it out of sight.
- On Linux (X11), enquadre no longer keeps a copy of the whole screen after each capture, so its memory stays about 12 MB after you close the editor instead of growing with every capture.
- On Linux, closing the editor no longer crashes enquadre.

### 0.1.6

- The settings window is now two columns instead of one tall one.
- On macOS, enquadre has a Dock icon that works like the Windows tray icon: click it to capture, right-click it for the tray menu.
- The macOS disk image opens in a styled window that shows where to drag the app.

### 0.1.5

- On macOS, the first capture after launch opens faster: the tray prepares the capture screen at startup, and the first frame already shows the selection at its final brightness. On an M5 Mac the frozen screenshot appears 65 to 75 ms after the shortcut, down from about 103 ms.

### 0.1.4

- Press Ctrl+C, or Cmd+C on macOS, on the capture screen to copy the selection, even when Save or Edit has focus.
- The first time you copy text from a capture, choose the system recognition or download PaddleOCR (about 32 MB). Change the choice later in Settings.

### 0.1.3

- The capture screen opens faster on macOS and X11, because the tray now draws it itself instead of starting a separate process. The frozen screenshot appears about 36 ms after the shortcut on an M5 Mac and about 89 ms on X11.
- On macOS, the capture screen takes keyboard focus, so Esc closes it, and Include Cursor now draws the pointer.
- The default Linux shortcut is now Ctrl+Shift+F9, because Super+Shift+S does not reach apps on some desktops, such as Cinnamon.
- Enquadre tells you when a new release is out. It never downloads or installs anything by itself.
- On Windows, tray notifications are off by default. Turn them on in Settings.
- You can start a new capture while editor windows are open.

### 0.1.2

- Change the capture shortcut right in the settings window. The separate dialog is gone.
- Paste an image or drop an image file into the editor to add it as a layer you can move and resize.
- After a few uses, the editor asks once for a star on GitHub. Any answer is final.

### 0.1.1

- Smaller downloads on every platform. The Windows installer went from 4.3 MB to 2.5 MB.
- Native builds for Windows on Arm, as an installer and a portable zip.
- A GitHub button in the editor's header opens the project page.

### 0.1.0 (first release)

- Capture a region or the window under the pointer from a tray shortcut on Windows, macOS, X11 and Wayland, with a magnifier and pixel-exact keyboard nudging.
- Copy, save or edit from a bar under the selection, or skip the bar with quick copy and quick save.
- Edit captures with arrows, text, rectangles, highlights, redaction, crop, numbered steps, spotlight and a background frame.
- Copy the text in a capture with the system OCR (Windows.Media.Ocr, macOS Vision, tesseract).
- Run a command after every copy or save, and copy the link it prints.
- Delay captures with an on-screen countdown, and reveal the last saved file.
- Set everything in a settings window, with a short welcome window on first launch.
