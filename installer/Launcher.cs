// The hook runs alone on its own thread and only records keys: Windows calls it on every
// keystroke, so any wait there freezes the keyboard.
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Management;
using System.Net;
using System.Net.Sockets;
using System.Speech.Recognition;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: System.Reflection.AssemblyTitle("Jarvis")]
[assembly: System.Reflection.AssemblyProduct("Jarvis")]
[assembly: System.Reflection.AssemblyVersion("1.60.0.0")]

static class JarvisLauncher
{
    public const int Port = 47821;
    public static readonly string Url = "http://localhost:" + Port;
    public static readonly string AppDir = AppDomain.CurrentDomain.BaseDirectory;
    public static readonly string DataDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Jarvis");
    public static readonly string LocalDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Jarvis");

    // Language chosen in Jarvis's settings, re-read at most every 5 seconds. These windows exist in French and English only:
    // any language other than French gets English.
    static bool english;
    static DateTime langChecked = DateTime.MinValue;
    public static bool English
    {
        get
        {
            if ((DateTime.Now - langChecked).TotalSeconds > 5)
            {
                langChecked = DateTime.Now;
                // before a language is chosen (first launch), follow the language of Windows
                english = System.Globalization.CultureInfo.CurrentUICulture.TwoLetterISOLanguageName != "fr";
                try
                {
                    var m = System.Text.RegularExpressions.Regex.Match(File.ReadAllText(Path.Combine(DataDir, "reglages.json")), "\"language\"\\s*:\\s*\"([a-z]{2})\"");
                    if (m.Success) english = m.Groups[1].Value != "fr";
                }
                catch { }
            }
            return english;
        }
    }
    public static string L(string fr, string en) { return English ? en : fr; }
    public static readonly string ProfileDir = Path.Combine(LocalDir, "Navigateur");
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";

    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();

    [STAThread]
    static void Main(string[] args)
    {
        if (args.Contains("--uninstall")) { Uninstall(); return; }
        bool trayOnly = args.Contains("--tray");
        try { SetProcessDPIAware(); } catch { }

        Directory.CreateDirectory(DataDir);
        Directory.CreateDirectory(ProfileDir);

        string browser = Win.FindBrowser();
        if (browser == null)
        {
            Fail(JarvisLauncher.L("Jarvis a besoin de Google Chrome (ou Microsoft Edge) pour vous écouter.\n\nInstallez Chrome puis relancez Jarvis.", "Jarvis needs Google Chrome (or Microsoft Edge) to hear you.\n\nInstall Chrome, then start Jarvis again."), "https://www.google.com/chrome/");
            return;
        }

        bool firstInstance;
        using (var mutex = new Mutex(true, @"Local\JarvisAssistant", out firstInstance))
        {
            if (!firstInstance)
            {
                if (!trayOnly) Win.FocusOrOpen(browser, false);
                return;
            }
            Application.EnableVisualStyles();
            Application.ThreadException += (s, e) => Log("UI: " + e.Exception);
            Application.Run(new TrayContext(browser, !trayOnly));
        }
    }

    public static void Log(string msg)
    {
        try
        {
            string f = Path.Combine(DataDir, "jarvis.log");
            if (File.Exists(f) && new FileInfo(f).Length > 500000) File.Delete(f);
            File.AppendAllText(f, DateTime.Now.ToString("s") + " " + msg + Environment.NewLine);
        }
        catch { }
    }

    static Icon trayIcon;

    // The sphere drawn at tray size keeps its colours and transparency, where the icon extracted
    // from the exe comes out flat and grey.
    public static Icon TrayIcon()
    {
        if (trayIcon == null)
            using (var bmp = SphereArt.Make(16, 0.6f, SphereArt.Normal, 0))
                trayIcon = Icon.FromHandle(bmp.GetHicon());
        return trayIcon;
    }

    public static bool StartWithWindows
    {
        get
        {
            using (var k = Registry.CurrentUser.OpenSubKey(RunKey))
                return k != null && k.GetValue("Jarvis") != null;
        }
        set
        {
            using (var k = Registry.CurrentUser.CreateSubKey(RunKey))
            {
                if (value) k.SetValue("Jarvis", "\"" + Path.Combine(AppDir, "Jarvis.exe") + "\" --tray");
                else k.DeleteValue("Jarvis", false);
            }
        }
    }

    // Blocking: never call from the UI thread.
    static readonly object serverLock = new object();
    static Process server;
    public static bool EnsureServer()
    {
        lock (serverLock)
        {
            if (Net.PortOpen()) return true;
            string node = Win.FindNode();
            if (node == null)
            {
                Fail(JarvisLauncher.L("Il manque un fichier de Jarvis (node.exe).\n\nRetéléchargez Jarvis-Setup.exe et réinstallez-le : vos notes et votre clé sont conservées.", "A Jarvis file is missing (node.exe).\n\nDownload Jarvis-Setup.exe again and reinstall it: your notes and key are kept."), "https://github.com/jarvis-la-suite/jarvis/releases/latest/download/Jarvis-Setup.exe");
                return false;
            }
            // The bundled Node trusts Windows' certificate store too (#406): an antivirus that inspects HTTPS (Avast...)
            // otherwise makes every call fail with UNABLE_TO_VERIFY_LEAF_SIGNATURE. Not for an older Node found on
            // the PATH, which would refuse the unknown option and not start at all.
            bool bundled = string.Equals(node, Path.Combine(AppDir, "node", "node.exe"), StringComparison.OrdinalIgnoreCase);
            var psi = new ProcessStartInfo(node, (bundled ? "--use-system-ca " : "") + "\"" + Path.Combine(AppDir, "server.js") + "\"")
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                WorkingDirectory = AppDir
            };
            psi.EnvironmentVariables["JARVIS_DATA"] = DataDir;
            server = Process.Start(psi);
            for (int i = 0; i < 50 && !Net.PortOpen(); i++)
            {
                if (server.HasExited) break;
                Thread.Sleep(200);
            }
            bool ok = Net.PortOpen();
            if (!ok) Log(JarvisLauncher.L("Le moteur n'a pas démarré.", "The engine didn't start."));
            return ok;
        }
    }

    public static void StopServer()
    {
        lock (serverLock)
        {
            if (server != null && !server.HasExited) { try { server.Kill(); } catch { } }
        }
    }

    public static void KillJarvisProcesses(bool includeLaunchers)
    {
        int me = Process.GetCurrentProcess().Id;
        string app = AppDir.TrimEnd('\\').ToLowerInvariant();
        string local = LocalDir.ToLowerInvariant();
        try
        {
            using (var s = new ManagementObjectSearcher("SELECT ProcessId, Name, ExecutablePath, CommandLine FROM Win32_Process"))
            {
                foreach (ManagementObject p in s.Get())
                {
                    int pid = Convert.ToInt32(p["ProcessId"]);
                    if (pid == me) continue;
                    string name = ((p["Name"] as string) ?? "").ToLowerInvariant();
                    if (!includeLaunchers && name == "jarvis.exe") continue;
                    string txt = (((p["ExecutablePath"] as string) ?? "") + " " + ((p["CommandLine"] as string) ?? "")).ToLowerInvariant();
                    if (txt.Contains(app) || txt.Contains(local))
                    {
                        try { Process.GetProcessById(pid).Kill(); } catch { }
                    }
                }
            }
        }
        catch { }
    }

    static void Uninstall()
    {
        if (JarvisBox.Show(null, JarvisLauncher.L("Désinstaller Jarvis ?", "Uninstall Jarvis?"), JarvisBoxKind.Question, true, false) != DialogResult.Yes)
            return;

        KillJarvisProcesses(true);
        Thread.Sleep(1000);

        foreach (var dir in new[] { Environment.SpecialFolder.Programs, Environment.SpecialFolder.DesktopDirectory })
        {
            try { File.Delete(Path.Combine(Environment.GetFolderPath(dir), "Jarvis.lnk")); } catch { }
        }
        try { StartWithWindows = false; } catch { }
        try { Registry.CurrentUser.DeleteSubKeyTree(@"Software\Microsoft\Windows\CurrentVersion\Uninstall\Jarvis", false); } catch { }
        try { Directory.Delete(LocalDir, true); } catch { }

        if (JarvisBox.Show(null,
                JarvisLauncher.L("Jarvis est désinstallé.\n\nSupprimer aussi vos clés d'IA et l'historique de vos conversations ?\n(Non = ils seront conservés si vous réinstallez Jarvis.)", "Jarvis is uninstalled.\n\nAlso delete your AI keys and your conversation history?\n(No = they are kept if you reinstall Jarvis.)"),
                JarvisBoxKind.Question, true, true) == DialogResult.Yes)
        {
            try { Directory.Delete(DataDir, true); } catch { }
        }

        Process.Start(new ProcessStartInfo("cmd.exe",
            "/c ping 127.0.0.1 -n 3 >nul & rmdir /s /q \"" + AppDir.TrimEnd('\\') + "\"")
        { CreateNoWindow = true, UseShellExecute = false, WorkingDirectory = Path.GetTempPath() });
    }

    public static void Fail(string message, string link)
    {
        JarvisBox.Show(null, message, JarvisBoxKind.Warning, false, false);
        if (link != null) { try { Process.Start(link); } catch { } }
    }
}

class TrayContext : ApplicationContext
{
    readonly string browser;
    readonly NotifyIcon tray;
    readonly Bubble bubble;
    readonly HotkeyWatcher hotkeys;
    readonly ToolStripMenuItem bubbleItem;
    readonly System.Windows.Forms.Timer visibility = new System.Windows.Forms.Timer { Interval = 700 };
    readonly string bubbleOffFlag = Path.Combine(JarvisLauncher.DataDir, "bulle-masquee");
    readonly string caretOffFlag = Path.Combine(JarvisLauncher.DataDir, "sphere-curseur-masquee");
    readonly System.Windows.Forms.Timer autoMin = new System.Windows.Forms.Timer { Interval = 400 };
    readonly uint myPid = (uint)Process.GetCurrentProcess().Id;
    IntPtr lastJarvis = IntPtr.Zero;
    bool jarvisWasActive;
    DateTime idleSince = DateTime.MaxValue;
    bool quitting;

    public TrayContext(string browser, bool openWindow)
    {
        this.browser = browser;

        bubble = new Bubble();
        bubble.OpenRequested += () => { bubble.Hide(); OpenWindow(); };
        bubble.HideRequested += () => SetBubbleEnabled(false);
        bubble.QuitRequested += Quit;
        // Ctrl + click: the Assistant on the window in front (#251, Assistant.cs); the sphere never takes the focus
        bubble.AssistantRequested += () => AssistantWindow.Start(ScreenGrab.TargetFor(Win.GetForegroundWindow()));
        // the sphere's place even while it is hidden (the big window open): the Assistant must not open where the
        // sphere reappears once that window is reduced (#443)
        AssistantWindow.Init(browser, OnUi, () => bubble.AssistantAnchor(), UpdateBubble);
        var h = bubble.Handle;
        FocusMode.Init(bubble, OpenWindow);

        var caret = new CaretSphere();
        var ch = caret.Handle;
        caret.ErrorClicked += kind =>
        {
            if (kind == "ai") ThreadPool.QueueUserWorkItem(_ => Net.PostHotkey("open-ai-settings"));
            OpenWindow();
        };
        CaretUi.Instance = caret;
        CaretUi.Enabled = !File.Exists(caretOffFlag);

        var menu = new ContextMenuStrip();
        menu.Items.Add(JarvisLauncher.L("Ouvrir Jarvis", "Open Jarvis"), null, (s, e) => OpenWindow());
        bubbleItem = new ToolStripMenuItem(JarvisLauncher.L("Afficher la petite sphère", "Show the small sphere")) { Checked = !File.Exists(bubbleOffFlag), CheckOnClick = true };
        bubbleItem.CheckedChanged += (s, e) => SetBubbleEnabled(bubbleItem.Checked);
        menu.Items.Add(bubbleItem);
        var caretItem = new ToolStripMenuItem(JarvisLauncher.L("Sphère près du curseur pendant la dictée", "Sphere near the cursor while dictating")) { Checked = CaretUi.Enabled, CheckOnClick = true };
        caretItem.CheckedChanged += (s, e) =>
        {
            CaretUi.Enabled = caretItem.Checked;
            try
            {
                if (caretItem.Checked) File.Delete(caretOffFlag);
                else File.WriteAllText(caretOffFlag, "1");
            }
            catch { }
            if (!caretItem.Checked) caret.Post(caret.HideNow);
        };
        menu.Items.Add(caretItem);
        var startup = new ToolStripMenuItem(JarvisLauncher.L("Démarrer avec Windows", "Start with Windows")) { Checked = JarvisLauncher.StartWithWindows, CheckOnClick = true };
        startup.CheckedChanged += (s, e) => { try { JarvisLauncher.StartWithWindows = startup.Checked; } catch { } };
        menu.Items.Add(startup);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(JarvisLauncher.L("Quitter Jarvis", "Quit Jarvis"), null, (s, e) => Quit());

        tray = new NotifyIcon
        {
            Icon = JarvisLauncher.TrayIcon(),
            Text = JarvisLauncher.L("Jarvis — Ctrl + Espace pour parler, Ctrl + Windows pour dicter", "Jarvis — Ctrl + Space to talk, Ctrl + Windows to dictate"),
            ContextMenuStrip = menu,
            Visible = true
        };
        tray.MouseClick += (s, e) => { if (e.Button == MouseButtons.Left) OpenWindow(); };
        tray.BalloonTipClicked += (s, e) => OpenWindow();
        RecorderLink.Balloon = (title, text) => OnUi(() => tray.ShowBalloonTip(10000, title, text, ToolTipIcon.Info));

        new Thread(() =>
        {
            var notified = new System.Collections.Generic.HashSet<string>();
            while (!quitting)
            {
                Thread.Sleep(30000);
                try
                {
                    var ev = Net.MeetingStartingNow();
                    if (ev == null || notified.Contains(ev[0])) continue;
                    notified.Add(ev[0]);
                    string text = JarvisLauncher.English ? "“" + ev[1] + "” starts at " + ev[2] + ".\nClick to open Jarvis." : "« " + ev[1] + " » commence à " + ev[2] + ".\nClique pour ouvrir Jarvis.";
                    OnUi(() => tray.ShowBalloonTip(10000, JarvisLauncher.L("Rendez-vous", "Appointment"), text, ToolTipIcon.Info));
                }
                catch { }
            }
        }) { IsBackground = true, Name = "rendez-vous" }.Start();

        new Thread(() =>
        {
            bool ok = JarvisLauncher.EnsureServer();
            if (ok && openWindow) OnUi(OpenWindow);
            while (!quitting)
            {
                Thread.Sleep(5000);
                if (!quitting && !Net.PortOpen()) JarvisLauncher.EnsureServer();
            }
        }) { IsBackground = true, Name = "moteur" }.Start();

        hotkeys = new HotkeyWatcher(OpenWindow, OpenWindowHidden, OnUi);
        hotkeys.Start();

        RecorderLink.Start();
        ScreenGrab.Start();
        Actions.Start();

        visibility.Tick += (s, e) => UpdateBubble();
        visibility.Start();

        autoMin.Tick += (s, e) => { try { AutoMinimize(); } catch { } };
        autoMin.Start();

        string flag = Path.Combine(JarvisLauncher.DataDir, ".astuce-vue");
        if (!File.Exists(flag))
        {
            try { File.WriteAllText(flag, "1"); } catch { }
            tray.ShowBalloonTip(8000, JarvisLauncher.L("Jarvis est prêt", "Jarvis is ready"),
                JarvisLauncher.L("Maintenez Ctrl + Espace pour lui parler (deux fois Espace : mains libres).\nMaintenez Ctrl + Windows pour dicter là où vous écrivez.", "Hold Ctrl + Space to talk to it (Space twice: hands-free).\nHold Ctrl + Windows to dictate where you type."), ToolTipIcon.Info);
        }
    }

    void OnUi(Action a)
    {
        try { if (bubble.IsHandleCreated) bubble.BeginInvoke(a); } catch { }
    }

    void OpenWindow() { Win.FocusOrOpen(browser, true); }
    // Dictation with the window closed: the page still has to run (mic + transcription), but nothing may show.
    void OpenWindowHidden() { Win.OpenHidden(browser, Dictation.CurrentTarget); }

    void SetBubbleEnabled(bool on)
    {
        try
        {
            if (on) File.Delete(bubbleOffFlag);
            else File.WriteAllText(bubbleOffFlag, "1");
        }
        catch { }
        if (bubbleItem.Checked != on) bubbleItem.Checked = on;
        UpdateBubble();
    }

    void AutoMinimize()
    {
        IntPtr h = Win.FindShownJarvisWindow();
        if (h == IntPtr.Zero || Win.IsIconic(h)) { jarvisWasActive = false; lastJarvis = h; return; }
        if (h != lastJarvis) { lastJarvis = h; jarvisWasActive = false; }

        bool idle = !Win.WindowTitle(h).Contains("·");  // A "·" in the title means busy (écoute / réfléchit / parle).
        if (!idle) idleSince = DateTime.MaxValue;
        else if (idleSince == DateTime.MaxValue) idleSince = DateTime.UtcNow;

        IntPtr fg = Win.GetForegroundWindow();
        if (fg == IntPtr.Zero) return;
        uint fgPid = Win.WindowPid(fg);
        if (fg == h || fgPid == Win.WindowPid(h)) { jarvisWasActive = true; return; }
        if (!jarvisWasActive) return;
        if (fgPid == myPid || Win.IsShellWindow(fg)) return;
        // A screen capture tool covers everything while selecting: keep Jarvis visible so it can be captured.
        if (Win.IsCaptureTool(fgPid)) return;
        if (!Win.Covers(fg, h)) return;
        if (!idle || (DateTime.UtcNow - idleSince).TotalMilliseconds < 600) return;
        Win.Minimize(h);
        jarvisWasActive = false;
        UpdateBubble();
    }

    void UpdateBubble()
    {
        IntPtr jw = Win.FindShownJarvisWindow();
        bool want = !quitting && bubbleItem.Checked && (jw == IntPtr.Zero || Win.IsIconic(jw)) && !Win.ForegroundIsFullscreen(bubble.Handle);
        bubble.Spinning = RecorderLink.Recorder.Active || AssistantWindow.Busy;
        bubble.Dictating = HotkeyWatcher.ContinuousActive;
        if (hotkeys != null) hotkeys.Watchdog();
        // During continuous dictation the Jarvis window is open behind the active app: the bubble still shows the state.
        want |= !quitting && bubbleItem.Checked && HotkeyWatcher.ContinuousActive && !Win.ForegroundIsFullscreen(bubble.Handle);
        if (want && !bubble.Visible) bubble.ShowBubble();
        else if (!want && bubble.Visible) bubble.Hide();
        else if (want) bubble.KeepOnTop();
    }

    void Quit()
    {
        quitting = true;
        try { RecorderLink.Recorder.Stop(); } catch { }
        visibility.Stop();
        autoMin.Stop();
        bubble.Hide();
        tray.Visible = false;
        JarvisLauncher.StopServer();
        JarvisLauncher.KillJarvisProcesses(false);
        ExitThread();
        Environment.Exit(0);
    }
}

