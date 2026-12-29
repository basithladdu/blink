// Drives a screenshot tool with real key presses and mouse moves, and times it.
//   csc /out:try.exe tools\try.cs  (csc ships with Windows)
//   try.exe idle                          seconds since the person last touched the PC
//   try.exe time <process> <keys> <n>     ms from the key press to a full-screen window by <process>
//   try.exe keepclip <folder>             saves what is on the clipboard;  putclip <folder>  puts it back
//   try.exe clip                          what kinds of data are on the clipboard, and any text or files
//   try.exe target <log>                  a window to paste and drop into; it logs what arrives
//   try.exe do <step> <step> ...          key:27  key:91+16+83  drag:x1,y1,x2,y2  click:x,y  wait:ms  need:process  front:title  top:x,y,title  under:x,y,title  pull:x1,y1,x2,y2  hover:x,y  wheel:n  shot:file.png
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

static class Try {
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] struct LAST { public uint size, time; }
    delegate bool Each(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LAST l);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
    [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);

    static void Keys(string combo) {
        var ks = new List<byte>(); foreach (var k in combo.Split('+')) ks.Add(byte.Parse(k));
        foreach (var k in ks) keybd_event(k, 0, 0, UIntPtr.Zero);
        ks.Reverse();
        foreach (var k in ks) keybd_event(k, 0, 2, UIntPtr.Zero);
    }

    static readonly Dictionary<uint, string> names = new Dictionary<uint, string>();
    static bool Covers(string process) {
        int w = GetSystemMetrics(0), h = GetSystemMetrics(1); bool found = false;
        EnumWindows((hwnd, p) => {
            RECT r; uint pid; int cloaked;
            if (!IsWindowVisible(hwnd) || !GetWindowRect(hwnd, out r) || r.R - r.L < w || r.B - r.T < h) return true;
            if (DwmGetWindowAttribute(hwnd, 14, out cloaked, 4) == 0 && cloaked != 0) return true;
            GetWindowThreadProcessId(hwnd, out pid);
            string name;
            if (!names.TryGetValue(pid, out name)) { try { name = Process.GetProcessById((int)pid).ProcessName; } catch { name = ""; } names[pid] = name; }
            if (name.Equals(process, StringComparison.OrdinalIgnoreCase)) { found = true; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);

    static readonly string[] kinds = { DataFormats.UnicodeText, DataFormats.Html, DataFormats.Rtf };
    static void KeepClip(string dir) {
        Directory.CreateDirectory(dir); foreach (var f in Directory.GetFiles(dir)) File.Delete(f);
        foreach (var k in kinds) if (Clipboard.ContainsData(k)) File.WriteAllText(Path.Combine(dir, k + ".txt"), (string)Clipboard.GetData(k), new UTF8Encoding(false));
        if (Clipboard.ContainsImage()) Clipboard.GetImage().Save(Path.Combine(dir, "image.png"));
        if (Clipboard.ContainsFileDropList()) File.WriteAllLines(Path.Combine(dir, "files.txt"), new List<string>(System.Linq.Enumerable.Cast<string>(Clipboard.GetFileDropList())).ToArray());
        Console.WriteLine("kept " + Directory.GetFiles(dir).Length + " kinds");
    }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string kind, string title);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
    static void PutClip(string dir) {
        var d = new DataObject(); bool any = false;
        foreach (var k in kinds) { var f = Path.Combine(dir, k + ".txt"); if (File.Exists(f)) { d.SetData(k, File.ReadAllText(f)); any = true; } }
        if (File.Exists(Path.Combine(dir, "image.png"))) { d.SetImage(Image.FromFile(Path.Combine(dir, "image.png"))); any = true; }
        if (File.Exists(Path.Combine(dir, "files.txt"))) { var l = new System.Collections.Specialized.StringCollection(); l.AddRange(File.ReadAllLines(Path.Combine(dir, "files.txt"))); d.SetFileDropList(l); any = true; }
        if (any) Clipboard.SetDataObject(d, true, 10, 100); else Clipboard.Clear();
        Console.WriteLine(any ? "put back" : "was empty, cleared");
    }
    static void Target(string log) {
        var form = new Form { Text = "Blink paste test", TopMost = true, StartPosition = FormStartPosition.Manual, Bounds = new Rectangle(80, 80, 900, 560) };
        var rich = new RichTextBox { Bounds = new Rectangle(10, 10, 560, 240) };
        var plain = new TextBox { Multiline = true, Bounds = new Rectangle(10, 260, 560, 240) };
        var drop = new Label { Text = "drop here", AllowDrop = true, BorderStyle = BorderStyle.FixedSingle, Bounds = new Rectangle(590, 10, 280, 490) };
        form.Controls.AddRange(new Control[] { rich, plain, drop });
        string dropped = "", last = "";
        drop.DragEnter += (s, e) => e.Effect = DragDropEffects.Copy;
        drop.DragDrop += (s, e) => { var f = e.Data.GetData(DataFormats.FileDrop) as string[]; dropped = f == null ? "no files" : string.Join("|", f); };
        var timer = new System.Windows.Forms.Timer { Interval = 150 };
        timer.Tick += (s, e) => {
            var rtf = rich.Rtf; int n = 0, at = -1; while ((at = rtf.IndexOf("\\pict", at + 1)) >= 0) n++;
            var now = "rich: pictures=" + n + " objects=" + (rtf.Split(new[] { "\\object" }, StringSplitOptions.None).Length - 1) + " text=" + rich.Text.Trim().Replace("\n", "/") + "\nplain: " + plain.Text + "\ndropped: " + dropped + "\n";
            if (now != last) { File.WriteAllText(log, now); last = now; }
        };
        timer.Start(); Application.Run(form);
    }

    [STAThread]
    static int Main(string[] a) {
        SetProcessDPIAware(); timeBeginPeriod(1);
        if (a[0] == "idle") {
            var l = new LAST { size = 8 }; GetLastInputInfo(ref l);
            Console.WriteLine((uint)Environment.TickCount - l.time > int.MaxValue ? 0 : ((uint)Environment.TickCount - l.time) / 1000);
            return 0;
        }
        if (a[0] == "keepclip") { KeepClip(a[1]); return 0; }
        if (a[0] == "putclip") { PutClip(a[1]); return 0; }
        if (a[0] == "target") { Target(a[1]); return 0; }
        if (a[0] == "clip") {
            var d = Clipboard.GetDataObject(); Console.WriteLine(string.Join(", ", d.GetFormats(false)));
            if (Clipboard.ContainsText()) Console.WriteLine("text: " + Clipboard.GetText());
            if (Clipboard.ContainsFileDropList()) foreach (var f in Clipboard.GetFileDropList()) Console.WriteLine("file: " + f);
            if (Clipboard.ContainsImage()) Console.WriteLine("picture: " + Clipboard.GetImage().Size);
            return 0;
        }
        if (a[0] == "time") {
            var all = new List<double>();
            for (int i = 0; i < int.Parse(a[3]); i++) {
                Covers(a[1]);
                var t = Stopwatch.StartNew(); Keys(a[2]);
                bool seen = false;
                while (t.ElapsedMilliseconds < 8000 && !(seen = Covers(a[1]))) Thread.Sleep(1);
                all.Add(seen ? t.Elapsed.TotalMilliseconds : -1);
                Thread.Sleep(700); if (!Covers(a[1])) { Console.WriteLine("stopped: not covering the screen"); return 1; } Keys("27");
                for (int k = 0; k < 40 && Covers(a[1]); k++) Thread.Sleep(50);
                Thread.Sleep(700);
            }
            Console.WriteLine(a[1] + " ms: " + string.Join(" ", all.ConvertAll(x => x.ToString("0"))));
            return 0;
        }
        for (int i = 1; i < a.Length; i++) {
            var s = a[i].Split(new[] { ':' }, 2);
            if (s[0] == "key") Keys(s[1]);
            else if (s[0] == "down" || s[0] == "up") keybd_event(byte.Parse(s[1]), 0, s[0] == "up" ? 2u : 0u, UIntPtr.Zero);
            else if (s[0] == "wait") Thread.Sleep(int.Parse(s[1]));
            else if (s[0] == "need") {      // stop unless this program covers the screen: never type into someone's work
                bool on = false; for (int k = 0; k < 60 && !(on = Covers(s[1])); k++) Thread.Sleep(50);
                if (!on) { Console.WriteLine("stopped: " + s[1] + " is not covering the screen"); return 1; }
            } else if (s[0] == "front") {   // the same for any other window, by its title
                var b = new StringBuilder(300); bool on = false;
                for (int k = 0; k < 40 && !on; k++) { GetWindowText(GetForegroundWindow(), b, 300); on = b.ToString().Contains(s[1]); if (!on) Thread.Sleep(50); }
                if (!on) { Console.WriteLine("stopped: in front is '" + b + "', not " + s[1]); return 1; }
            } else if (s[0] == "top") {     // x,y,title: puts that window there, over everything
                var u = s[1].Split(new[] { ',' }, 3); var h = IntPtr.Zero;
                for (int k = 0; k < 60 && (h = FindWindow(null, u[2])) == IntPtr.Zero; k++) Thread.Sleep(50);
                if (h == IntPtr.Zero) { Console.WriteLine("stopped: no window " + u[2]); return 1; }
                SetWindowPos(h, new IntPtr(-1), int.Parse(u[0]), int.Parse(u[1]), 0, 0, 0x11);
            } else if (s[0] == "under") {   // x,y,title: stop unless that window is at that point: never drop into someone's work
                var u = s[1].Split(new[] { ',' }, 3); var b = new StringBuilder(300);
                GetWindowText(GetAncestor(WindowFromPoint(new Point(int.Parse(u[0]), int.Parse(u[1]))), 2), b, 300);
                if (!b.ToString().Contains(u[2])) { Console.WriteLine("stopped: at " + u[0] + "," + u[1] + " is '" + b + "', not " + u[2]); return 1; }
            } else if (s[0] == "pull") {     // a drag at the speed of a hand; a fifth number is the wait at each of the 30 steps
                var n = Array.ConvertAll(s[1].Split(','), int.Parse);
                SetCursorPos(n[0], n[1]); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80); mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(80);
                for (int k = 1; k <= 30; k++) { SetCursorPos(n[0] + (n[2] - n[0]) * k / 30, n[1] + (n[3] - n[1]) * k / 30); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(n.Length > 4 ? n[4] : 25); }
                for (int k = 0; k < 6; k++) { mouse_event(1, k % 2 == 0 ? 1 : -1, 0, 0, UIntPtr.Zero); Thread.Sleep(50); }
                mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            } else if (s[0] == "in") {       // x,y,title: clicks there inside the widest window with that title; screenshots cannot show the recording bar
                var u = s[1].Split(new[] { ',' }, 3); var best = new RECT(); var b = new StringBuilder(300);
                EnumWindows((h, p) => { RECT r; GetWindowText(h, b, 300); if (IsWindowVisible(h) && b.ToString() == u[2] && GetWindowRect(h, out r) && (r.R - r.L) * (r.B - r.T) > (best.R - best.L) * (best.B - best.T) && r.B - r.T > 20 && r.R - r.L > 20) best = r; return true; }, IntPtr.Zero);
                if (best.R == best.L) { Console.WriteLine("stopped: no window " + u[2]); return 1; }
                int cx = best.L + int.Parse(u[0]), cy = best.T + int.Parse(u[1]); Console.WriteLine(u[2] + " at " + best.L + "," + best.T + " size " + (best.R - best.L) + "x" + (best.B - best.T));
                SetCursorPos(cx, cy); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(150);
                if (cx < best.L || cx > best.R || cy > best.B) return 1;
                if (u[0] != "0") { mouse_event(2, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
            } else if (s[0] == "hold") {     // a drag that does not let go, until drop
                var n = Array.ConvertAll(s[1].Split(','), int.Parse);
                SetCursorPos(n[0], n[1]); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(60); mouse_event(2, 0, 0, 0, UIntPtr.Zero);
                for (int k = 1; k <= 20; k++) { SetCursorPos(n[0] + (n[2] - n[0]) * k / 20, n[1] + (n[3] - n[1]) * k / 20); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(15); }
            } else if (s[0] == "drop") {
                mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            } else if (s[0] == "hover") {
                var n = Array.ConvertAll(s[1].Split(','), int.Parse); SetCursorPos(n[0], n[1]); mouse_event(1, 0, 0, 0, UIntPtr.Zero);
            } else if (s[0] == "rclick") {
                var n = Array.ConvertAll(s[1].Split(','), int.Parse); SetCursorPos(n[0], n[1]); Thread.Sleep(60); mouse_event(8, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(40); mouse_event(16, 0, 0, 0, UIntPtr.Zero);
            } else if (s[0] == "wheel") {
                mouse_event(0x800, 0, 0, 120 * int.Parse(s[1]), UIntPtr.Zero);
            } else if (s[0] == "path") {     // hold the button along x,y,x,y,...
                var n = Array.ConvertAll(s[1].Split(','), int.Parse);
                SetCursorPos(n[0], n[1]); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(40); mouse_event(2, 0, 0, 0, UIntPtr.Zero);
                for (int j = 2; j < n.Length; j += 2) for (int k = 1; k <= 8; k++) { SetCursorPos(n[j - 2] + (n[j] - n[j - 2]) * k / 8, n[j - 1] + (n[j + 1] - n[j - 1]) * k / 8); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(12); }
                Thread.Sleep(80); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            } else if (s[0] == "shot") {
                using (var b = new Bitmap(GetSystemMetrics(0), GetSystemMetrics(1))) {
                    using (var g = Graphics.FromImage(b)) g.CopyFromScreen(0, 0, 0, 0, b.Size);
                    b.Save(s[1]);
                }
            } else {
                var n = Array.ConvertAll(s[1].Split(','), int.Parse);
                SetCursorPos(n[0], n[1]); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(40); mouse_event(2, 0, 0, 0, UIntPtr.Zero);
                if (s[0] == "drag") for (int k = 1; k <= 12; k++) { SetCursorPos(n[0] + (n[2] - n[0]) * k / 12, n[1] + (n[3] - n[1]) * k / 12); mouse_event(1, 0, 0, 0, UIntPtr.Zero); Thread.Sleep(12); }
                Thread.Sleep(40); mouse_event(4, 0, 0, 0, UIntPtr.Zero);
            }
            Thread.Sleep(60);
        }
        return 0;
    }
}
