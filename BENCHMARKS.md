# Benchmarks

**From the key press to the capture screen, Blink took 68 ms on average. The Snipping Tool took 530 ms.** That is about 8 times faster.

| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> to capture screen | Blink 0.2.0 | Snipping Tool |
|---|---:|---:|
| Average | **68 ms** | 530 ms |
| Middle try (median) | **62 ms** | 508 ms |
| Fastest | **58 ms** | 403 ms |
| Slowest | **95 ms** | 715 ms |

## Every try

Ten key presses each, in milliseconds, nothing left out.

| Try | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Blink | 95 | 58 | 73 | 58 | 59 | 63 | 76 | 61 | 73 | 59 |
| Snipping Tool | 715 | 502 | 502 | 496 | 522 | 505 | 552 | 592 | 510 | 403 |

## Size and memory

| | Blink 0.2.0 |
|---|---:|
| Download | 2.3 MB |
| Own memory while it waits, after ten screenshots | 3.9 MB |

We do not compare memory with the Snipping Tool, because it closes itself between screenshots and Blink stays ready.

## How we measured

- **Computer:** Windows 11 laptop, AMD Ryzen 5 6600H, 16 GB memory, two screens. 27 December 2026.
- **Start:** the moment Win + Shift + S is pressed. A small program presses the real keys.
- **Stop:** the moment a window of that tool covers the main screen. The program looks about every millisecond.
- Both tools get the same key press, on the same computer, within one hour.
- Blink was already running near the clock, which is how it normally works. The Snipping Tool was started by Windows, which is how it normally works.
- The first press is slower for both. It is counted.

This times how fast the capture screen opens. It does not time saving or editing. Other computers will give other numbers, so please try yours.

## Try it on your computer

The timing program is [`tools/try.cs`](tools/try.cs). The compiler comes with Windows. In PowerShell, from this folder:

```powershell
C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /out:try.exe tools\try.cs
.\try.exe time Blink 91+16+83 10
```

For the Snipping Tool, quit Blink first (right-click it near the clock, then Quit):

```powershell
.\try.exe time SnippingTool 91+16+83 10
```

Do not touch the mouse or keyboard while it runs. Got different numbers? [Tell us](https://github.com/basithladdu/blink/issues), with your computer's model.

enquadre, which Blink is built on, has [its own benchmarks](https://github.com/Microck/enquadre). We have not repeated those, so we do not quote them.