class Bubble : Form
{
    public event Action OpenRequested, HideRequested, QuitRequested, AssistantRequested;
    Bitmap background;
    float angle = 0.6f;
    bool spinning, dictating;
    readonly System.Windows.Forms.Timer spinTimer = new System.Windows.Forms.Timer { Interval = 40 };
    readonly ToolTip tip = new ToolTip();
    readonly string posFile = Path.Combine(JarvisLauncher.DataDir, "bulle-position.txt");
    readonly int size;
    Point downAt, startLoc;
    bool mouseDown, dragging;

    public Bubble()
    {
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        Text = "Jarvis";
        using (var g = CreateGraphics()) size = (int)(92 * g.DpiX / 96f);
        Size = new Size(size, size);

        var menu = new ContextMenuStrip();
        menu.Items.Add(JarvisLauncher.L("Ouvrir Jarvis", "Open Jarvis"), null, (s, e) => { if (OpenRequested != null) OpenRequested(); });
        menu.Items.Add(JarvisLauncher.L("Assistant sur la fenêtre (Ctrl + clic)", "Assistant on the window (Ctrl + click)"), null, (s, e) => { if (AssistantRequested != null) AssistantRequested(); });
        menu.Items.Add(JarvisLauncher.L("Masquer la petite sphère", "Hide the small sphere"), null, (s, e) => { if (HideRequested != null) HideRequested(); });
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(JarvisLauncher.L("Quitter Jarvis", "Quit Jarvis"), null, (s, e) => { if (QuitRequested != null) QuitRequested(); });
        ContextMenuStrip = menu;
        tip.SetToolTip(this, JarvisLauncher.L("Jarvis — cliquez pour ouvrir, Ctrl + clic pour l'Assistant, glissez pour déplacer", "Jarvis — click to open, Ctrl + click for the Assistant, drag to move"));
        spinTimer.Tick += (s, e) =>
        {
            if (!Visible || Win.ReducedMotion) return;
            angle += 0.045f;
            if (angle > (float)(Math.PI * 2)) angle -= (float)(Math.PI * 2);
            Redraw();
        };

    }

    protected override CreateParams CreateParams
    {
        get
        {
            var cp = base.CreateParams;
            cp.ExStyle |= 0x80000 /*LAYERED*/ | 0x80 /*TOOLWINDOW*/ | 0x8 /*TOPMOST*/ | 0x08000000 /*NOACTIVATE*/;
            return cp;
        }
    }
    protected override bool ShowWithoutActivation { get { return true; } }

    public void ShowBubble()
    {
        Location = LoadPosition();
        Show();
        KeepOnTop();
        Render();
    }

    public new void Hide()
    {
        base.Hide();
    }

    // The point the Assistant opens next to: the sphere's current place, or the saved one while it is hidden (#443).
    public Point AssistantAnchor()
    {
        Point p = Visible ? Location : LoadPosition();
        return new Point(p.X, p.Y + Height / 2);
    }

    public bool Spinning
    {
        get { return spinning; }
        set
        {
            if (value == spinning) return;
            spinning = value;
            Sync();
        }
    }

    // Continuous dictation: other colours and a pulsing ring, so the user can tell the mic is open.
    public bool Dictating
    {
        get { return dictating; }
        set
        {
            if (value == dictating) return;
            dictating = value;
            Sync();
        }
    }

    void Sync()
    {
        string txt = dictating ? JarvisLauncher.L("Dictée continue — appuyez sur Ctrl + Windows pour arrêter", "Continuous dictation — press Ctrl + Windows to stop")
            : spinning ? JarvisLauncher.L("Jarvis enregistre la réunion — cliquez pour ouvrir", "Jarvis is recording the meeting — click to open")
            : JarvisLauncher.L("Jarvis — cliquez pour ouvrir, Ctrl + clic pour l'Assistant, glissez pour déplacer", "Jarvis — click to open, Ctrl + click for the Assistant, drag to move");
        tip.SetToolTip(this, txt);
        if (spinning || dictating) spinTimer.Start();
        else { spinTimer.Stop(); angle = 0.6f; Redraw(); }
    }

    void Redraw()
    {
        if (!IsHandleCreated || !Visible) return;
        var old = background;
        background = MakeBackground();
        if (old != null) old.Dispose();
        Win.ApplyLayered(this, background);
    }

    public void KeepOnTop()
    {
        Win.SetWindowPos(Handle, (IntPtr)(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 /*NOSIZE|NOMOVE|NOACTIVATE*/);
    }

    Point LoadPosition()
    {
        Point p;
        try
        {
            var parts = File.ReadAllText(posFile).Split(',');
            p = new Point(int.Parse(parts[0]), int.Parse(parts[1]));
        }
        catch
        {
            var wa = Screen.PrimaryScreen.WorkingArea;
            p = new Point(wa.Right - size - 24, wa.Bottom - size - 24);
        }
        return Clamp(p);
    }

    Point Clamp(Point p)
    {
        var wa = Screen.FromPoint(new Point(p.X + size / 2, p.Y + size / 2)).WorkingArea;
        return new Point(Math.Max(wa.Left, Math.Min(p.X, wa.Right - size)), Math.Max(wa.Top, Math.Min(p.Y, wa.Bottom - size)));
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left) return;
        mouseDown = true;
        dragging = false;
        downAt = Cursor.Position;
        startLoc = Location;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        if (!mouseDown) return;
        var c = Cursor.Position;
        if (!dragging && (Math.Abs(c.X - downAt.X) > 4 || Math.Abs(c.Y - downAt.Y) > 4)) dragging = true;
        if (dragging)
        {
            Location = Clamp(new Point(startLoc.X + c.X - downAt.X, startLoc.Y + c.Y - downAt.Y));
            Render();
        }
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left || !mouseDown) return;
        mouseDown = false;
        if (dragging)
        {
            dragging = false;
            try { File.WriteAllText(posFile, Location.X + "," + Location.Y); } catch { }
        }
        else if ((Control.ModifierKeys & Keys.Control) == Keys.Control) { if (AssistantRequested != null) AssistantRequested(); }
        else if (OpenRequested != null) OpenRequested();
    }

    Bitmap MakeBackground()
    {
        return SphereArt.Make(size, angle, dictating ? SphereArt.Continuous : SphereArt.Normal, 0);
    }

    void Render()
    {
        if (!IsHandleCreated || !Visible) return;
        if (background == null) background = MakeBackground();
        Win.ApplyLayered(this, background);
    }
}

// The sphere drawing shared by the floating bubble and the sphere next to the text cursor.
static class SphereArt
{
    public const int Normal = 0, Continuous = 1, Transcribing = 2, Error = 3;
    static readonly float[][] pts = Build();

    static float[][] Build()
    {
        int n = 220;
        var p = new float[n][];
        double golden = Math.PI * (3 - Math.Sqrt(5));
        for (int i = 0; i < n; i++)
        {
            double y = 1 - (i / (double)(n - 1)) * 2, r = Math.Sqrt(1 - y * y), th = golden * i;
            p[i] = new[] { (float)(Math.Cos(th) * r), (float)y, (float)(Math.Sin(th) * r) };
        }
        return p;
    }

    // look: Normal, Continuous (green, pulsing ring), Transcribing (turning arc) or Error (red).
    // level (0 to 1) swells the sphere and its ring with the voice.
    public static Bitmap Make(int size, float angle, int look, float level)
    {
        var bmp = new Bitmap(size, size, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp))
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(Color.Transparent);
            float s = size;
            // A nearly invisible disc (alpha 1/255) keeps the space between petals clickable.
            using (var b = new SolidBrush(Color.FromArgb(1, 255, 255, 255)))
                g.FillEllipse(b, s * 0.08f, s * 0.08f, s * 0.84f, s * 0.84f);

            float R = s * (0.36f - 0.06f * level), cx = s / 2, cy = s / 2;
            float ringW = Math.Max(2f, s * 0.035f);
            if (look == Continuous)
            {
                float pulse = 0.5f + 0.5f * (float)Math.Sin(angle * 6);
                using (var pen = new Pen(Color.FromArgb((int)(90 + 140 * pulse), 38, 198, 160), ringW))
                    g.DrawEllipse(pen, s * 0.04f, s * 0.04f, s * 0.92f, s * 0.92f);
            }
            else if (look == Transcribing)
            {
                using (var pen = new Pen(Color.FromArgb(220, 176, 76, 214), ringW))
                    g.DrawArc(pen, s * 0.04f, s * 0.04f, s * 0.92f, s * 0.92f, angle * 180f / (float)Math.PI * 4, 100);
            }
            else if (look == Error)
            {
                using (var pen = new Pen(Color.FromArgb(230, 226, 60, 60), ringW))
                    g.DrawEllipse(pen, s * 0.04f, s * 0.04f, s * 0.92f, s * 0.92f);
            }
            else if (level > 0.02f)
            {
                using (var pen = new Pen(Color.FromArgb((int)(60 + 160 * level), 176, 76, 214), ringW * (0.6f + level)))
                    g.DrawEllipse(pen, s * 0.04f + s * 0.03f * (1 - level), s * 0.04f + s * 0.03f * (1 - level), s * (0.92f - 0.06f * (1 - level)), s * (0.92f - 0.06f * (1 - level)));
            }
            float rotY = angle, rotX = 0.38f;
            float cosY = (float)Math.Cos(rotY), sinY = (float)Math.Sin(rotY), cosX = (float)Math.Cos(rotX), sinX = (float)Math.Sin(rotX);
            var items = new System.Collections.Generic.List<float[]>();
            foreach (var p in pts)
            {
                float x = p[0], y = p[1], z = p[2];
                float rx = x * cosY + z * sinY, rz = -x * sinY + z * cosY;
                float ry = y * cosX - rz * sinX, rz2 = y * sinX + rz * cosX;
                float persp = 1 / (1 + rz2 / 3.2f);
                items.Add(new[] { rx * persp, ry * persp, rz2, persp });
            }
            items.Sort((a, b) => b[2].CompareTo(a[2]));
            float petal = R * 0.075f * (1 + 0.5f * level);
            using (var brush = new SolidBrush(Color.Black))
                foreach (var it in items)
                {
                    float ux = it[0], uy = it[1];
                    float front = Math.Min(1, Math.Max(0, 0.5f - it[2] / 2));
                    float rim = Math.Min(1, (float)Math.Sqrt(ux * ux + uy * uy));
                    float len = petal * it[3] * (0.4f + 0.8f * rim);
                    float wid = Math.Max(0.6f, len * 0.34f * (0.55f + 0.45f * Math.Abs(it[2])));
                    int alpha = (int)(255 * (0.12f + 0.88f * front) * (0.25f + 0.75f * rim * rim));
                    brush.Color = Grad(0.5 + 0.7 * (ux - uy) / 2, Math.Max(0, Math.Min(255, alpha)), look);
                    var st = g.Save();
                    g.TranslateTransform(cx + ux * R, cy + uy * R);
                    g.RotateTransform((float)(Math.Atan2(uy, ux) * 180 / Math.PI));
                    g.FillEllipse(brush, -len, -wid, 2 * len, 2 * wid);
                    g.Restore(st);
                }
        }
        return bmp;
    }

    static Color Grad(double t, int alpha, int look)
    {
        double[] stops = { 0, 0.45, 0.72, 1 };
        int[,] cols = { { 108, 63, 232 }, { 176, 76, 214 }, { 236, 96, 142 }, { 255, 146, 64 } };
        if (look == Continuous) cols = new int[,] { { 20, 120, 150 }, { 30, 170, 170 }, { 38, 198, 160 }, { 150, 230, 120 } };
        else if (look == Error) cols = new int[,] { { 150, 30, 50 }, { 200, 50, 60 }, { 230, 80, 70 }, { 255, 140, 90 } };
        t = Math.Max(0, Math.Min(1, t));
        for (int i = 1; i < 4; i++)
            if (t <= stops[i])
            {
                double k = (t - stops[i - 1]) / (stops[i] - stops[i - 1]);
                return Color.FromArgb(alpha,
                    (int)(cols[i - 1, 0] + (cols[i, 0] - cols[i - 1, 0]) * k),
                    (int)(cols[i - 1, 1] + (cols[i, 1] - cols[i - 1, 1]) * k),
                    (int)(cols[i - 1, 2] + (cols[i, 2] - cols[i - 1, 2]) * k));
            }
        return Color.FromArgb(alpha, 255, 146, 64);
    }
}

// Entry points for the sphere next to the text cursor: safe from any thread, silent when the option is off.
static class CaretUi
{
    public static volatile bool Enabled = true;
    public static CaretSphere Instance;

    static void Run(Action<CaretSphere> a)
    {
        var s = Instance;
        if (!Enabled || s == null) return;
        s.Post(() => a(s));
    }

    public static void Begin(bool continuous) { Run(s => s.Begin(continuous)); }
    public static void Release() { Run(s => s.Release()); }
    public static void Done() { Run(s => s.Done()); }
    public static void Fail(string kind) { Run(s => s.Fail(kind)); }

    public static void Level(object v)
    {
        var s = Instance;
        if (!Enabled || s == null) return;
        try { s.SetLevel(Convert.ToSingle(v)); } catch { }
    }
}

// A small sphere that follows the text cursor of the app receiving the dictation. It never takes the focus:
// no-activate and click-through styles, shown without activation, moved with SWP_NOACTIVATE.
class CaretSphere : Form
{
    public event Action<string> ErrorClicked;
    enum St { Hidden, Hold, Continuous, Transcribing, Error }
    St state = St.Hidden;
    string errorKind = "";
    DateTime since = DateTime.UtcNow;
    float angle, level;
    volatile float levelIn;
    long levelAt;
    Bitmap frame;
    PointF pos;
    bool placed;
    Point target;
    int width;
    readonly int size;
    readonly float scale;
    readonly System.Windows.Forms.Timer anim = new System.Windows.Forms.Timer { Interval = 40 };
    readonly System.Windows.Forms.Timer follow = new System.Windows.Forms.Timer { Interval = 100 };

    public CaretSphere()
    {
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        Text = "Jarvis";
        using (var g = CreateGraphics()) scale = g.DpiX / 96f;
        size = (int)(34 * scale);
        width = size;
        Size = new Size(size, size);
        anim.Tick += (s, e) => Animate();
        follow.Tick += (s, e) => Follow();
    }

    protected override CreateParams CreateParams
    {
        get
        {
            var cp = base.CreateParams;
            cp.ExStyle |= 0x80000 /*LAYERED*/ | 0x80 /*TOOLWINDOW*/ | 0x8 /*TOPMOST*/ | 0x08000000 /*NOACTIVATE*/ | 0x20 /*TRANSPARENT*/;
            return cp;
        }
    }
    protected override bool ShowWithoutActivation { get { return true; } }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x21 /*WM_MOUSEACTIVATE*/) { m.Result = (IntPtr)3 /*MA_NOACTIVATE*/; return; }
        base.WndProc(ref m);
    }

    [DllImport("user32.dll", EntryPoint = "GetWindowLong")] static extern int GetStyle(IntPtr h, int index);
    [DllImport("user32.dll", EntryPoint = "SetWindowLong")] static extern int SetStyle(IntPtr h, int index, int value);

    // Click-through except while the error is shown.
    void SetClickable(bool on)
    {
        if (!IsHandleCreated) return;
        int ex = GetStyle(Handle, -20);
        SetStyle(Handle, -20, on ? ex & ~0x20 : ex | 0x20);
    }

    public void Post(Action a)
    {
        try { if (IsHandleCreated) BeginInvoke(a); } catch { }
    }

    public void SetLevel(float v)
    {
        levelIn = v;
        levelAt = DateTime.UtcNow.Ticks;
    }

    public void Begin(bool continuous)
    {
        CaretLocator.Reset();
        state = continuous ? St.Continuous : St.Hold;
        since = DateTime.UtcNow;
        level = 0;
        ShowNow();
    }

    public void Release()
    {
        if (state != St.Hold && state != St.Continuous) return;
        state = St.Transcribing;
        since = DateTime.UtcNow;
    }

    public void Done()
    {
        if (state == St.Hold || state == St.Continuous || state == St.Transcribing) HideNow();
    }

    public void Fail(string kind)
    {
        state = St.Error;
        errorKind = kind;
        since = DateTime.UtcNow;
        SetClickable(true);
        ShowNow();
    }

    public void HideNow()
    {
        state = St.Hidden;
        anim.Stop();
        follow.Stop();
        SetClickable(false);
        placed = false;
        width = size;
        base.Hide();
    }

    void ShowNow()
    {
        if (!anim.Enabled) { anim.Start(); follow.Start(); }
        Follow();
        if (!placed) { pos = target; placed = true; }
        Location = Point.Round(pos);
        if (!Visible) Show();
        Win.SetWindowPos(Handle, (IntPtr)(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 /*NOSIZE|NOMOVE|NOACTIVATE*/);
        Redraw();
    }

    string ErrorText()
    {
        return errorKind == "mic" ? JarvisLauncher.L("Micro indisponible — cliquez pour ouvrir Jarvis", "Mic unavailable — click to open Jarvis")
            : JarvisLauncher.L("Dictée impossible — cliquez : réglages de l'IA", "Dictation failed — click for AI settings");
    }

    void Follow()
    {
        if (state == St.Hidden) return;
        double age = (DateTime.UtcNow - since).TotalSeconds;
        // A release or a stop the page never answered must not leave the sphere on screen.
        if (state == St.Hold && !HotkeyWatcher.HoldActive && age > 0.6) Release();
        else if (state == St.Continuous && !HotkeyWatcher.ContinuousActive && age > 0.6) Release();
        if ((state == St.Transcribing && age > 30) || (state == St.Error && age > 8)) { HideNow(); return; }

        IntPtr fg = Win.GetForegroundWindow();
        IntPtr t = Dictation.TargetFor(fg);
        if (t == IntPtr.Zero) t = Dictation.CurrentTarget;
        Rectangle caret = Rectangle.Empty;
        bool hasCaret = t != IntPtr.Zero && CaretLocator.TryGet(t, out caret);
        Point m = Cursor.Position;
        int w = state == St.Error ? width : size;
        int gap = (int)(6 * scale);
        Point p = hasCaret ? new Point(caret.Right + gap, caret.Top + (caret.Height - size) / 2) : new Point(m.X + (int)(16 * scale), m.Y + (int)(18 * scale));
        var wa = Screen.FromPoint(hasCaret ? new Point(caret.Left, caret.Top) : m).WorkingArea;
        if (p.X + w > wa.Right) p.X = (hasCaret ? caret.Left - gap : m.X - (int)(8 * scale)) - w;
        if (p.Y + size > wa.Bottom) p.Y = (hasCaret ? caret.Top : m.Y) - size;
        target = new Point(Math.Max(wa.Left, Math.Min(p.X, wa.Right - w)), Math.Max(wa.Top, Math.Min(p.Y, wa.Bottom - size)));
    }

    void Animate()
    {
        if (state == St.Hidden) return;
        bool still = Win.ReducedMotion;
        if (!still) angle += state == St.Transcribing ? 0.09f : 0.045f;
        if (angle > (float)(Math.PI * 2)) angle -= (float)(Math.PI * 2);

        float inc = levelIn;
        levelIn = 0;
        level = Math.Max(inc, level * 0.82f);
        bool voiceState = state == St.Hold || state == St.Continuous;
        // Engines that report no volume (Chrome recognition) still get a gentle breathing.
        if (voiceState && (DateTime.UtcNow.Ticks - levelAt) > 4000000) level = Math.Max(level, 0.12f + 0.08f * (float)Math.Sin(angle * 3));
        if (!voiceState || still) level = 0;

        float dx = target.X - pos.X, dy = target.Y - pos.Y;
        if (Math.Abs(dx) < 1 && Math.Abs(dy) < 1) pos = target;
        else pos = new PointF(pos.X + dx * 0.45f, pos.Y + dy * 0.45f);
        var np = Point.Round(pos);
        if (np != Location) Location = np;
        Redraw();
    }

    void Redraw()
    {
        if (!IsHandleCreated || !Visible) return;
        int look = state == St.Continuous ? SphereArt.Continuous : state == St.Transcribing ? SphereArt.Transcribing : state == St.Error ? SphereArt.Error : SphereArt.Normal;
        var old = frame;
        using (var ball = SphereArt.Make(size, angle, look, level))
            frame = state == St.Error ? WithLabel(ball) : (Bitmap)ball.Clone();
        width = frame.Width;
        Win.ApplyLayered(this, frame);
        if (old != null) old.Dispose();
    }

    Bitmap WithLabel(Bitmap ball)
    {
        string text = ErrorText();
        using (var font = new Font("Segoe UI", 12f * scale, FontStyle.Regular, GraphicsUnit.Pixel))
        using (var probe = new Bitmap(1, 1))
        using (var g0 = Graphics.FromImage(probe))
        {
            SizeF ts = g0.MeasureString(text, font);
            int pad = (int)(8 * scale), tw = (int)Math.Ceiling(ts.Width), th = (int)Math.Ceiling(ts.Height);
            var bmp = new Bitmap(size + tw + 2 * pad, size, PixelFormat.Format32bppArgb);
            using (var g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
                g.Clear(Color.Transparent);
                float top = (size - th - 6 * scale) / 2;
                using (var b = new SolidBrush(Color.FromArgb(235, 28, 28, 38)))
                    g.FillRectangle(b, size - 4 * scale, top, tw + 2 * pad + 4 * scale, th + 6 * scale);
                g.DrawImage(ball, 0, 0);
                using (var b = new SolidBrush(Color.White))
                    g.DrawString(text, font, b, size + pad - 2 * scale, top + 3 * scale);
            }
            return bmp;
        }
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left || state != St.Error) return;
        string kind = errorKind;
        HideNow();
        if (ErrorClicked != null) ErrorClicked(kind);
    }
}

