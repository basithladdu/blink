# How the whole web page capture works

Blink scrolls the page with the same wheel movements a hand makes, waits until the picture stops moving, takes a screenshot, and finds the exact row where it joins the last one. It does not talk to the website and does not change the page.

## What we read first

We read the code and notes of these open source tools before writing ours. No code was copied.

| Tool | Licence | What we learned |
|---|---|---|
| [OpenCapture](https://github.com/Open-Capture/opencapture) | AGPL-3.0 | Pictures that load late, headers that stay in place, and giving very big pages as a file. This one taught us the most. |
| [Full Page Screen Capture](https://github.com/mrcoles/full-page-screen-capture-chrome-extension) | MIT | Going to the top first and moving in steps smaller than the screen. |
| [long-screenshot-desktop](https://github.com/nabeghe/long-screenshot-desktop) | MIT | Doing it from the desktop, in any app. |

## What we checked

- A sample page of 300 parts, 90,070 dots tall, more than 100 screens. A script compared the place of every part: all were exact. It took 183 seconds and gave a 3 MB PNG.
- A sample page of 60 parts, 18,070 dots tall: every part exact, about 40 seconds.
- A real GitHub page, 7,893 dots tall, in 19 seconds, checked by eye.

## What it cannot do

- Pages that never end stop at 400,000 rows, or when you press Esc. You keep what was captured.
- A video or advert that keeps moving can stop it early. You keep what was captured.