// Finds the text cursor of a window: the Win32 caret first, then UI Automation (browsers, Word, Notion), off the UI thread.
static class CaretLocator
{
    [StructLayout(LayoutKind.Sequential)] struct CRECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct CPOINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)]
    struct GUITHREADINFO
    {
        public int cbSize, flags;
        public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret;
        public CRECT rcCaret;
    }
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint threadId, ref GUITHREADINFO info);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref CPOINT p);

    static readonly object sync = new object();
    static Rectangle uiaRect;
    static IntPtr uiaWindow;
    static int uiaAt, uiaStarted, uiaLastKick;
    static bool uiaOk;
    static volatile bool uiaBusy;

    public static void Reset()
    {
        lock (sync) { uiaOk = false; uiaWindow = IntPtr.Zero; }
    }

    public static bool TryGet(IntPtr window, out Rectangle rect)
    {
        rect = Rectangle.Empty;
        try
        {
            uint pid;
            uint tid = GetWindowThreadProcessId(window, out pid);
            var info = new GUITHREADINFO();
            info.cbSize = Marshal.SizeOf(typeof(GUITHREADINFO));
            if (tid != 0 && GetGUIThreadInfo(tid, ref info) && info.hwndCaret != IntPtr.Zero)
            {
                var a = new CPOINT { X = info.rcCaret.Left, Y = info.rcCaret.Top };
                var b = new CPOINT { X = info.rcCaret.Right, Y = info.rcCaret.Bottom };
                if (ClientToScreen(info.hwndCaret, ref a) && ClientToScreen(info.hwndCaret, ref b) && b.Y > a.Y && b.Y - a.Y < 400)
                {
                    rect = new Rectangle(a.X, a.Y, Math.Max(0, b.X - a.X), b.Y - a.Y);
                    return true;
                }
            }
        }
        catch { }

        int now = Environment.TickCount;
        bool fresh;
        lock (sync)
        {
            fresh = uiaOk && uiaWindow == window && now - uiaAt < 2000;
            if (fresh) rect = uiaRect;
        }
        if (now - uiaLastKick > 250) { uiaLastKick = now; KickUia(window); }
        return fresh;
    }

    static void KickUia(IntPtr window)
    {
        int now = Environment.TickCount;
        // A call stuck in a frozen app is abandoned after 5 seconds.
        if (uiaBusy && now - uiaStarted < 5000) return;
        uiaBusy = true;
        uiaStarted = now;
        new Thread(() =>
        {
            try
            {
                Rectangle r;
                bool ok = QueryUia(window, out r);
                lock (sync)
                {
                    uiaOk = ok;
                    uiaWindow = window;
                    uiaAt = Environment.TickCount;
                    if (ok) uiaRect = r;
                }
            }
            catch { lock (sync) { uiaOk = false; } }
            finally { uiaBusy = false; }
        }) { IsBackground = true, Name = "curseur-uia" }.Start();
    }

    static bool QueryUia(IntPtr window, out Rectangle rect)
    {
        rect = Rectangle.Empty;
        var el = System.Windows.Automation.AutomationElement.FocusedElement;
        if (el == null || (uint)el.Current.ProcessId != Win.WindowPid(window)) return false;
        object pattern;
        if (!el.TryGetCurrentPattern(System.Windows.Automation.TextPattern.Pattern, out pattern)) return false;
        var sel = ((System.Windows.Automation.TextPattern)pattern).GetSelection();
        if (sel == null || sel.Length == 0) return false;
        var range = sel[0];
        var rects = range.GetBoundingRectangles();
        bool collapsed = rects.Length == 0;
        if (collapsed)
        {
            // An empty selection is a caret: the box of the next character starts where it is.
            var next = range.Clone();
            next.ExpandToEnclosingUnit(System.Windows.Automation.Text.TextUnit.Character);
            rects = next.GetBoundingRectangles();
        }
        if (rects.Length == 0) return false;
        var r = rects[collapsed ? 0 : rects.Length - 1];
        if (r.Height <= 0 || r.Height > 400 || double.IsInfinity(r.Top) || double.IsInfinity(r.Left)) return false;
        rect = new Rectangle((int)(collapsed ? r.Left : r.Right), (int)r.Top, 0, (int)r.Height);
        return true;
    }
}

// One shortcut of raccourcis.json: keys held together, or for a double press the other keys held and Trigger pressed twice.
class Shortcut
{
    public HashSet<int> Keys = new HashSet<int>();
    public int Trigger;
    public bool Double;
    public int Key;          // the one key that is not Ctrl, Alt, Shift or Windows, 0 if none (it is kept from the app)
    public int Mods;         // HotkeyWatcher.ModBit of each modifier
    public bool Masks;       // holds Windows or Alt, whose release alone opens the Start menu or a menu bar

    public bool Is(HashSet<int> down) { return down.SetEquals(Keys); }

    // "Ctrl+Win", "Ctrl+Win+Win" (double press), "Ctrl+Alt+J", "F9". Returns null if a key is unknown.
    public static Shortcut Parse(string s)
    {
        if (string.IsNullOrEmpty(s)) return null;
        var sc = new Shortcut();
        string[] parts = s.Split('+');
        int last = 0;
        for (int i = 0; i < parts.Length; i++)
        {
            int vk = TokenVk(parts[i].Trim());
            if (vk == 0) return null;
            if (sc.Keys.Contains(vk))
            {
                if (i != parts.Length - 1 || vk != last) return null;
                sc.Double = true;
            }
            sc.Keys.Add(vk);
            last = vk;
        }
        sc.Trigger = last;
        foreach (int k in sc.Keys)
        {
            int bit = HotkeyWatcher.ModBit(k);
            if (bit == 0) sc.Key = k; else sc.Mods |= bit;
        }
        sc.Masks = sc.Keys.Contains(0x5B) || sc.Keys.Contains(0x12);
        return sc;
    }

    static int TokenVk(string t)
    {
        switch (t)
        {
            case "Ctrl": return 0x11;
            case "Alt": return 0x12;
            case "Shift": return 0x10;
            case "Win": return 0x5B;
            case "Space": return 0x20;
        }
        if (t.Length == 1 && t[0] >= 'A' && t[0] <= 'Z') return t[0];
        if (t.Length == 1 && t[0] >= '0' && t[0] <= '9') return t[0];
        int n;
        if (t.Length >= 2 && t[0] == 'F' && int.TryParse(t.Substring(1), out n) && n >= 1 && n <= 24) return 0x70 + n - 1;
        return 0;
    }
}

class HotkeyWatcher
{
    const int VK_LWIN = 0x5B, VK_RWIN = 0x5C, VK_CONTROL = 0x11, VK_SHIFT = 0x10, VK_MENU = 0x12;
    const int HoldDelayMs = 250;
    const int DoubleTapMs = 450;
    static readonly string ConfigFile = Path.Combine(JarvisLauncher.DataDir, "raccourcis.json");

    struct KeyEvt { public int Vk; public bool Down; }

    readonly Action openWindow;
    readonly Action openWindowHidden;
    readonly Action<Action> onUi;
    readonly BlockingCollection<KeyEvt> keys = new BlockingCollection<KeyEvt>(1024);
    readonly BlockingCollection<string> outbox = new BlockingCollection<string>();
    Win.LowLevelKeyboardProc proc;   // Keep a reference, or the garbage collector frees the hook delegate.
    IntPtr hook = IntPtr.Zero;

    // Read by the hook thread to keep a shortcut's letter or F key from the app in front.
    static volatile Shortcut[] swallowable = new Shortcut[0];
    static volatile int swallowedVk;

    // talk / handsfree: dictation (hold, continuous); dialog / dialogfree: talking to Jarvis in Dialogue (#349).
    Shortcut talk, handsfree, dialog, dialogfree, assistant;
    DateTime configStamp = DateTime.MinValue, configCheckedAt = DateTime.MinValue;
    DateTime missionEscAt = DateTime.MinValue;   // first Escape of a double Escape during a mission (#529)
    string configError;

    // Normalised keys held now (left and right Ctrl are both 0x11, both Windows keys 0x5B…).
    readonly HashSet<int> down = new HashSet<int>();
    Shortcut combo;          // the shortcut whose keys were all pressed last, until one of them is released
    Shortcut armed;          // hold shortcut waiting for HoldDelayMs
    Shortcut holding;        // hold shortcut in progress
    bool used;               // another key was pressed with these: a Windows or app shortcut, not Jarvis
    DateTime continuousSince = DateTime.MinValue;

    // State shared with the bubble and the server events. "continuous-dictation-on/off" go out on every change.
    // Continuous dictation: started by the hands-free shortcut outside Dialog, stopped only by the next talk or hands-free press.
    public static volatile bool ContinuousActive;
    // A talk or assistant hold is in progress (push to talk, dictation, or a question about the screen).
    public static volatile bool HoldActive;
    // The view the page shows ("dialog" or "notes"), pushed by the server: the launcher cannot see inside the page.
    public static volatile string PageView = "dialog";
    // The page is recording a new shortcut: keys must reach it without starting anything (ticks, UTC).
    static long pausedUntil;
    DateTime armedAt, lastTapAt = DateTime.MinValue, focusAt = DateTime.MaxValue;
    DateTime lastEventAt = DateTime.UtcNow, lastSyncAt = DateTime.UtcNow;

    public HotkeyWatcher(Action openWindow, Action openWindowHidden, Action<Action> onUi)
    {
        this.openWindow = openWindow;
        this.openWindowHidden = openWindowHidden;
        this.onUi = onUi;
        LoadConfig();
    }

    public static void Pause(bool on)
    {
        Interlocked.Exchange(ref pausedUntil, on ? DateTime.UtcNow.AddSeconds(30).Ticks : 0);
    }

    static bool Paused { get { return DateTime.UtcNow.Ticks < Interlocked.Read(ref pausedUntil); } }

    public static int ModBit(int vk)
    {
        if (vk == VK_CONTROL) return 1;
        if (vk == VK_MENU) return 2;
        if (vk == VK_SHIFT) return 4;
        if (vk == VK_LWIN) return 8;
        return 0;
    }

    static int Norm(int vk)
    {
        if (vk == 0xA2 || vk == 0xA3) return VK_CONTROL;
        if (vk == 0xA0 || vk == 0xA1) return VK_SHIFT;
        if (vk == 0xA4 || vk == 0xA5) return VK_MENU;
        if (vk == VK_RWIN) return VK_LWIN;
        return vk;
    }

    void LoadConfig()
    {
        var d = new Dictionary<string, object>();
        DateTime stamp = DateTime.MinValue;
        bool failed = false;
        try
        {
            if (File.Exists(ConfigFile))
            {
                stamp = File.GetLastWriteTimeUtc(ConfigFile);
                d = new System.Web.Script.Serialization.JavaScriptSerializer().DeserializeObject(File.ReadAllText(ConfigFile, Encoding.UTF8)) as Dictionary<string, object> ?? d;
            }
        }
        catch (Exception e)
        {
            // Being written, or edited by hand: keep the current shortcuts and read it again in a second.
            if (configError != e.Message) JarvisLauncher.Log("Raccourcis (lecture) : " + e.Message);
            configError = e.Message;
            failed = true;
            if (talk != null) return;
        }
        if (!failed) { configError = null; configStamp = stamp; }
        talk = Read(d, "talk", "Ctrl+Win", false);
        handsfree = Read(d, "handsfree", "Ctrl+Win+Win", true);
        dialog = Read(d, "dialog", "Ctrl+Space", true);
        dialogfree = Read(d, "dialogfree", "Ctrl+Space+Space", true);
        assistant = Read(d, "assistant", "Alt+Win", true);
        var list = new List<Shortcut>();
        foreach (var s in All()) if (s != null && s.Key != 0) list.Add(s);
        swallowable = list.ToArray();
        armed = holding = null;
        combo = null;
    }

    Shortcut[] All() { return new[] { talk, dialog, assistant, handsfree, dialogfree }; }

    // An empty value turns the shortcut off; a missing or unreadable one gives the default.
    static Shortcut Read(Dictionary<string, object> d, string name, string def, bool canBeOff)
    {
        if (!d.ContainsKey(name) || !(d[name] is string)) return Shortcut.Parse(def);
        string v = (string)d[name];
        if (v.Length == 0 && canBeOff) return null;
        return Shortcut.Parse(v) ?? Shortcut.Parse(def);
    }

    void CheckConfig(DateTime now)
    {
        if ((now - configCheckedAt).TotalMilliseconds < 1000) return;
        configCheckedAt = now;
        DateTime stamp = DateTime.MinValue;
        try { if (File.Exists(ConfigFile)) stamp = File.GetLastWriteTimeUtc(ConfigFile); } catch { return; }
        if (stamp != configStamp) LoadConfig();
    }

    public void Start()
    {
        new Thread(() =>
        {
            proc = HookProc;
            InstallHook();
            if (hook == IntPtr.Zero) JarvisLauncher.Log("Raccourcis indisponibles (hook refusé).");
            // Windows silently drops the hook (sleep, lock screen, slow PC), so reinstall it regularly.
            var rearm = new System.Windows.Forms.Timer { Interval = 60000 };
            rearm.Tick += (s, e) => InstallHook();
            rearm.Start();
            Application.Run(); // The hook needs a message loop on its thread.
        }) { IsBackground = true, Name = "clavier" }.Start();

        new Thread(DecisionLoop) { IsBackground = true, Name = "raccourcis" }.Start();

        new Thread(() =>
        {
            foreach (var action in outbox.GetConsumingEnumerable()) Net.PostHotkey(action);
        }) { IsBackground = true, Name = "envoi" }.Start();
    }

    void InstallHook()
    {
        try
        {
            IntPtr fresh;
            using (var cur = Process.GetCurrentProcess())
            using (var mod = cur.MainModule)
                fresh = Win.SetWindowsHookEx(13 /*WH_KEYBOARD_LL*/, proc, Win.GetModuleHandle(mod.ModuleName), 0);
            if (fresh == IntPtr.Zero) return;
            IntPtr old = hook;
            hook = fresh;
            if (old != IntPtr.Zero) Win.UnhookWindowsHookEx(old);
        }
        catch (Exception e) { JarvisLauncher.Log("Raccourcis (réinstallation) : " + e.Message); }
    }

    IntPtr HookProc(int nCode, IntPtr wParam, IntPtr lParam)
    {
        bool swallow = false;
        if (nCode >= 0)
        {
            try
            {
                var kb = (Win.KBDLLHOOKSTRUCT)Marshal.PtrToStructure(lParam, typeof(Win.KBDLLHOOKSTRUCT));
                if (kb.dwExtraInfo != Win.Marker)
                {
                    int msg = wParam.ToInt32();
                    bool down = msg == 0x100 || msg == 0x104, up = msg == 0x101 || msg == 0x105;
                    if (down || up)
                    {
                        // double Escape stops a running mission (#529), from any window
                        if (down && kb.vkCode == 0x1B && Actions.MissionActive)
                        {
                            DateTime now = DateTime.UtcNow;
                            if ((now - missionEscAt).TotalMilliseconds < 600) { missionEscAt = DateTime.MinValue; Actions.StopMission("echap"); }
                            else missionEscAt = now;
                        }
                        keys.TryAdd(new KeyEvt { Vk = (int)kb.vkCode, Down = down });
                        swallow = Swallow((int)kb.vkCode, down);
                    }
                }
            }
            catch { }
        }
        if (swallow) return (IntPtr)1;
        return Win.CallNextHookEx(hook, nCode, wParam, lParam);
    }

    // A shortcut's letter, digit, Space or F key must not also type into the app in front. Kept short: it runs on every keystroke.
    static bool Swallow(int vk, bool isDown)
    {
        if (!isDown)
        {
            if (swallowedVk != 0 && vk == swallowedVk) { swallowedVk = 0; return true; }
            return false;
        }
        if (vk == swallowedVk) return true;   // auto-repeat
        if (Paused) return false;
        var list = swallowable;
        if (list.Length == 0 || ModBit(Norm(vk)) != 0) return false;
        int mods = (Pressed(VK_CONTROL) ? 1 : 0) | (Pressed(VK_MENU) ? 2 : 0) | (Pressed(VK_SHIFT) ? 4 : 0) | (Pressed(VK_LWIN) || Pressed(VK_RWIN) ? 8 : 0);
        foreach (var s in list)
        {
            if (s.Key == vk && s.Mods == mods) { swallowedVk = vk; return true; }
        }
        return false;
    }

    void DecisionLoop()
    {
        while (true)
        {
            try
            {
                KeyEvt ev;
                var now = DateTime.UtcNow;
                if (keys.TryTake(out ev, 25))
                {
                    lastEventAt = DateTime.UtcNow;
                    if (ev.Down) OnDown(Norm(ev.Vk)); else OnUp(Norm(ev.Vk));
                }
                else if ((now - lastEventAt).TotalMilliseconds > 300 && (now - lastSyncAt).TotalMilliseconds > 150)
                {
                    // A key-up can be lost (Win+L, admin window, sleep): read the real key state to avoid a stuck key.
                    // A swallowed key never reaches that state, so it is left alone.
                    lastSyncAt = now;
                    foreach (int k in down.ToArray())
                    {
                        if (k == swallowedVk) continue;
                        bool real = k == VK_LWIN ? Pressed(VK_LWIN) || Pressed(VK_RWIN) : Pressed(k);
                        if (!real) OnUp(k);
                    }
                }
                now = DateTime.UtcNow;
                CheckConfig(now);
                if (armed != null && armed.Is(down) && (now - armedAt).TotalMilliseconds >= HoldDelayMs)
                {
                    var s = armed;
                    armed = null;
                    BeginHold(s);
                }
                if (now >= focusAt)
                {
                    focusAt = DateTime.MaxValue;
                    onUi(openWindow);
                }
            }
            catch (Exception e) { JarvisLauncher.Log("Raccourcis : " + e.Message); }
        }
    }

    void BeginHold(Shortcut s)
    {
        holding = s;
        HoldActive = true;
        IntPtr fg = Win.GetForegroundWindow();
        if (s == assistant)
        {
            // The window is captured before Jarvis comes to the front, then the page listens for the question.
            outbox.Add("assistant-start");
            IntPtr target = ScreenGrab.TargetFor(fg);
            ThreadPool.QueueUserWorkItem(_ =>
            {
                ScreenGrab.Capture("assistant", target);
                onUi(openWindow);
            });
            return;
        }
        if (s == dialog)
        {
            // Talking to Jarvis (#349): the Dialogue opens and listens while the keys stay down.
            outbox.Add("ptt-start");
            onUi(openWindow);
            return;
        }
        // Dictation (#347): into the window in front, the Assistant's included, or into the focused field of Jarvis's page.
        IntPtr dictTarget = DictationTarget(fg);
        if (dictTarget != IntPtr.Zero)
        {
            outbox.Add("dictate-start");
            CaretUi.Begin(false);
            onUi(() => Dictation.Begin(dictTarget, openWindowHidden));
        }
        else if (Dictation.IsJarvisWindow(fg))
        {
            outbox.Add("dictate-field");
            outbox.Add("dictate-start");
        }
        else
        {
            // Nowhere to write (desktop, taskbar): talking to Jarvis is the useful thing left.
            outbox.Add("ptt-start");
            onUi(openWindow);
        }
    }

    // The Assistant's window is a dictation target like any app (Dictation.TargetFor leaves it out for the screen captures).
    static IntPtr DictationTarget(IntPtr fg)
    {
        IntPtr t = Dictation.TargetFor(fg);
        if (t == IntPtr.Zero && AssistantWindow.IsAssistant(fg)) t = fg;
        return t;
    }

    static bool Pressed(int vk) { return (Win.GetAsyncKeyState(vk) & 0x8000) != 0; }

    // The shortcut whose keys are exactly those held, hold shortcuts first.
    Shortcut Matching()
    {
        foreach (var s in All()) if (s != null && s.Is(down)) return s;
        return null;
    }

    bool PartOfAny()
    {
        foreach (var s in All()) if (s != null && s.Keys.IsSupersetOf(down)) return true;
        return false;
    }

    void OnDown(int vk)
    {
        if (!down.Add(vk)) return;   // auto-repeat
        if (Paused)
        {
            used = true;
            armed = null;
            if (down.Contains(VK_LWIN)) Win.SendMaskKey();   // the Start menu would cover the settings
            return;
        }
        // Any key added ends a hold in progress (the user went on to a Windows shortcut, Ctrl+Win+→…).
        // Continuous dictation is deliberately not stopped here: the user may type or correct while dictating.
        if (holding != null) EndHold();
        armed = null;
        combo = null;
        var m = Matching();
        if (m == null)
        {
            if (!PartOfAny()) { used = true; lastTapAt = DateTime.MinValue; }
            return;
        }
        combo = m;
        used = false;
        if (m.Masks) Win.SendMaskKey();   // Stops the Start menu (Windows) or a menu bar (Alt) from opening on release.
        // A new talk or hands-free press ends continuous dictation; this press is neither a hold nor a tap.
        if (ContinuousActive && (m == talk || m == handsfree || (handsfree != null && handsfree.Is(down))))
        {
            SetContinuous(false);
            used = true;
            return;
        }
        Shortcut hold = talk != null && talk.Is(down) ? talk : dialog != null && dialog.Is(down) ? dialog : assistant != null && assistant.Is(down) ? assistant : null;
        if (hold != null)
        {
            armed = hold;
            armedAt = DateTime.UtcNow;
        }
    }

    void OnUp(int vk)
    {
        if (!down.Contains(vk)) return;
        var pressed = combo;
        bool wasHold = holding != null;
        down.Remove(vk);
        combo = null;
        armed = null;
        if (wasHold) EndHold();
        if (Paused || used || wasHold || pressed == null)
        {
            lastTapAt = DateTime.MinValue;
            if (down.Count == 0) used = false;
            return;
        }
        bool isHf = handsfree != null && handsfree.Keys.SetEquals(pressed.Keys);
        bool isDf = dialogfree != null && dialogfree.Keys.SetEquals(pressed.Keys);
        // A short press of the dictation or talking keys: it stops hands-free listening on the page.
        if (pressed == talk || pressed == dialog || isHf || isDf) outbox.Add("ctrlwin-tap");
        var now = DateTime.UtcNow;
        Shortcut tap = isHf ? handsfree : isDf ? dialogfree : null;
        if (tap != null)
        {
            Action<DateTime> fire = isHf ? (Action<DateTime>)HandsFree : DialogHandsFree;
            if (!tap.Double) { lastTapAt = DateTime.MinValue; fire(now); }
            else if (vk == tap.Trigger && down.Count == tap.Keys.Count - 1)
            {
                if ((now - lastTapAt).TotalMilliseconds < DoubleTapMs) { lastTapAt = DateTime.MinValue; fire(now); }
                else lastTapAt = now;
            }
            else lastTapAt = DateTime.MinValue;
        }
        else lastTapAt = DateTime.MinValue;
        if (down.Count == 0) used = false;
    }

    // Hands-free listening in the Dialogue (#349): Jarvis opens and listens without the keys held.
    void DialogHandsFree(DateTime now)
    {
        outbox.Add("handsfree-on");
        focusAt = now;
    }

    // Continuous dictation (#347): into the focused field of Jarvis's page, or typed into any other window. Never opens Dialog.
    void HandsFree(DateTime now)
    {
        IntPtr fg = Win.GetForegroundWindow();
        IntPtr target = DictationTarget(fg);
        if (target == IntPtr.Zero && Dictation.IsJarvisWindow(fg))
        {
            outbox.Add("dictate-field");
            SetContinuous(true);
        }
        else
        {
            if (target != IntPtr.Zero)
            {
                SetContinuous(true);
                CaretUi.Begin(true);
                onUi(() => Dictation.Begin(target, openWindowHidden));
            }
        }
    }

    void SetContinuous(bool on)
    {
        if (ContinuousActive == on) return;
        ContinuousActive = on;
        continuousSince = DateTime.UtcNow;
        outbox.Add(on ? "continuous-dictation-on" : "continuous-dictation-off");
        if (!on) CaretUi.Release();
    }

    // Called every second or so: clears a state that would stay on if the page was closed or crashed.
    public void Watchdog()
    {
        if (ContinuousActive && (DateTime.UtcNow - continuousSince).TotalSeconds > 20 && Win.FindJarvisWindow() == IntPtr.Zero)
        {
            SetContinuous(false);
            ThreadPool.QueueUserWorkItem(_ => Dictation.Type("", false));
        }
    }

    // The page says it stopped (reload, closed, engine error): clear the state and give the window back.
    public static void PageStopped()
    {
        if (!ContinuousActive) return;
        ContinuousActive = false;
        ThreadPool.QueueUserWorkItem(_ => Dictation.Type("", false));
    }

    void EndHold()
    {
        armed = null;
        if (holding == null) return;
        holding = null;
        HoldActive = false;
        outbox.Add("ptt-stop");
        CaretUi.Release();
    }
}

// WASAPI loopback captures the speakers without a bot in the call or an external library.

[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorCom { }

[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator
{
    [PreserveSig] int EnumAudioEndpoints(int dataFlow, int stateMask, out IntPtr devices);
    [PreserveSig] int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice device);
}

[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice
{
    [PreserveSig] int Activate(ref Guid iid, int clsCtx, IntPtr activationParams, [MarshalAs(UnmanagedType.IUnknown)] out object iface);
}

[ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioClient
{
    [PreserveSig] int Initialize(int shareMode, int streamFlags, long bufferDuration, long periodicity, IntPtr format, IntPtr sessionGuid);
    [PreserveSig] int GetBufferSize(out uint frames);
    [PreserveSig] int GetStreamLatency(out long latency);
    [PreserveSig] int GetCurrentPadding(out uint padding);
    [PreserveSig] int IsFormatSupported(int shareMode, IntPtr format, out IntPtr closest);
    [PreserveSig] int GetMixFormat(out IntPtr format);
    [PreserveSig] int GetDevicePeriod(out long defaultPeriod, out long minimumPeriod);
    [PreserveSig] int Start();
    [PreserveSig] int Stop();
    [PreserveSig] int Reset();
    [PreserveSig] int SetEventHandle(IntPtr handle);
    [PreserveSig] int GetService(ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object service);
}

[ComImport, Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioCaptureClient
{
    [PreserveSig] int GetBuffer(out IntPtr data, out uint frames, out uint flags, out ulong devicePosition, out ulong qpcPosition);
    [PreserveSig] int ReleaseBuffer(uint frames);
    [PreserveSig] int GetNextPacketSize(out uint frames);
}

class AudioTrack
{
    public const int Rate = 16000;
    public readonly string Name;
    readonly bool loopback;
    readonly object lk = new object();
    List<short> buf = new List<short>(Rate * 70);
    long produced;
    Thread th;
    volatile bool stopping;
    Stopwatch clock;
    public volatile float Level;
    public volatile string Error = "";

    public AudioTrack(string name, bool loopback) { Name = name; this.loopback = loopback; }

    public void Start(Stopwatch clock)
    {
        this.clock = clock;
        th = new Thread(Run) { IsBackground = true, Name = "audio-" + Name };
        th.SetApartmentState(ApartmentState.MTA);
        th.Start();
    }

    public void Stop()
    {
        stopping = true;
        if (th != null) th.Join(3000);
    }

    // Samples waiting to be written.
    public int Count { get { lock (lk) return buf.Count; } }

    // Removes and returns the first n samples (all of them when fewer are waiting).
    public short[] Take(int n)
    {
        lock (lk)
        {
            n = Math.Max(0, Math.Min(n, buf.Count));
            var a = buf.GetRange(0, n).ToArray();
            buf.RemoveRange(0, n);
            return a;
        }
    }

    // Copy of the waiting samples [start, start + len), for the live stream; missing samples count as silence.
    public short[] Copy(int start, int len)
    {
        var a = new short[Math.Max(0, len)];
        lock (lk)
        {
            int n = Math.Max(0, Math.Min(len, buf.Count - start));
            if (n > 0) buf.CopyTo(start, a, 0, n);
        }
        return a;
    }

    // Loudness (RMS, 0 to 1) of the waiting samples [start, start + len); missing samples count as silence.
    public double Rms(int start, int len)
    {
        lock (lk) return MeetingRecorder.Rms(buf, start, len);
    }

    static void Check(int hr, string what)
    {
        if (hr < 0) throw new Exception(what + " (code 0x" + hr.ToString("X8") + ")");
    }

    // One capture session after another until the recording stops (#477): when the default device changes or
    // disappears mid-meeting (0x88890004, AUDCLNT_E_DEVICE_INVALIDATED: headset, Bluetooth, HDMI screen), the track
    // used to die for the rest of the meeting. It now reopens the default device every second, filling the gap
    // with silence so both tracks stay in step with the meeting clock.
    void Run()
    {
        string last = null;
        while (!stopping)
        {
            try { Capture(); return; }
            catch (Exception e)
            {
                if (stopping) return;
                // logged once per kind of failure, not every second
                if (e.Message != last) JarvisLauncher.Log("Audio " + Name + " : " + e.Message + ", nouvel essai chaque seconde");
                last = e.Message;
                Error = e.Message;
                Level = 0;
                for (int k = 0; k < 10 && !stopping; k++) { Thread.Sleep(100); FillSilence(); }
            }
        }
    }

    // Silence up to the meeting clock (minus 100 ms of slack), for the time no device gave any sound.
    void FillSilence()
    {
        long missing = (long)(clock.Elapsed.TotalSeconds * Rate) - produced - Rate / 10;
        if (missing <= 0) return;
        lock (lk) buf.AddRange(new short[missing]);
        produced += missing;
    }

    // One session on the current default device; throws when it fails, returns when the recording stops.
    void Capture()
    {
        IntPtr fmt = IntPtr.Zero;
        IAudioClient ac = null;
        try
        {
            var en = (IMMDeviceEnumerator)new MMDeviceEnumeratorCom();
            IMMDevice dev;
            int hr = en.GetDefaultAudioEndpoint(loopback ? 0 /*speakers*/ : 1 /*mic*/, 0, out dev);
            if (hr < 0 || dev == null) throw new Exception(loopback ? "aucune sortie audio trouvée" : "aucun micro trouvé");
            Guid iidClient = new Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2");
            object o;
            Check(dev.Activate(ref iidClient, 23 /*CLSCTX_ALL*/, IntPtr.Zero, out o), "activation audio");
            ac = (IAudioClient)o;
            Check(ac.GetMixFormat(out fmt), "format audio");

            int tag = Marshal.ReadInt16(fmt, 0) & 0xFFFF;
            int channels = Marshal.ReadInt16(fmt, 2);
            int rate = Marshal.ReadInt32(fmt, 4);
            int blockAlign = Marshal.ReadInt16(fmt, 12);
            int bits = Marshal.ReadInt16(fmt, 14);
            bool isFloat = tag == 3;
            if (tag == 0xFFFE)
            {
                var sub = new byte[16];
                Marshal.Copy(new IntPtr(fmt.ToInt64() + 24), sub, 0, 16);
                isFloat = new Guid(sub) == new Guid("00000003-0000-0010-8000-00aa00389b71");
            }

            Check(ac.Initialize(0 /*shared*/, loopback ? 0x00020000 /*LOOPBACK*/ : 0, 10000000 /*1 s*/, 0, fmt, IntPtr.Zero), "ouverture audio");
            Guid iidCapture = new Guid("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
            object co;
            Check(ac.GetService(ref iidCapture, out co), "capture audio");
            var cc = (IAudioCaptureClient)co;
            Check(ac.Start(), "démarrage audio");
            if (Error != "") { JarvisLauncher.Log("Audio " + Name + " : reprise sur le périphérique par défaut"); Error = ""; }
            FillSilence();

            double ratio = rate / (double)Rate, nextOut = ratio, srcIndex = 0, acc = 0;
            int accN = 0;
            var tmpF = new float[0];
            var tmpB = new byte[0];

            while (!stopping)
            {
                Thread.Sleep(15);
                uint packet;
                Check(cc.GetNextPacketSize(out packet), "lecture audio");
                bool gotData = packet > 0;
                double sumSq = 0;
                int outCount = 0;
                var outBlock = new List<short>(1024);
                while (packet > 0)
                {
                    IntPtr data; uint frames, flags; ulong dp, qp;
                    Check(cc.GetBuffer(out data, out frames, out flags, out dp, out qp), "lecture audio");
                    int n = (int)frames * channels;
                    if (tmpF.Length < n) tmpF = new float[n];
                    if ((flags & 2) != 0 /*SILENCE*/) Array.Clear(tmpF, 0, n);
                    else if (isFloat && bits == 32) Marshal.Copy(data, tmpF, 0, n);
                    else
                    {
                        int bytes = (int)frames * blockAlign;
                        if (tmpB.Length < bytes) tmpB = new byte[bytes];
                        Marshal.Copy(data, tmpB, 0, bytes);
                        int bps = bits / 8;
                        for (int i = 0; i < n; i++)
                        {
                            int off = i * bps;
                            if (bits == 16) tmpF[i] = BitConverter.ToInt16(tmpB, off) / 32768f;
                            else if (bits == 32) tmpF[i] = BitConverter.ToInt32(tmpB, off) / 2147483648f;
                            else if (bits == 24) tmpF[i] = ((tmpB[off] | (tmpB[off + 1] << 8) | (tmpB[off + 2] << 16)) << 8) / 2147483648f;
                            else tmpF[i] = 0;
                        }
                    }
                    cc.ReleaseBuffer(frames);
                    for (int f = 0; f < frames; f++)
                    {
                        float mono = 0;
                        for (int c = 0; c < channels; c++) mono += tmpF[f * channels + c];
                        acc += mono / channels;
                        accN++;
                        srcIndex++;
                        if (srcIndex >= nextOut)
                        {
                            double v = Math.Max(-1, Math.Min(1, acc / accN));
                            outBlock.Add((short)(v * 32767));
                            sumSq += v * v;
                            outCount++;
                            acc = 0; accN = 0;
                            nextOut += ratio;
                        }
                    }
                    Check(cc.GetNextPacketSize(out packet), "lecture audio");
                }

                // Fill with silence when nothing plays, so both tracks stay in sync with the meeting clock.
                long expected = (long)(clock.Elapsed.TotalSeconds * Rate);
                long missing = expected - (produced + outCount) - Rate / 10;
                if (!gotData && missing > Rate / 5)
                    for (long i = 0; i < missing; i++) outBlock.Add(0);

                if (outBlock.Count > 0)
                {
                    lock (lk) buf.AddRange(outBlock);
                    produced += outBlock.Count;
                }
                float rms = outCount > 0 ? (float)Math.Sqrt(sumSq / outCount) : 0;
                Level = Math.Max(Level * 0.8f, Math.Min(1f, rms * 5f));
            }
        }
        finally
        {
            if (fmt != IntPtr.Zero) Marshal.FreeCoTaskMem(fmt);
            // a dead session must not hold the device: released before the next one opens
            if (ac != null) { try { ac.Stop(); } catch (Exception) { } try { Marshal.ReleaseComObject(ac); } catch (Exception) { } }
        }
    }
}

class MeetingRecorder
{
    // Audio is cut into chunks of variable length, at pauses, so the text shows up sooner
    // and sentences are rarely split (#91). The tracks are read in 100 ms frames.
    public const int MinChunkSeconds = 15;      // never cut before this (except when stopping)
    public const int MaxChunkSeconds = 30;      // forced cut when nobody pauses
    // "En direct" (live) mode: short chunks so the text follows the conversation; the server may switch back mid-recording.
    public const int LiveMinChunkSeconds = 5;
    public const int LiveMaxChunkSeconds = 10;
    volatile bool live;
    // Live stream (#159): the new audio of both tracks is posted to the server every 250 ms, on top of the chunks.
    // streamPos = samples of the current chunk already sent; streamAt = samples sent since the start.
    volatile bool stream;
    int streamPos;
    long streamAt;
    const int StreamMaxSamples = AudioTrack.Rate * 5;
    const double PauseSeconds = 0.5;            // silence on both tracks long enough to cut
    const int FrameSamples = AudioTrack.Rate / 10;
    const double SpeechRms = 0.01;              // frame loudness above this (about -40 dBFS) = someone speaks on that track
    const int SwitchFrames = 3;                 // 300 ms of speech on one track only = that track has the floor
    // Chunk dropped (never sent to the server) when no 100 ms frame reaches this on either track: about -60 dBFS.
    // Kept low because some mics measure only 0.0005 to 0.0024 over a whole chunk of real speech; anything louder
    // goes to the server, whose own SILENCE check (0.0005 over the whole chunk) marks the passage as skipped.
    const double QuietRms = 0.001;
    readonly object lk = new object();
    string id, dir;
    AudioTrack mic, sys;
    Stopwatch clock;
    int index;
    double chunkStart;
    volatile bool active;
    Thread loop;
    // Analysis of the current chunk: samples already read, silent frames in a row,
    // track that has the floor (0 none, 1 mic, 2 pc), current run of single-track speech, quietest frame so far.
    int scanned, silentFrames, speaker, runTrack, runFrames, runStart, quietCut;
    double quietLevel;
    // Writing chunks to disk (#89): last error (empty when fine) and audio lost so far.
    volatile string writeError = "";
    double lostSeconds;

    public bool Active { get { return active; } }

    public void SetLive(string meetingId, bool on)
    {
        lock (lk) { if (active && meetingId == id) live = on; }
    }

    public void SetStream(string meetingId, bool on)
    {
        lock (lk) { if (active && meetingId == id && on != stream) StreamFromNow(on); }
    }

    // Starts sending from the current end of the buffers, so a stream switched on mid-chunk sends no old audio.
    void StreamFromNow(bool on)
    {
        stream = on;
        streamPos = Math.Max(mic.Count, sys.Count);
        streamAt = (long)Math.Round(chunkStart * AudioTrack.Rate) + streamPos;
    }

    public void Start(string meetingId, string audioDir, bool liveMode, bool streamMode)
    {
        lock (lk)
        {
            if (active) StopLocked();
            // Only accept folders inside the Jarvis data folder.
            string full = Path.GetFullPath(audioDir);
            if (!full.StartsWith(Path.GetFullPath(JarvisLauncher.DataDir) + Path.DirectorySeparatorChar)) return;
            Directory.CreateDirectory(full);
            id = meetingId; dir = full; index = 1; chunkStart = 0; live = liveMode;
            writeError = ""; lostSeconds = 0;
            ResetScan();
            clock = Stopwatch.StartNew();
            mic = new AudioTrack("micro", false);
            sys = new AudioTrack("haut-parleurs", true);
            mic.Start(clock);
            sys.Start(clock);
            StreamFromNow(streamMode);
            active = true;
            loop = new Thread(Loop) { IsBackground = true, Name = "reunion" };
            loop.Start();
        }
    }

    public void Stop() { lock (lk) StopLocked(); }

    void StopLocked()
    {
        if (!active) return;
        active = false;
        mic.Stop();
        sys.Stop();
        Cut(int.MaxValue, true);
        SendStatus(false);
    }

    void Loop()
    {
        while (active)
        {
            Thread.Sleep(250);
            if (!active) break;
            SendStatus(true);
            byte[] pcm = null;
            long at = 0;
            lock (lk) { if (active) { Scan(); if (stream) pcm = TakeStream(out at); } }
            // Same thread, so the server gets the pieces in order; a slow server only delays the live text.
            if (pcm != null) Net.PostBytes("/api/recorder/pcm?id=" + Uri.EscapeDataString(id) + "&at=" + at, pcm);
        }
    }

    // New samples of both tracks since the last call: n mic samples then n pc samples, 16-bit little-endian.
    byte[] TakeStream(out long at)
    {
        at = streamAt;
        int avail = mic.Error == "" && sys.Error == "" ? Math.Min(mic.Count, sys.Count) : Math.Max(mic.Count, sys.Count);
        int n = Math.Min(avail - streamPos, StreamMaxSamples);
        if (n <= 0) return null;
        var a = mic.Copy(streamPos, n);
        var b = sys.Copy(streamPos, n);
        streamPos += n;
        streamAt += n;
        var bytes = new byte[n * 4];
        Buffer.BlockCopy(a, 0, bytes, 0, n * 2);
        Buffer.BlockCopy(b, 0, bytes, n * 2, n * 2);
        return bytes;
    }

    void SendStatus(bool recording)
    {
        var d = new Dictionary<string, object>
        {
            { "id", id }, { "recording", recording },
            { "mic", Math.Round(mic.Level, 3) }, { "sys", Math.Round(sys.Level, 3) },
            { "elapsed", Math.Round(clock.Elapsed.TotalSeconds, 1) },
            { "micError", mic.Error }, { "sysError", sys.Error },
            { "writeError", writeError }, { "lostSeconds", Math.Round(lostSeconds) }
        };
        Net.PostJson("/api/recorder/status", d);
    }

    void ResetScan()
    {
        scanned = silentFrames = speaker = runTrack = runFrames = runStart = quietCut = 0;
        quietLevel = double.MaxValue;
    }

    // Reads the new frames of the current chunk and cuts it at a pause, at a change of track, or at the maximum length.
    void Scan()
    {
        int mc = mic.Count, sc = sys.Count;
        // A track that failed stops growing: then follow the other one.
        int avail = mic.Error == "" && sys.Error == "" ? Math.Min(mc, sc) : Math.Max(mc, sc);
        int min = (live ? LiveMinChunkSeconds : MinChunkSeconds) * AudioTrack.Rate;
        int max = (live ? LiveMaxChunkSeconds : MaxChunkSeconds) * AudioTrack.Rate;
        while (scanned + FrameSamples <= avail)
        {
            int start = scanned;
            double m = mic.Rms(start, FrameSamples), s = sys.Rms(start, FrameSamples);
            scanned += FrameSamples;
            bool ms = m >= SpeechRms, ss = s >= SpeechRms;

            silentFrames = ms || ss ? 0 : silentFrames + 1;
            if (scanned >= min && silentFrames * FrameSamples >= PauseSeconds * AudioTrack.Rate) { Cut(scanned, false); return; }

            int alone = ms && !ss ? 1 : ss && !ms ? 2 : 0;
            if (alone == 0) { runTrack = 0; runFrames = 0; }
            else if (alone == runTrack) runFrames++;
            else { runTrack = alone; runFrames = 1; runStart = start; }
            if (runFrames == SwitchFrames)
            {
                if (speaker != 0 && speaker != runTrack && runStart >= min) { Cut(runStart, false); return; }
                speaker = runTrack;
            }

            double loud = Math.Max(m, s);
            if (scanned >= min && loud < quietLevel) { quietLevel = loud; quietCut = scanned; }
            if (scanned >= max) { Cut(quietCut > 0 ? quietCut : scanned, false); return; }
        }
    }

    // Writes the first n samples of both tracks as one chunk and sends it to the server.
    void Cut(int n, bool last)
    {
        var a = mic.Take(n);
        var b = sys.Take(n);
        ResetScan();
        // The chunk left the buffers: the stream position moves back with them.
        streamPos = Math.Max(0, streamPos - Math.Max(a.Length, b.Length));
        int len = Math.Max(a.Length, b.Length);
        double offset = chunkStart, duration = len / (double)AudioTrack.Rate;
        chunkStart += duration;
        // Nobody spoke: nothing to transcribe.
        if (!Heard(a) && !Heard(b)) return;
        string micFile = Path.Combine(dir, "mic-" + index.ToString("0000") + ".wav");
        string sysFile = Path.Combine(dir, "sys-" + index.ToString("0000") + ".wav");
        int chunkIndex = index++;
        try
        {
            // The server may have removed the folder once its chunks were transcribed.
            Directory.CreateDirectory(dir);
            WriteWav(micFile, a, len);
            WriteWav(sysFile, b, len);
        }
        catch (Exception e)
        {
            // Lose this chunk but keep recording the next ones; log once per series of failures.
            if (writeError == "") JarvisLauncher.Log("Écriture audio : " + e.Message);
            writeError = e.Message;
            lostSeconds += duration;
            return;
        }
        if (writeError != "")
        {
            JarvisLauncher.Log("Écriture audio rétablie (" + Math.Round(lostSeconds) + " s perdues).");
            writeError = "";
        }
        var d = new Dictionary<string, object>
        {
            { "id", id }, { "index", chunkIndex }, { "offset", Math.Round(offset, 2) },
            { "duration", Math.Round(duration, 2) },
            { "micPeak", Peak(a) }, { "sysPeak", Peak(b) },
            { "mic", micFile }, { "sys", sysFile }, { "last", last }
        };
        // Send outside the lock so recording is never blocked.
        ThreadPool.QueueUserWorkItem(_ => Net.PostJson("/api/recorder/chunk", d));
    }

    static bool Heard(short[] s)
    {
        for (int i = 0; i < s.Length; i += FrameSamples)
            if (Rms(s, i, FrameSamples) >= QuietRms) return true;
        return false;
    }

    public static double Rms(IList<short> s, int start, int len)
    {
        if (len <= 0) return 0;
        double sum = 0;
        int end = Math.Min(s.Count, start + len);
        for (int i = Math.Max(0, start); i < end; i++) { double v = s[i] / 32768.0; sum += v * v; }
        return Math.Sqrt(sum / len);
    }

    static double Peak(short[] s)
    {
        if (s.Length == 0) return 0;
        double sum = 0;
        for (int i = 0; i < s.Length; i++) { double v = s[i] / 32768.0; sum += v * v; }
        return Math.Round(Math.Sqrt(sum / s.Length), 4);
    }

    static void WriteWav(string file, short[] data, int len)
    {
        using (var fs = new FileStream(file, FileMode.Create, FileAccess.Write))
        using (var w = new BinaryWriter(fs))
        {
            int bytes = len * 2;
            w.Write(Encoding.ASCII.GetBytes("RIFF")); w.Write(36 + bytes); w.Write(Encoding.ASCII.GetBytes("WAVE"));
            w.Write(Encoding.ASCII.GetBytes("fmt ")); w.Write(16); w.Write((short)1); w.Write((short)1);
            w.Write(AudioTrack.Rate); w.Write(AudioTrack.Rate * 2); w.Write((short)2); w.Write((short)16);
            w.Write(Encoding.ASCII.GetBytes("data")); w.Write(bytes);
            for (int i = 0; i < len; i++) w.Write(i < data.Length ? data[i] : (short)0);
        }
    }
}

static class RecorderLink
{
    // Set by the tray: a Windows notification asked by the server ("Toujours là ?" of a silent meeting, #477).
    public static Action<string, string> Balloon;
    public static readonly MeetingRecorder Recorder = new MeetingRecorder();

    public static void Start()
    {
        new Thread(() =>
        {
            var json = new System.Web.Script.Serialization.JavaScriptSerializer();
            while (true)
            {
                try
                {
                    var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/recorder/events");
                    req.Proxy = null;
                    req.Timeout = 5000;
                    req.ReadWriteTimeout = 60000;
                    using (var resp = req.GetResponse())
                    using (var sr = new StreamReader(resp.GetResponseStream(), Encoding.UTF8))
                    {
                        NativeSpeech.ReportReady();
                        string line;
                        while ((line = sr.ReadLine()) != null)
                        {
                            if (!line.StartsWith("data: ")) continue;
                            var msg = json.DeserializeObject(line.Substring(6)) as Dictionary<string, object>;
                            if (msg == null || !msg.ContainsKey("cmd")) continue;
                            string cmd = Convert.ToString(msg["cmd"]);
                            bool liveOn = msg.ContainsKey("live") && msg["live"] is bool && (bool)msg["live"];
                            bool streamOn = msg.ContainsKey("stream") && msg["stream"] is bool && (bool)msg["stream"];
                            bool on = msg.ContainsKey("on") && msg["on"] is bool && (bool)msg["on"];
                            if (cmd == "start") Recorder.Start(Convert.ToString(msg["id"]), Convert.ToString(msg["dir"]), liveOn, streamOn);
                            else if (cmd == "stream") Recorder.SetStream(Convert.ToString(msg.ContainsKey("id") ? msg["id"] : ""), on);
                            else if (cmd == "chunking") Recorder.SetLive(Convert.ToString(msg.ContainsKey("id") ? msg["id"] : ""), liveOn);
                            else if (cmd == "stop") ThreadPool.QueueUserWorkItem(_ => Recorder.Stop());
                            else if (cmd == "screen")
                            {
                                string sid = msg.ContainsKey("id") ? Convert.ToString(msg["id"]) : "";
                                ThreadPool.QueueUserWorkItem(_ => ScreenGrab.Capture(sid));
                            }
                            else if (cmd == "notify" && Balloon != null)
                                Balloon(Convert.ToString(msg.ContainsKey(JarvisLauncher.English && msg.ContainsKey("titleEn") ? "titleEn" : "title") ? msg[JarvisLauncher.English && msg.ContainsKey("titleEn") ? "titleEn" : "title"] : ""), Convert.ToString(msg.ContainsKey(JarvisLauncher.English && msg.ContainsKey("textEn") ? "textEn" : "text") ? msg[JarvisLauncher.English && msg.ContainsKey("textEn") ? "textEn" : "text"] : ""));
                            else if (cmd == "assistant") AssistantWindow.FromServer();   // home card or the Assistant's name (#251)
                            else if (cmd == "assistant-dialogue") AssistantWindow.OpenDialogue();   // "Agrandir" (#340)
                            else if (cmd == "assistant-restore") AssistantWindow.Reopen();   // "Réduire" (#340)
                            else if (cmd == "assistant-connectors") AssistantWindow.OpenConnectorsSettings();
                            else if (cmd == "open-ai-settings") AssistantWindow.OpenAiSettings();   // the Assistant's "Modèle hors limite" link (#304)
                            else if (cmd == "focus") FocusMode.Apply(msg.ContainsKey("state") ? msg["state"] as Dictionary<string, object> : null);
                            else if (cmd == "type")
                            {
                                string text = msg.ContainsKey("text") ? Convert.ToString(msg["text"]) : "";
                                string err = msg.ContainsKey("error") ? Convert.ToString(msg["error"]) : "";
                                bool more = msg.ContainsKey("more") && msg["more"] is bool && (bool)msg["more"];
                                ThreadPool.QueueUserWorkItem(_ => Dictation.Type(text, more, err));
                            }
                            else if (cmd == "level") { if (msg.ContainsKey("level")) CaretUi.Level(msg["level"]); }
                            else if (cmd == "view") HotkeyWatcher.PageView = Convert.ToString(msg.ContainsKey("view") ? msg["view"] : "") == "notes" ? "notes" : "dialog";
                            else if (cmd == "shortcuts-pause") HotkeyWatcher.Pause(msg.ContainsKey("on") && msg["on"] is bool && (bool)msg["on"]);
                            else if (cmd == "dictation-state") { if (!(msg.ContainsKey("on") && msg["on"] is bool && (bool)msg["on"])) HotkeyWatcher.PageStopped(); }
                            else if (cmd == "speech-start") NativeSpeech.Start(Convert.ToString(msg["id"]), Convert.ToString(msg.ContainsKey("language") ? msg["language"] : "fr-FR"));
                            else if (cmd == "speech-stop") NativeSpeech.Stop(Convert.ToString(msg.ContainsKey("id") ? msg["id"] : ""));
                            else if (cmd.StartsWith("act-")) Actions.Handle(cmd, msg);   // acting on the computer (#162, Actions.cs)
                        }
                    }
                }
                catch { }
                Thread.Sleep(2000);
            }
        }) { IsBackground = true, Name = "ordres-moteur" }.Start();
    }
}

static class NativeSpeech
{
    static readonly object Gate = new object();
    static SpeechRecognitionEngine engine;
    static string id = "";
    static DateTime lastInterim = DateTime.MinValue;

    public static bool Available
    {
        get { try { return SpeechRecognitionEngine.InstalledRecognizers().Count > 0; } catch { return false; } }
    }

    public static void ReportReady()
    {
        try
        {
            var bytes = Encoding.UTF8.GetBytes(new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(new Dictionary<string, object> { { "available", Available } }));
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/native-speech/ready");
            req.Method = "POST"; req.ContentType = "application/json"; req.Proxy = null; req.Timeout = 5000;
            using (var stream = req.GetRequestStream()) stream.Write(bytes, 0, bytes.Length);
            using (req.GetResponse()) { }
        }
        catch { }
    }

    public static void Start(string session, string language)
    {
        Stop("");
        SpeechRecognitionEngine next = null;
        try
        {
            var culture = CultureInfo.GetCultureInfo(String.IsNullOrEmpty(language) ? "fr-FR" : language);
            var installed = SpeechRecognitionEngine.InstalledRecognizers();
            var recognizer = installed.FirstOrDefault(x => x.Culture.Name.Equals(culture.Name, StringComparison.OrdinalIgnoreCase))
                ?? installed.FirstOrDefault(x => x.Culture.TwoLetterISOLanguageName == culture.TwoLetterISOLanguageName);
            if (recognizer == null) { Send(session, "error", "", "languageUnavailable"); return; }
            next = new SpeechRecognitionEngine(recognizer);
            next.LoadGrammar(new DictationGrammar());
            next.SetInputToDefaultAudioDevice();
            next.SpeechHypothesized += (s, e) => Interim(session, e.Result.Text);
            next.SpeechRecognized += (s, e) => { if (!String.IsNullOrWhiteSpace(e.Result.Text)) Send(session, "final", e.Result.Text, ""); };
            next.RecognizeCompleted += (s, e) => { lock (Gate) { if (id == session) { engine = null; id = ""; } } Send(session, e.Error == null ? "stopped" : "error", "", e.Error == null ? "" : "recognitionFailed"); next.Dispose(); };
            lock (Gate) { id = session; engine = next; }
            next.RecognizeAsync(RecognizeMode.Multiple);
        }
        catch (UnauthorizedAccessException) { if (next != null) next.Dispose(); Send(session, "error", "", "microphonePermission"); }
        catch (Exception) { if (next != null) next.Dispose(); Send(session, "error", "", "nativeSpeechUnavailable"); }
    }

    public static void Stop(string session)
    {
        SpeechRecognitionEngine current;
        lock (Gate) { if (engine == null || (!String.IsNullOrEmpty(session) && id != session)) return; current = engine; }
        try { current.RecognizeAsyncStop(); } catch { }
    }

    static void Send(string session, string type, string text, string code)
    {
        try
        {
            var body = new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(new Dictionary<string, object> { { "id", session }, { "type", type }, { "text", text ?? "" }, { "code", code ?? "" } });
            var bytes = Encoding.UTF8.GetBytes(body);
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/native-speech/event");
            req.Method = "POST"; req.ContentType = "application/json"; req.Proxy = null; req.Timeout = 5000;
            using (var stream = req.GetRequestStream()) stream.Write(bytes, 0, bytes.Length);
            using (req.GetResponse()) { }
        }
        catch { }
    }

    static void Interim(string session, string text)
    {
        lock (Gate)
        {
            if ((DateTime.UtcNow - lastInterim).TotalMilliseconds < 180) return;
            lastInterim = DateTime.UtcNow;
        }
        Send(session, "interim", text, "");
    }
}

static class ScreenGrab
{
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [StructLayout(LayoutKind.Sequential)] struct RC { public int Left, Top, Right, Bottom; }

    static IntPtr last = IntPtr.Zero;
    static System.Threading.Timer tracker;

    public static void Start()
    {
        tracker = new System.Threading.Timer(_ =>
        {
            try
            {
                IntPtr t = Dictation.TargetFor(Win.GetForegroundWindow());
                if (t != IntPtr.Zero) last = t;
            }
            catch { }
        }, null, 1000, 400);
    }

    public static void Capture(string id) { Capture(id, last); }

    // The window in front, or the last one used before Jarvis when Jarvis (or the desktop) is in front.
    public static IntPtr TargetFor(IntPtr fg)
    {
        IntPtr t = Dictation.TargetFor(fg);
        return t != IntPtr.Zero ? t : last;
    }

    public static void Capture(string id, IntPtr h)
    {
        var d = new Dictionary<string, object> { { "id", id } };
        try
        {
            if (h == IntPtr.Zero || !Win.IsWindow(h)) { d["error"] = JarvisLauncher.L("Je ne sais pas encore quelle fenêtre regarder : clique sur la fenêtre à me montrer, puis redemande-moi.", "I don't know which window to look at yet: click the window to show me, then ask again."); Send(d); return; }
            if (Win.IsIconic(h) || !IsWindowVisible(h)) { d["error"] = JarvisLauncher.English ? "The window “" + Win.WindowTitle(h) + "” is minimised: bring it back, then ask again." : "La fenêtre « " + Win.WindowTitle(h) + " » est réduite : affiche-la, puis redemande-moi."; Send(d); return; }
            RC r;
            GetWindowRect(h, out r);
            int w = r.Right - r.Left, ht = r.Bottom - r.Top;
            if (w < 20 || ht < 20) { d["error"] = JarvisLauncher.L("Cette fenêtre est trop petite pour être lue.", "This window is too small to read."); Send(d); return; }
            using (var bmp = new Bitmap(w, ht, PixelFormat.Format32bppArgb))
            {
                using (var g = Graphics.FromImage(bmp))
                {
                    IntPtr hdc = g.GetHdc();
                    bool ok = false;
                    try { ok = PrintWindow(h, hdc, 2); } finally { g.ReleaseHdc(hdc); }
                    if (!ok || LooksBlank(bmp)) g.CopyFromScreen(r.Left, r.Top, 0, 0, new Size(w, ht));
                }
                double k = Math.Min(1.0, Math.Min(1600.0 / w, 1600.0 / ht));
                int nw = Math.Max(1, (int)(w * k)), nh = Math.Max(1, (int)(ht * k));
                using (var small = new Bitmap(nw, nh))
                {
                    using (var g2 = Graphics.FromImage(small))
                    {
                        g2.InterpolationMode = InterpolationMode.HighQualityBicubic;
                        g2.DrawImage(bmp, 0, 0, nw, nh);
                    }
                    d["image"] = Convert.ToBase64String(Jpeg(small, 80));
                }
            }
            d["title"] = Win.WindowTitle(h);
            try { using (var pr = Process.GetProcessById((int)Win.WindowPid(h))) d["app"] = pr.ProcessName; } catch { }
        }
        catch (Exception e) { d["error"] = JarvisLauncher.L("La capture d'écran a échoué (", "The screenshot failed (") + e.Message + ")."; }
        Send(d);
    }

    public static bool LooksBlank(Bitmap b)
    {
        int dark = 0, n = 0;
        for (int x = b.Width / 8; x < b.Width; x += Math.Max(1, b.Width / 8))
            for (int y = b.Height / 8; y < b.Height; y += Math.Max(1, b.Height / 8))
            {
                Color c = b.GetPixel(x, y);
                n++;
                if (c.R < 6 && c.G < 6 && c.B < 6) dark++;
            }
        return n > 0 && dark == n;
    }

    public static byte[] Jpeg(Bitmap b, long quality)
    {
        var codec = ImageCodecInfo.GetImageEncoders().First(c => c.FormatID == ImageFormat.Jpeg.Guid);
        using (var ep = new EncoderParameters(1))
        using (var ms = new MemoryStream())
        {
            ep.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, quality);
            b.Save(ms, codec, ep);
            return ms.ToArray();
        }
    }

    static void Send(Dictionary<string, object> d)
    {
        try
        {
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/screen/result");
            req.Method = "POST";
            req.ContentType = "application/json";
            req.Proxy = null;
            req.Timeout = 10000;
            var ser = new System.Web.Script.Serialization.JavaScriptSerializer();
            ser.MaxJsonLength = 20000000;
            var body = Encoding.UTF8.GetBytes(ser.Serialize(d));
            using (var st = req.GetRequestStream()) st.Write(body, 0, body.Length);
            using (req.GetResponse()) { }
        }
        catch (Exception e) { JarvisLauncher.Log("Capture d'écran : " + e.Message); }
    }
}

// Type simulated Unicode keystrokes instead of pasting, so the clipboard is left untouched.
static class Dictation
{
    static IntPtr target = IntPtr.Zero;
    public static IntPtr CurrentTarget { get { return target; } }
    static bool reMinimize;
    // The page window was opened off-screen just for this dictation: it is closed at the end, so a closed Jarvis stays closed.
    static bool closeHost;
    static readonly uint myPid = (uint)Process.GetCurrentProcess().Id;

    static readonly object typeLock = new object();

    public static bool IsJarvisWindow(IntPtr fg)
    {
        IntPtr jw = Win.FindJarvisWindow();
        return jw != IntPtr.Zero && fg != IntPtr.Zero && (fg == jw || Win.WindowPid(fg) == Win.WindowPid(jw));
    }

    public static IntPtr TargetFor(IntPtr fg)
    {
        if (fg == IntPtr.Zero || Win.IsShellWindow(fg)) return IntPtr.Zero;
        string c = Win.WindowClass(fg);
        if (c == "Progman" || c == "WorkerW") return IntPtr.Zero;
        uint pid = Win.WindowPid(fg);
        if (pid == myPid || AssistantWindow.IsAssistant(fg)) return IntPtr.Zero;
        IntPtr jw = Win.FindJarvisWindow();
        if (jw != IntPtr.Zero && (fg == jw || pid == Win.WindowPid(jw))) return IntPtr.Zero;
        return fg;
    }

    // openHidden starts the page off-screen (no window, no taskbar button, no focus change) when Jarvis is closed.
    public static void Begin(IntPtr t, Action openHidden)
    {
        target = t;
        IntPtr jw = Win.FindJarvisWindow();
        reMinimize = false;
        closeHost = false;
        if (jw == IntPtr.Zero) { closeHost = true; openHidden(); }
        else if (jw == Win.HiddenHost) closeHost = true;   // the host of a previous dictation is still closing
        else if (Win.IsIconic(jw)) { reMinimize = true; Win.ShowNoActivate(jw); }
    }

    // more = true during continuous dictation: the target and the Jarvis window are kept for the next phrase,
    // and the text goes to whichever window is in front now (the user may have switched).
    // error ("ai" or "mic") means the page could not get any text: the cursor sphere shows it.
    public static void Type(string text, bool more, string error = "")
    {
        lock (typeLock) TypeLocked(text, more);
        if (!string.IsNullOrEmpty(error)) CaretUi.Fail(error);
        else if (!more) CaretUi.Done();
    }

    static void TypeLocked(string text, bool more)
    {
        IntPtr t = target;
        if (more)
        {
            IntPtr fg = TargetFor(Win.GetForegroundWindow());
            if (fg != IntPtr.Zero) t = target = fg;
        }
        else target = IntPtr.Zero;
        try
        {
            if (t != IntPtr.Zero && Win.IsWindow(t) && !string.IsNullOrEmpty(text))
            {
                // Wait for modifiers to be released, or the typed text turns into Ctrl + letter shortcuts.
                for (int i = 0; i < 60 && AnyModifier(); i++) Thread.Sleep(25);
                if (Win.GetForegroundWindow() != t) { Win.Activate(t); Thread.Sleep(120); }
                Win.TypeText(text);
            }
        }
        catch (Exception e) { JarvisLauncher.Log("Dictée : " + e.Message); }
        if (reMinimize && !more)
        {
            reMinimize = false;
            IntPtr jw = Win.FindJarvisWindow();
            if (jw != IntPtr.Zero && !Win.IsIconic(jw)) Win.MinimizeNoActivate(jw);
        }
        if (closeHost && !more)
        {
            closeHost = false;
            Win.CloseHidden();   // does nothing if the user opened Jarvis meanwhile (the window is then theirs)
        }
    }

    static bool AnyModifier()
    {
        foreach (int vk in new[] { 0x11, 0x5B, 0x5C, 0x10, 0x12 })
            if ((Win.GetAsyncKeyState(vk) & 0x8000) != 0) return true;
        return false;
    }
}

static class FocusMode
{
    static Bubble sphere;
    static Action openJarvis;
    static FocusWidget widget;
    static FocusOverlay overlay;
    public static string Task = "";
    public static string[] Steps = new string[0];
    public static bool[] Done = new bool[0];
    public static int Current = -1;
    public static long EndsAt, StartedAt;
    public static int Distractions;
    static string[] patterns = new string[0];
    static DateTime graceUntil = DateTime.MinValue;
    // #411: a distracting site in a browser tab. Minimising the browser hid every other tab and the reminder came back
    // as soon as it was reopened: now the reminder only closes, and leaves time to change tab.
    static IntPtr pardonWindow = IntPtr.Zero;        // the browser window the user went back from, with that title
    static string pardonTitle = "";
    static DateTime pardonUntil = DateTime.MinValue;
    static string countedTitle = null;               // the distraction already counted, until the tab or window changes
    static IntPtr countedWindow = IntPtr.Zero;
    static string snoozePattern = null;              // "I need it for 5 minutes"
    static DateTime snoozeUntil = DateTime.MinValue;
    const int PardonSeconds = 20, SnoozeMinutes = 5;
    static readonly HashSet<string> Browsers = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
    {
        "chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "chromium", "iexplore", "dia", "arc",
        "thebrowser", "librewolf", "waterfox", "floorp", "zen", "yandex", "browser", "whale", "thorium", "duckduckgo", "sidekick", "maxthon",
    };
    public static bool IsBrowser(IntPtr h)
    {
        try { return Browsers.Contains(Process.GetProcessById((int)Win.WindowPid(h)).ProcessName); } catch { return false; }
    }
    static readonly uint myPid = (uint)Process.GetCurrentProcess().Id;

    public static void Init(Bubble sphereControl, Action open) { sphere = sphereControl; openJarvis = open; }

    public static void Apply(Dictionary<string, object> st)
    {
        if (sphere == null || st == null) return;
        try { sphere.BeginInvoke((Action)(() => { try { ApplyUi(st); } catch (Exception e) { JarvisLauncher.Log("Focus : " + e.Message); } })); } catch { }
    }

    static long Num(Dictionary<string, object> d, string k) { try { return d.ContainsKey(k) && d[k] != null ? Convert.ToInt64(Convert.ToDouble(d[k])) : 0; } catch { return 0; } }

    static void ApplyUi(Dictionary<string, object> st)
    {
        bool active = st.ContainsKey("active") && Convert.ToBoolean(st["active"]);
        if (!active)
        {
            bool wasOn = widget != null;
            if (overlay != null) { overlay.Release(); overlay = null; }
            if (widget != null) { widget.Close(); widget = null; }
            if (wasOn && st.ContainsKey("ended") && Convert.ToBoolean(st["ended"]) && openJarvis != null) openJarvis();
            return;
        }
        Task = Convert.ToString(st["task"]);
        StartedAt = Num(st, "startedAt");
        EndsAt = Num(st, "endsAt");
        Current = (int)Num(st, "current");
        Distractions = (int)Num(st, "distractions");
        var steps = st.ContainsKey("steps") ? st["steps"] as object[] : null;
        var list = new List<string>(); var done = new List<bool>();
        if (steps != null) foreach (var o in steps)
        {
            var s = o as Dictionary<string, object>;
            if (s == null) continue;
            list.Add(Convert.ToString(s["text"]));
            done.Add(s.ContainsKey("done") && Convert.ToBoolean(s["done"]));
        }
        Steps = list.ToArray(); Done = done.ToArray();
        var pats = st.ContainsKey("patterns") ? st["patterns"] as object[] : null;
        patterns = pats == null ? new string[0] : pats.Select(p => Convert.ToString(p)).Where(p => p.Length > 0).ToArray();
        if (widget == null) { widget = new FocusWidget(sphere); widget.Show(); }
        widget.Invalidate();
        if (overlay != null) overlay.Invalidate();
    }

    public static string CurrentStep { get { return Current >= 0 && Current < Steps.Length ? Steps[Current] : JarvisLauncher.L("Toutes les étapes sont faites", "All steps are done"); } }
    public static TimeSpan Left { get { long ms = EndsAt - DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(); return TimeSpan.FromMilliseconds(Math.Max(0, ms)); } }
    public static string Clock(TimeSpan t) { return t.TotalHours >= 1 ? string.Format("{0}:{1:00}:{2:00}", (int)t.TotalHours, t.Minutes, t.Seconds) : string.Format("{0}:{1:00}", t.Minutes, t.Seconds); }

    public static void CheckStep()
    {
        int i = Current;
        if (i < 0) return;
        ThreadPool.QueueUserWorkItem(_ => Net.PostJson("/api/focus/step", new Dictionary<string, object> { { "index", i }, { "done", true } }));
    }
    public static void Stop() { ThreadPool.QueueUserWorkItem(_ => Net.PostJson("/api/focus/stop", new Dictionary<string, object>())); }
    public static void OpenJarvis() { if (openJarvis != null) openJarvis(); }

    public static void Watch()
    {
        if (overlay != null || DateTime.Now < graceUntil || patterns.Length == 0) return;
        IntPtr fg = Win.GetForegroundWindow();
        if (fg == IntPtr.Zero || Win.WindowPid(fg) == myPid || Win.IsShellWindow(fg) || fg == Win.FindJarvisWindow()) return;
        string title = Win.WindowTitle(fg);
        if (title.Length == 0 || title.StartsWith("Jarvis")) return;
        foreach (var p in patterns)
        {
            bool hit = p.StartsWith(" / ") ? title.Contains(p) : title.IndexOf(p, StringComparison.OrdinalIgnoreCase) >= 0;
            if (!hit) continue;
            if (p == snoozePattern && DateTime.Now < snoozeUntil) return;   // allowed for a few minutes
            // back from the reminder on this very tab: time to change tab before it comes again
            if (fg == pardonWindow && title == pardonTitle && DateTime.Now < pardonUntil) return;
            // one distraction per stay on the tab or window, however many reminders it takes
            if (!(fg == countedWindow && title == countedTitle))
            {
                countedWindow = fg; countedTitle = title;
                string t = title;
                ThreadPool.QueueUserWorkItem(_ => Net.PostJson("/api/focus/distracted", new Dictionary<string, object> { { "title", t } }));
            }
            overlay = new FocusOverlay(fg, title, p, IsBrowser(fg));
            overlay.Show();
            Win.Activate(overlay.Handle);
            return;
        }
        // nothing distracting in front any more: the next visit counts again and gets its reminder at once
        countedWindow = IntPtr.Zero; countedTitle = null;
        pardonWindow = IntPtr.Zero; pardonTitle = "";
    }

    // "Back to my task": an app is minimised (nothing is closed); a browser stays as it is, so its other tabs stay at hand.
    public static void Back(IntPtr distracting, string title, bool browser)
    {
        if (overlay != null) { overlay.Release(); overlay = null; }
        if (browser)
        {
            pardonWindow = distracting; pardonTitle = title ?? "";
            pardonUntil = DateTime.Now.AddSeconds(PardonSeconds);
            return;
        }
        try { if (Win.IsWindow(distracting)) Win.Minimize(distracting); } catch { }
        graceUntil = DateTime.Now.AddSeconds(4);
    }

    // "I need it for 5 minutes": this site or app is allowed for a while, the focus goes on.
    public static void Snooze(string pattern)
    {
        if (overlay != null) { overlay.Release(); overlay = null; }
        snoozePattern = pattern;
        snoozeUntil = DateTime.Now.AddMinutes(SnoozeMinutes);
    }

    public static GraphicsPath Round(RectangleF r, float rad)
    {
        var g = new GraphicsPath();
        float d = rad * 2;
        g.AddArc(r.X, r.Y, d, d, 180, 90);
        g.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        g.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        g.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        g.CloseFigure();
        return g;
    }
}

class FocusWidget : Form
{
    [DllImport("user32.dll")] static extern bool ReleaseCapture();
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, IntPtr l);
    readonly System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer { Interval = 1000 };
    readonly float k;
    readonly Bubble sphere;
    readonly ToolTip tip = new ToolTip();
    RectangleF checkBtn, stopBtn, collapseBtn, textArea;
    DateTime stopArmed = DateTime.MinValue;
    int hover;
    bool collapsed, following, tipShown;
    Point sphereOffset;
    static readonly Color Ink = Color.FromArgb(33, 27, 51), Mute = Color.FromArgb(128, 120, 150), Accent = Color.FromArgb(124, 77, 255), Lav = Color.FromArgb(240, 235, 253);

    public FocusWidget(Bubble anchor)
    {
        sphere = anchor;
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        DoubleBuffered = true;
        BackColor = Color.White;
        Text = "Jarvis focus";
        using (var g = CreateGraphics()) k = g.DpiX / 96f;
        sphere.LocationChanged += OnSphereMoved;
        SetCollapsed(false);
        Place();
        timer.Tick += (s, e) =>
        {
            Invalidate();
            try { FocusMode.Watch(); } catch { }
            Win.SetWindowPos(Handle, new IntPtr(-1) /*TOPMOST*/, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 /*NOSIZE|NOMOVE|NOACTIVATE*/);
        };
        timer.Start();
    }

    // Next to the sphere, on its left when there is room, otherwise on its right.
    void Place()
    {
        var s = sphere.Location;
        var wa = Screen.FromPoint(new Point(s.X + sphere.Width / 2, s.Y + sphere.Height / 2)).WorkingArea;
        var p = Clamp(new Point(s.X - Width - (int)(10 * k), s.Y + (sphere.Height - Height) / 2), wa);
        if (p.X + Width > s.X && p.X < s.X + sphere.Width)
            p = Clamp(new Point(s.X + sphere.Width + (int)(10 * k), p.Y), wa);
        Location = p;
    }

    Point Clamp(Point p, Rectangle wa)
    {
        return new Point(Math.Max(wa.Left, Math.Min(p.X, wa.Right - Width)), Math.Max(wa.Top, Math.Min(p.Y, wa.Bottom - Height)));
    }

    void OnSphereMoved(object s, EventArgs e)
    {
        if (!Visible) return;
        var wa = Screen.FromPoint(sphere.Location).WorkingArea;
        following = true;
        try { Location = Clamp(new Point(sphere.Location.X + sphereOffset.X, sphere.Location.Y + sphereOffset.Y), wa); }
        finally { following = false; }
    }

    protected override void OnLocationChanged(EventArgs e)
    {
        base.OnLocationChanged(e);
        if (!following)
            sphereOffset = new Point(Location.X - sphere.Location.X, Location.Y - sphere.Location.Y);
    }

    void SetCollapsed(bool value)
    {
        collapsed = value;
        Size = value ? new Size((int)(150 * k), (int)(38 * k)) : new Size((int)(340 * k), (int)(104 * k));
        using (var p = FocusMode.Round(new RectangleF(0, 0, Width, Height), 16 * k)) Region = new Region(p);
        if (tipShown) { tip.Hide(this); tipShown = false; }
        Invalidate();
    }

    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams
    {
        get { var cp = base.CreateParams; cp.ExStyle |= 0x80 /*TOOLWINDOW*/ | 0x08000000 /*NOACTIVATE*/ | 0x8 /*TOPMOST*/; return cp; }
    }
    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            timer.Dispose();
            tip.Dispose();
            sphere.LocationChanged -= OnSphereMoved;
        }
        base.Dispose(disposing);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;
        float W = Width, H = Height, pad = 16 * k;
        using (var bg = new LinearGradientBrush(new RectangleF(0, 0, W, H), Color.White, Color.FromArgb(247, 244, 255), 90f)) g.FillRectangle(bg, 0, 0, W, H);
        using (var p = FocusMode.Round(new RectangleF(0.5f, 0.5f, W - 1, H - 1), 16 * k)) using (var pen = new Pen(Color.FromArgb(214, 204, 245), 1)) g.DrawPath(pen, p);

        int n = FocusMode.Steps.Length, cur = FocusMode.Current;
        var left = FocusMode.Left;
        string clock = FocusMode.Clock(left);

        if (collapsed)
        {
            string sub = cur >= 0 ? (cur + 1) + "/" + n : "✓";
            float padS = 12 * k;
            collapseBtn = new RectangleF(W - padS - 26 * k, (H - 26 * k) / 2, 26 * k, 26 * k);
            textArea = new RectangleF(padS, 0, collapseBtn.Left - padS - 4 * k, H);
            using (var f = new Font("Segoe UI Semibold", 10f))
            {
                var cw = g.MeasureString(clock, f).Width;
                using (var b = new SolidBrush(left.TotalMinutes < 2 ? Color.FromArgb(200, 70, 60) : Ink))
                using (var sf = new StringFormat { LineAlignment = StringAlignment.Center })
                    g.DrawString(clock, f, b, new RectangleF(textArea.X, 0, cw + 4, H), sf);
                using (var b = new SolidBrush(Mute))
                using (var sf = new StringFormat { LineAlignment = StringAlignment.Center, FormatFlags = StringFormatFlags.NoWrap, Trimming = StringTrimming.EllipsisCharacter })
                    g.DrawString(sub, f, b, new RectangleF(textArea.X + cw + 6 * k, 0, Math.Max(10, textArea.Width - cw - 6 * k), H), sf);
            }
            using (var br = new SolidBrush(hover == 3 ? Lav : Color.FromArgb(244, 242, 248))) g.FillEllipse(br, collapseBtn);
            using (var pen = new Pen(hover == 3 ? Accent : Mute, 2f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                float cx = collapseBtn.X + 13 * k, cy = collapseBtn.Y + 13 * k, a = 5 * k;
                g.DrawLine(pen, cx - a, cy, cx + a, cy);
                g.DrawLine(pen, cx, cy - a, cx, cy + a);
            }
            return;
        }

        string head = cur >= 0 ? (JarvisLauncher.English ? "Step " + (cur + 1) + " of " + n : "Étape " + (cur + 1) + " sur " + n) : JarvisLauncher.L("Bravo, tout est fait", "Well done, everything is done");
        using (var f = new Font("Segoe UI", 8.5f)) using (var b = new SolidBrush(Mute)) g.DrawString(head + "  ·  focus", f, b, pad, 12 * k);
        using (var f = new Font("Segoe UI Semibold", 15f))
        using (var b = new SolidBrush(left.TotalMinutes < 2 ? Color.FromArgb(200, 70, 60) : Accent))
        {
            var sz = g.MeasureString(clock, f);
            g.DrawString(clock, f, b, W - pad - sz.Width + 4 * k, 5 * k);
        }

        float bs = 30 * k, by = 40 * k;
        checkBtn = new RectangleF(W - pad - bs * 3 - 16 * k, by, bs, bs);
        stopBtn = new RectangleF(W - pad - bs * 2 - 8 * k, by, bs, bs);
        collapseBtn = new RectangleF(W - pad - bs, by, bs, bs);
        textArea = new RectangleF(pad, by, checkBtn.Left - pad - 8 * k, bs);
        using (var f = new Font("Segoe UI Semibold", 10.5f)) using (var b = new SolidBrush(Ink))
        using (var sf = new StringFormat { Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap, LineAlignment = StringAlignment.Center })
            g.DrawString(FocusMode.CurrentStep, f, b, textArea, sf);

        using (var br = new SolidBrush(hover == 1 ? Accent : Lav)) g.FillEllipse(br, checkBtn);
        using (var pen = new Pen(hover == 1 ? Color.White : Accent, 2.2f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
        {
            float cx = checkBtn.X, cy = checkBtn.Y, s = bs;
            g.DrawLines(pen, new[] { new PointF(cx + s * .30f, cy + s * .52f), new PointF(cx + s * .44f, cy + s * .66f), new PointF(cx + s * .71f, cy + s * .36f) });
        }
        bool armed = DateTime.Now < stopArmed;
        using (var br = new SolidBrush(armed ? Color.FromArgb(200, 70, 60) : hover == 2 ? Color.FromArgb(250, 228, 226) : Color.FromArgb(244, 242, 248))) g.FillEllipse(br, stopBtn);
        using (var br = new SolidBrush(armed ? Color.White : Color.FromArgb(120, 112, 140)))
        {
            float s = bs * .30f;
            g.FillRectangle(br, stopBtn.X + (bs - s) / 2, stopBtn.Y + (bs - s) / 2, s, s);
        }
        using (var br = new SolidBrush(hover == 3 ? Lav : Color.FromArgb(244, 242, 248))) g.FillEllipse(br, collapseBtn);
        using (var pen = new Pen(hover == 3 ? Accent : Mute, 2.2f * k) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
        {
            float cx = collapseBtn.X, cy = collapseBtn.Y, s = bs;
            g.DrawLines(pen, new[] { new PointF(cx + s * .38f, cy + s * .32f), new PointF(cx + s * .58f, cy + s * .5f), new PointF(cx + s * .38f, cy + s * .68f) });
        }
        if (armed) using (var f = new Font("Segoe UI", 8f)) using (var b = new SolidBrush(Color.FromArgb(200, 70, 60))) g.DrawString(JarvisLauncher.L("Clique encore pour terminer", "Click again to finish"), f, b, pad, H - 22 * k);
        else
        {
            double total = Math.Max(1, FocusMode.EndsAt - FocusMode.StartedAt);
            float frac = (float)Math.Min(1, Math.Max(0, 1 - left.TotalMilliseconds / total));
            var track = new RectangleF(pad, H - 16 * k, W - pad * 2, 5 * k);
            using (var p = FocusMode.Round(track, 2.5f * k)) using (var b = new SolidBrush(Color.FromArgb(236, 232, 248))) g.FillPath(b, p);
            if (frac > 0.01f)
                using (var p = FocusMode.Round(new RectangleF(track.X, track.Y, Math.Max(track.Height, track.Width * frac), track.Height), 2.5f * k))
                using (var b = new LinearGradientBrush(track, Color.FromArgb(124, 77, 255), Color.FromArgb(255, 122, 92), 0f)) g.FillPath(b, p);
        }
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        int h = collapsed ? (collapseBtn.Contains(e.Location) ? 3 : 0)
            : checkBtn.Contains(e.Location) ? 1 : stopBtn.Contains(e.Location) ? 2 : collapseBtn.Contains(e.Location) ? 3 : 0;
        Cursor = h != 0 ? Cursors.Hand : !collapsed && textArea.Contains(e.Location) ? Cursors.Hand : Cursors.SizeAll;
        if (h != hover) { hover = h; Invalidate(); }
        if (!collapsed && textArea.Contains(e.Location))
        {
            if (!tipShown) { tip.Show(FocusMode.CurrentStep, this, e.X + 8, e.Y + 18, 5000); tipShown = true; }
        }
        else if (tipShown) { tip.Hide(this); tipShown = false; }
    }
    protected override void OnMouseLeave(EventArgs e)
    {
        if (tipShown) { tip.Hide(this); tipShown = false; }
        if (hover != 0) { hover = 0; Invalidate(); }
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left) return;
        if (collapseBtn.Contains(e.Location)) { SetCollapsed(!collapsed); return; }
        if (!collapsed)
        {
            if (checkBtn.Contains(e.Location)) { FocusMode.CheckStep(); return; }
            if (stopBtn.Contains(e.Location))
            {
                if (DateTime.Now < stopArmed) { stopArmed = DateTime.MinValue; FocusMode.Stop(); }
                else stopArmed = DateTime.Now.AddSeconds(3);
                Invalidate();
                return;
            }
            if (textArea.Contains(e.Location)) { FocusMode.OpenJarvis(); return; }
        }
        ReleaseCapture();
        SendMessage(Handle, 0xA1 /*WM_NCLBUTTONDOWN*/, (IntPtr)2 /*HTCAPTION*/, IntPtr.Zero);
    }
}

class FocusOverlay : Form
{
    readonly IntPtr distracting;
    readonly string title, pattern;
    readonly bool browser;
    readonly Button back, need;
    readonly System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer { Interval = 1000 };
    bool released;

    public FocusOverlay(IntPtr distractingWindow, string windowTitle, string matched, bool isBrowser)
    {
        distracting = distractingWindow;
        title = windowTitle; pattern = matched; browser = isBrowser;
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        Bounds = Screen.FromHandle(distractingWindow).Bounds;
        BackColor = Color.FromArgb(24, 20, 42);
        Opacity = 0.97;
        DoubleBuffered = true;
        KeyPreview = true;
        Text = "Jarvis focus";
        float k;
        using (var g = CreateGraphics()) k = g.DpiX / 96f;
        back = new Button
        {
            Text = JarvisLauncher.L("Retourner à ma tâche", "Back to my task"),
            FlatStyle = FlatStyle.Flat,
            BackColor = Color.FromArgb(124, 77, 255),
            ForeColor = Color.White,
            Font = new Font("Segoe UI Semibold", 13f),
            Size = new Size((int)(300 * k), (int)(56 * k)),
            Cursor = Cursors.Hand,
        };
        back.FlatAppearance.BorderSize = 0;
        back.FlatAppearance.MouseOverBackColor = Color.FromArgb(140, 98, 255);
        back.Click += (s, e) => FocusMode.Back(distracting, title, browser);
        need = new Button
        {
            Text = JarvisLauncher.L("J'en ai besoin 5 minutes", "I need it for 5 minutes"),
            FlatStyle = FlatStyle.Flat,
            BackColor = Color.FromArgb(24, 20, 42),
            ForeColor = Color.FromArgb(214, 205, 246),
            Font = new Font("Segoe UI", 11f),
            Size = new Size((int)(300 * k), (int)(40 * k)),
            Cursor = Cursors.Hand,
        };
        need.FlatAppearance.BorderColor = Color.FromArgb(90, 80, 130);
        need.FlatAppearance.MouseOverBackColor = Color.FromArgb(40, 34, 66);
        need.Click += (s, e) => FocusMode.Snooze(pattern);
        Controls.Add(back);
        Controls.Add(need);
        Layout += (s, e) =>
        {
            back.Location = new Point((Width - back.Width) / 2, (int)(Height * 0.66));
            need.Location = new Point((Width - need.Width) / 2, back.Bottom + (int)(12 * k));
        };
        timer.Tick += (s, e) => Invalidate();
        timer.Start();
        Shown += (s, e) => back.Focus();
    }

    public void Release() { released = true; Close(); }
    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (!released && e.CloseReason == CloseReason.UserClosing) { e.Cancel = true; FocusMode.Back(distracting, title, browser); return; }
        timer.Dispose();
        base.OnFormClosing(e);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
        float W = Width, H = Height;
        using (var glow = new GraphicsPath())
        {
            glow.AddEllipse(W / 2 - W * .35f, H * .1f, W * .7f, H * .7f);
            using (var b = new PathGradientBrush(glow) { CenterColor = Color.FromArgb(70, 124, 77, 255), SurroundColors = new[] { Color.FromArgb(0, 24, 20, 42) } }) g.FillPath(b, glow);
        }
        var center = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Near, Trimming = StringTrimming.EllipsisWord };
        float colW = Math.Min(W * .8f, 900f), x = (W - colW) / 2;
        using (var f = new Font("Segoe UI", 14f)) using (var b = new SolidBrush(Color.FromArgb(185, 176, 214)))
            g.DrawString(JarvisLauncher.L("Petite pause dans ta distraction. Tu avais décidé de travailler sur :", "A short break from your distraction. You decided to work on:"), f, b, new RectangleF(x, H * .22f, colW, 40), center);
        using (var f = new Font("Segoe UI Semibold", 30f)) using (var b = new SolidBrush(Color.White))
            // a task typed on several lines (#410) stays on one, so the big font does not push it past its box
            g.DrawString(System.Text.RegularExpressions.Regex.Replace(FocusMode.Task, @"\s*[\r\n]+\s*", " · "), f, b, new RectangleF(x, H * .28f, colW, H * .18f), center);
        using (var f = new Font("Segoe UI", 15f)) using (var b = new SolidBrush(Color.FromArgb(214, 205, 246)))
            g.DrawString(JarvisLauncher.L("Étape en cours : ", "Current step: ") + FocusMode.CurrentStep, f, b, new RectangleF(x, H * .48f, colW, 60), center);
        using (var f = new Font("Segoe UI Light", 26f)) using (var b = new SolidBrush(Color.FromArgb(255, 160, 130)))
            g.DrawString(FocusMode.Clock(FocusMode.Left) + JarvisLauncher.L(" restantes", " left"), f, b, new RectangleF(x, H * .555f, colW, 60), center);
        using (var f = new Font("Segoe UI", 10.5f)) using (var b = new SolidBrush(Color.FromArgb(130, 122, 160)))
            g.DrawString(browser
                ? JarvisLauncher.L("Le navigateur reste ouvert : change d'onglet pour reprendre.", "The browser stays open: switch tabs to get back to work.")
                : JarvisLauncher.L("Cette fenêtre sera réduite, rien n'est fermé.", "This window will be minimised, nothing is closed."),
                f, b, new RectangleF(x, need.Bottom + 18, colW, 30), center);
    }
}

static class Net
{
    public static bool PortOpen()
    {
        try
        {
            using (var c = new TcpClient())
            {
                var r = c.BeginConnect("127.0.0.1", JarvisLauncher.Port, null, null);
                return r.AsyncWaitHandle.WaitOne(300) && c.Connected;
            }
        }
        catch { return false; }
    }

    public static string[] MeetingStartingNow()
    {
        var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/agenda/now");
        req.Proxy = null;
        req.Timeout = 20000;
        string body;
        using (var resp = req.GetResponse())
        using (var sr = new StreamReader(resp.GetResponseStream(), Encoding.UTF8)) body = sr.ReadToEnd();
        var json = new System.Web.Script.Serialization.JavaScriptSerializer().DeserializeObject(body) as System.Collections.Generic.Dictionary<string, object>;
        if (json == null || !json.ContainsKey("event")) return null;
        var ev = json["event"] as System.Collections.Generic.Dictionary<string, object>;
        if (ev == null) return null;
        string start = Convert.ToString(ev["start"]);
        string time = DateTime.Parse(start, null, System.Globalization.DateTimeStyles.RoundtripKind).ToLocalTime().ToString("HH:mm");
        return new[] { Convert.ToString(ev["id"]), Convert.ToString(ev["title"]), time };
    }

    public static void PostJson(string path, Dictionary<string, object> d)
    {
        try
        {
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + path);
            req.Method = "POST";
            req.ContentType = "application/json";
            req.Proxy = null;
            req.Timeout = 3000;
            var body = Encoding.UTF8.GetBytes(new System.Web.Script.Serialization.JavaScriptSerializer().Serialize(d));
            using (var st = req.GetRequestStream()) st.Write(body, 0, body.Length);
            using (req.GetResponse()) { }
        }
        catch { }
    }

    // Raw audio for the live stream (#159): short time limit, a lost piece only costs a moment of live text.
    public static void PostBytes(string path, byte[] body)
    {
        try
        {
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + path);
            req.Method = "POST";
            req.ContentType = "application/octet-stream";
            req.Proxy = null;
            req.Timeout = 2000;
            using (var st = req.GetRequestStream()) st.Write(body, 0, body.Length);
            using (req.GetResponse()) { }
        }
        catch { }
    }

    public static void PostHotkey(string action)
    {
        try
        {
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/hotkey");
            req.Method = "POST";
            req.ContentType = "application/json";
            req.Proxy = null;      // Skipping the proxy lookup avoids a delay on every local request.
            req.Timeout = 2000;
            var body = Encoding.UTF8.GetBytes("{\"action\":\"" + action + "\"}");
            using (var s = req.GetRequestStream()) s.Write(body, 0, body.Length);
            using (req.GetResponse()) { }
        }
        catch { }
    }
}

static class Win
{
    public static readonly UIntPtr Marker = (UIntPtr)0x4A525653;

    // "Animation effects" turned off in Windows (#521): the spheres stay still. Read again every 5 s.
    [DllImport("user32.dll")] static extern bool SystemParametersInfo(uint action, uint param, out bool value, uint flags);
    static bool reducedMotion;
    static DateTime motionAt = DateTime.MinValue;
    public static bool ReducedMotion
    {
        get
        {
            if ((DateTime.UtcNow - motionAt).TotalSeconds > 5)
            {
                motionAt = DateTime.UtcNow;
                bool on;
                reducedMotion = SystemParametersInfo(0x1042 /*SPI_GETCLIENTAREAANIMATION*/, 0, out on, 0) && !on;
            }
            return reducedMotion;
        }
    }

    public delegate IntPtr LowLevelKeyboardProc(int nCode, IntPtr wParam, IntPtr lParam);
    delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    public struct KBDLLHOOKSTRUCT { public uint vkCode, scanCode, flags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; public POINT(int x, int y) { X = x; Y = y; } }
    [StructLayout(LayoutKind.Sequential)] struct SIZE { public int W, H; public SIZE(int w, int h) { W = w; H = h; } }
    [StructLayout(LayoutKind.Sequential, Pack = 1)] struct BLENDFUNCTION { public byte Op, Flags, Alpha, Format; }

    [DllImport("user32.dll", SetLastError = true)] public static extern IntPtr SetWindowsHookEx(int idHook, LowLevelKeyboardProc fn, IntPtr hMod, uint threadId);
    [DllImport("user32.dll")] public static extern bool UnhookWindowsHookEx(IntPtr hhk);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr CallNextHookEx(IntPtr hhk, int nCode, IntPtr wParam, IntPtr lParam);
    [DllImport("kernel32.dll", CharSet = CharSet.Auto)] public static extern IntPtr GetModuleHandle(string name);
    [DllImport("user32.dll")] static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumWindowsProc fn, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int vk);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("user32.dll")] static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref POINT pos, ref SIZE size, IntPtr src, ref POINT srcPos, int key, ref BLENDFUNCTION blend, int flags);

    // A no-op key press hides the Start menu and lets Jarvis take the foreground.
    public static void SendMaskKey()
    {
        keybd_event(0xE8, 0, 0, Marker);
        keybd_event(0xE8, 0, 2, Marker);
    }

    public static void ApplyLayered(Form f, Bitmap bmp)
    {
        IntPtr screen = GetDC(IntPtr.Zero), mem = CreateCompatibleDC(screen);
        IntPtr hbmp = bmp.GetHbitmap(Color.FromArgb(0)), old = SelectObject(mem, hbmp);
        try
        {
            var size = new SIZE(bmp.Width, bmp.Height);
            var src = new POINT(0, 0);
            var pos = new POINT(f.Left, f.Top);
            var blend = new BLENDFUNCTION { Op = 0, Flags = 0, Alpha = 255, Format = 1 /*AC_SRC_ALPHA*/ };
            UpdateLayeredWindow(f.Handle, screen, ref pos, ref size, mem, ref src, 0, ref blend, 2 /*ULW_ALPHA*/);
        }
        finally
        {
            SelectObject(mem, old);
            DeleteObject(hbmp);
            DeleteDC(mem);
            ReleaseDC(IntPtr.Zero, screen);
        }
    }

    // Chrome may prefix the title with the app name ("Jarvis - Jarvis · écoute").
    static bool IsJarvisTitle(string t)
    {
        if (t.StartsWith("Jarvis - ")) t = t.Substring(9);
        return t == "Jarvis" || t.StartsWith("Jarvis · ");
    }

    public static string WindowTitle(IntPtr h)
    {
        var title = new StringBuilder(128);
        GetWindowText(h, title, 128);
        return title.ToString();
    }

    public static string WindowClass(IntPtr h)
    {
        var cls = new StringBuilder(128);
        GetClassName(h, cls, 128);
        return cls.ToString();
    }

    // Same, but the off-screen window used for a dictation does not count: for the user, Jarvis is closed.
    public static IntPtr FindShownJarvisWindow()
    {
        IntPtr h = FindJarvisWindow();
        return h != IntPtr.Zero && h == HiddenHost ? IntPtr.Zero : h;
    }

    public static IntPtr FindJarvisWindow()
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) =>
        {
            if (!IsWindowVisible(h)) return true;
            if (WindowClass(h) != "Chrome_WidgetWin_1") return true;
            if (IsJarvisTitle(WindowTitle(h))) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static uint WindowPid(IntPtr h)
    {
        uint pid;
        GetWindowThreadProcessId(h, out pid);
        return pid;
    }

    static readonly string[] captureTools = { "snippingtool", "screenclippinghost", "screensketch", "sharex", "greenshot", "lightshot", "snagit32", "snagiteditor", "flameshot" };
    static uint lastCapturePid;
    static bool lastCaptureResult;

    // Snipping Tool (Win + Shift + S, Print Screen) and common third-party capture tools.
    public static bool IsCaptureTool(uint pid)
    {
        if (pid == 0) return false;
        if (pid == lastCapturePid) return lastCaptureResult;
        bool hit = false;
        try { using (var p = Process.GetProcessById((int)pid)) hit = Array.IndexOf(captureTools, p.ProcessName.ToLowerInvariant()) >= 0; } catch { }
        lastCapturePid = pid;
        lastCaptureResult = hit;
        return hit;
    }

    public static bool IsShellWindow(IntPtr h)
    {
        string c = WindowClass(h);
        return c == "Shell_TrayWnd" || c == "Shell_SecondaryTrayWnd" || c == "Windows.UI.Core.CoreWindow" ||
               c == "NotifyIconOverflowWindow" || c == "TopLevelWindowForOverflowXamlIsland" ||
               c == "XamlExplorerHostIslandWindow" || c == "ForegroundStaging" || c == "MultitaskingViewFrame" ||
               c == "TaskSwitcherWnd" || c == "#32768" /* context menu */;
    }

    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);

    // DWM bounds exclude the invisible borders of Windows 10/11.
    static bool VisibleRect(IntPtr h, out RECT r)
    {
        if (DwmGetWindowAttribute(h, 9 /*DWMWA_EXTENDED_FRAME_BOUNDS*/, out r, Marshal.SizeOf(typeof(RECT))) == 0) return true;
        return GetWindowRect(h, out r);
    }

    public static bool Covers(IntPtr top, IntPtr below)
    {
        string c = WindowClass(top);
        if (c == "Progman" || c == "WorkerW") return false;
        if (IsIconic(top)) return false;
        RECT a, b;
        if (!VisibleRect(top, out a) || !VisibleRect(below, out b)) return false;
        int w = Math.Min(a.Right, b.Right) - Math.Max(a.Left, b.Left);
        int hgt = Math.Min(a.Bottom, b.Bottom) - Math.Max(a.Top, b.Top);
        if (w <= 0 || hgt <= 0) return false;
        double area = Math.Max(1.0, (double)(b.Right - b.Left) * (b.Bottom - b.Top));
        return (double)w * hgt / area > 0.03;
    }

    public static void Minimize(IntPtr h) { ShowWindow(h, 6 /*SW_MINIMIZE*/); }
    public static void ShowNoActivate(IntPtr h) { ShowWindow(h, 4 /*SW_SHOWNOACTIVATE*/); }
    public static void MinimizeNoActivate(IntPtr h) { ShowWindow(h, 7 /*SW_SHOWMINNOACTIVE*/); }
    public static void Hide(IntPtr h) { ShowWindow(h, 0 /*SW_HIDE*/); }
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr h);

    public static void Activate(IntPtr h)
    {
        SendMaskKey();
        if (IsIconic(h)) ShowWindow(h, 9 /*SW_RESTORE*/);
        SetForegroundWindow(h);
    }

    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)] struct InputUnion { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public InputUnion u; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);

    public static void TypeText(string text)
    {
        var list = new List<INPUT>();
        foreach (char ch in text)
        {
            if (ch == '\r') continue;
            if (ch == '\n')
            {
                list.Add(Key(0x0D, (char)0, 0)); list.Add(Key(0x0D, (char)0, 2));
                continue;
            }
            list.Add(Key(0, ch, 4 /*KEYEVENTF_UNICODE*/));
            list.Add(Key(0, ch, 4 | 2 /*KEYUP*/));
        }
        int size = Marshal.SizeOf(typeof(INPUT));
        for (int i = 0; i < list.Count; i += 100)
        {
            var batch = list.Skip(i).Take(100).ToArray();
            SendInput((uint)batch.Length, batch, size);
            Thread.Sleep(5);
        }
    }

    static INPUT Key(ushort vk, char ch, uint flags)
    {
        var inp = new INPUT { type = 1 /*INPUT_KEYBOARD*/ };
        inp.u.ki = new KEYBDINPUT { wVk = vk, wScan = ch, dwFlags = flags, dwExtraInfo = Marker };
        return inp;
    }

    // Pre-grant the mic in Jarvis's own Chrome profile, so Chrome stops asking on every visit.
    public static void EnsureMicPermission()
    {
        try
        {
            // Chrome must not be running with this profile, or it rewrites the file.
            string lockFile = Path.Combine(JarvisLauncher.ProfileDir, "lockfile");
            if (File.Exists(lockFile))
            {
                try { using (File.Open(lockFile, FileMode.Open, FileAccess.ReadWrite, FileShare.None)) { } }
                catch { return; }
            }
            string dir = Path.Combine(JarvisLauncher.ProfileDir, "Default");
            string prefsFile = Path.Combine(dir, "Preferences");
            Directory.CreateDirectory(dir);
            var json = new System.Web.Script.Serialization.JavaScriptSerializer { MaxJsonLength = int.MaxValue, RecursionLimit = 1000 };
            var root = File.Exists(prefsFile)
                ? json.DeserializeObject(File.ReadAllText(prefsFile)) as System.Collections.Generic.Dictionary<string, object>
                : new System.Collections.Generic.Dictionary<string, object>();
            if (root == null) return;

            Func<System.Collections.Generic.Dictionary<string, object>, string, System.Collections.Generic.Dictionary<string, object>> child = (d, k) =>
            {
                object v;
                var c = d.TryGetValue(k, out v) ? v as System.Collections.Generic.Dictionary<string, object> : null;
                if (c == null) { c = new System.Collections.Generic.Dictionary<string, object>(); d[k] = c; }
                return c;
            };
            var mic = child(child(child(child(root, "profile"), "content_settings"), "exceptions"), "media_stream_mic");
            string key = JarvisLauncher.Url + ",*";
            object existing;
            if (mic.TryGetValue(key, out existing))
            {
                var e = existing as System.Collections.Generic.Dictionary<string, object>;
                if (e != null && Convert.ToInt32(e.ContainsKey("setting") ? e["setting"] : 0) == 1 && !e.ContainsKey("expiration"))
                    return;
            }
            mic[key] = new System.Collections.Generic.Dictionary<string, object>
            {
                { "last_modified", (DateTime.UtcNow.ToFileTimeUtc() / 10).ToString() },
                { "setting", 1 }
            };
            string tmp = prefsFile + ".jarvis-tmp";
            File.WriteAllText(tmp, json.Serialize(root));
            if (File.Exists(prefsFile)) File.Replace(tmp, prefsFile, null);
            else File.Move(tmp, prefsFile);
        }
        catch (Exception e) { JarvisLauncher.Log("Autorisation micro : " + e.Message); }
    }

    public static bool ForegroundIsFullscreen(IntPtr self)
    {
        IntPtr h = GetForegroundWindow();
        if (h == IntPtr.Zero || h == self) return false;
        var cls = new StringBuilder(64);
        GetClassName(h, cls, 64);
        string c = cls.ToString();
        if (c == "Progman" || c == "WorkerW" || c == "Shell_TrayWnd" || c == "Shell_SecondaryTrayWnd") return false;
        RECT r;
        if (!GetWindowRect(h, out r)) return false;
        var bounds = Screen.FromHandle(h).Bounds;
        return r.Left <= bounds.Left && r.Top <= bounds.Top && r.Right >= bounds.Right && r.Bottom >= bounds.Bottom;
    }

    public static void BringToFront(IntPtr h)
    {
        SendMaskKey();
        if (IsIconic(h)) ShowWindow(h, 9 /*SW_RESTORE*/);
        SetForegroundWindow(h);
        if (GetForegroundWindow() != h)
        {
            // Last resort: minimise then restore, without attaching input to other programs.
            ShowWindow(h, 6 /*SW_MINIMIZE*/);
            ShowWindow(h, 9 /*SW_RESTORE*/);
        }
    }

    // Page window opened only to run a dictation while Jarvis is closed: off-screen, no taskbar button.
    public static IntPtr HiddenHost = IntPtr.Zero;
    static bool hiddenOpening;
    [DllImport("user32.dll", EntryPoint = "GetWindowLong")] static extern int GetExStyle(IntPtr h, int index);
    [DllImport("user32.dll", EntryPoint = "SetWindowLong")] static extern int SetExStyle(IntPtr h, int index, int value);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);

    // Tool windows and windows without WS_EX_APPWINDOW have no taskbar button; the window must be re-shown for the change to apply.
    static void SetTaskbarButton(IntPtr h, bool on)
    {
        int ex = GetExStyle(h, -20 /*GWL_EXSTYLE*/);
        ex = on ? (ex & ~0x80 /*WS_EX_TOOLWINDOW*/) | 0x40000 /*WS_EX_APPWINDOW*/
                : (ex | 0x80) & ~0x40000;
        ShowWindow(h, 0 /*SW_HIDE*/);
        SetExStyle(h, -20, ex);
        ShowWindow(h, 8 /*SW_SHOWNA*/);
    }

    public static void OpenHidden(string browser, IntPtr target)
    {
        if (hiddenOpening || FindJarvisWindow() != IntPtr.Zero) return;
        EnsureMicPermission();
        // The position is on the command line so the window is never created on a visible part of the screen.
        try { Process.Start(new ProcessStartInfo(browser, AppArgs() + " --window-position=-32000,-32000") { UseShellExecute = false }); } catch { return; }
        hiddenOpening = true;
        var t = new System.Windows.Forms.Timer { Interval = 20 };
        int tries = 0, settle = -1;
        t.Tick += (s, e) =>
        {
            if (settle < 0)
            {
                IntPtr w = FindJarvisWindow();
                if (w != IntPtr.Zero)
                {
                    // Chrome may ignore the position (profile already running): move it away anyway, behind everything, without activation.
                    SetWindowPos(w, (IntPtr)1 /*HWND_BOTTOM*/, -32000, -32000, 0, 0, 0x0001 | 0x0010 /*SWP_NOSIZE | SWP_NOACTIVATE*/);
                    SetTaskbarButton(w, false);
                    HiddenHost = w;
                    settle = 15;   // Chrome activates its new window a few ticks later: give the focus back to the target app
                }
                else
                {
                    if (++tries > 500) { t.Stop(); t.Dispose(); hiddenOpening = false; }
                    return;
                }
            }
            IntPtr fg = GetForegroundWindow();
            if (target != IntPtr.Zero && IsWindow(target) && fg != target && fg != IntPtr.Zero && WindowPid(fg) == WindowPid(HiddenHost))
                Activate(target);
            if (--settle <= 0) { t.Stop(); t.Dispose(); hiddenOpening = false; }
        };
        t.Start();
    }

    public static void CloseHidden()
    {
        IntPtr h = HiddenHost;
        HiddenHost = IntPtr.Zero;
        if (h != IntPtr.Zero && IsWindow(h)) PostMessage(h, 0x0010 /*WM_CLOSE*/, IntPtr.Zero, IntPtr.Zero);
    }

    // The user asked for Jarvis while the dictation host was off-screen: it becomes a normal window.
    static void Reveal(IntPtr h)
    {
        HiddenHost = IntPtr.Zero;
        SetTaskbarButton(h, true);
        RECT r;
        var wa = Screen.PrimaryScreen.WorkingArea;
        int w = 600, hh = 920;
        if (GetWindowRect(h, out r)) { w = r.Right - r.Left; hh = r.Bottom - r.Top; }
        int x = wa.Left + Math.Max(0, (wa.Width - w) / 2), y = wa.Top + Math.Max(0, (wa.Height - hh) / 2);
        SetWindowPos(h, IntPtr.Zero, x, y, 0, 0, 0x0001 | 0x0010);
    }

    // Whichever window opens first starts the browser, and its options then hold for every window: the Assistant
    // opened while Jarvis is closed must pass the same ones.
    public static string AppArgs(string page = "", int width = 600, int height = 920)
    {
        return "--app=" + JarvisLauncher.Url + page +
                      " --user-data-dir=\"" + JarvisLauncher.ProfileDir + "\"" +
                      " --no-first-run --no-default-browser-check --window-size=" + width + "," + height +
                      " --autoplay-policy=no-user-gesture-required" +          // lets Jarvis speak without a prior click
                      " --disable-features=CalculateNativeWinOcclusion" +       // keeps listening behind other windows
                      " --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows";
    }

    public static void FocusOrOpen(string browser, bool wait)
    {
        IntPtr h = FindJarvisWindow();
        if (h != IntPtr.Zero)
        {
            if (h == HiddenHost) Reveal(h);
            BringToFront(h);
            return;
        }

        string args = AppArgs();
        EnsureMicPermission();
        try { Process.Start(new ProcessStartInfo(browser, args) { UseShellExecute = false }); } catch { return; }
        if (!wait) return;

        var t = new System.Windows.Forms.Timer { Interval = 200 };
        int tries = 0;
        t.Tick += (s, e) =>
        {
            IntPtr w = FindJarvisWindow();
            if (w != IntPtr.Zero || ++tries > 40)
            {
                t.Stop(); t.Dispose();
                if (w != IntPtr.Zero) BringToFront(w);
            }
        };
        t.Start();
    }

    public static string FindNode()
    {
        // The installer ships its own Node.js next to Jarvis.exe; one installed on the PC is only a fallback (older installs).
        var candidates = new List<string> { Path.Combine(JarvisLauncher.AppDir, "node", "node.exe") };
        candidates.AddRange((Environment.GetEnvironmentVariable("PATH") ?? "")
            .Split(';')
            .Where(d => d.Trim().Length > 0)
            .Select(d => Path.Combine(d.Trim().Trim('"'), "node.exe")));
        candidates.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "nodejs", "node.exe"));
        candidates.Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "nodejs", "node.exe"));
        foreach (var c in candidates) { try { if (File.Exists(c)) return c; } catch { } }
        return null;
    }

    public static string FindBrowser()
    {
        string pf = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
        string pf86 = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86);
        string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        var candidates = new[]
        {
            AppPath("chrome.exe"),
            Path.Combine(pf, @"Google\Chrome\Application\chrome.exe"),
            Path.Combine(pf86, @"Google\Chrome\Application\chrome.exe"),
            Path.Combine(local, @"Google\Chrome\Application\chrome.exe"),
            AppPath("msedge.exe"),
            Path.Combine(pf86, @"Microsoft\Edge\Application\msedge.exe"),
            Path.Combine(pf, @"Microsoft\Edge\Application\msedge.exe"),
        };
        return candidates.FirstOrDefault(c => !string.IsNullOrEmpty(c) && File.Exists(c));
    }

    static string AppPath(string exe)
    {
        foreach (var root in new[] { Registry.CurrentUser, Registry.LocalMachine })
        {
            try
            {
                using (var k = root.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\" + exe))
                {
                    var v = k == null ? null : k.GetValue("") as string;
                    if (!string.IsNullOrEmpty(v)) return v.Trim('"');
                }
            }
            catch { }
        }
        return null;
    }
}
