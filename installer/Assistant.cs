// The Assistant (#251): Ctrl + click on the small sphere. Jarvis.exe captures the window the user is on (the visible part,
// its whole text through UI Automation, hidden parts included, or successive captures while scrolling when it exposes no
// text), posts it to /api/assistant/context, then opens the Assistant's chat window (public/assistant.html) next to the sphere.
// Caps: 40 000 characters of text; 8 screens or 20 000 px of scrolling, stopped when the content no longer changes,
// then the scroll goes back where it was. Sensitive windows (Actions.Blocked) are never read.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Net;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Forms;

static class AssistantWindow
{
    public const string Title = "Assistant Jarvis";   // <title> of public/assistant.html
    const int TextMax = 40000, MaxScreens = 8, MaxScrollPx = 20000, TreeMax = 3000;

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
    [StructLayout(LayoutKind.Sequential)] struct RC { public int Left, Top, Right, Bottom; }

    static volatile bool busy;
    public static bool Busy { get { return busy; } }
    static bool opening;   // the browser is starting (UI thread only): a second Ctrl + click must not open a second window
    static string browser;
    static Action<Action> onUi;
    static Func<Point> anchor;
    static Action afterReduce;

    public static void Init(string browserPath, Action<Action> ui, Func<Point> anchorPoint, Action reduced = null) { browser = browserPath; onUi = ui; anchor = anchorPoint; afterReduce = reduced; }

    // The Assistant is Jarvis reduced (#441): the big window steps aside whenever the small one opens, so the two
    // are never on screen together. Minimized, not closed: a meeting keeps recording (Jarvis.exe records it, and
    // the page runs with background throttling off), and the taskbar button brings it back.
    static void ReduceMain()
    {
        IntPtr main = Win.FindShownJarvisWindow();
        if (main == IntPtr.Zero || Win.IsIconic(main)) return;
        Win.MinimizeNoActivate(main);
        if (afterReduce != null) afterReduce();
    }

    public static IntPtr Find() { return FindWindow("Chrome_WidgetWin_1", Title); }
    public static bool IsAssistant(IntPtr h) { return h != IntPtr.Zero && Win.WindowTitle(h) == Title && Win.WindowClass(h) == "Chrome_WidgetWin_1"; }

    // Ctrl + click on the sphere (the window in front), or the page asking (the last window used before Jarvis).
    public static void Start(IntPtr target)
    {
        if (busy) return;
        busy = true;
        ThreadPool.QueueUserWorkItem(_ =>
        {
            var d = new Dictionary<string, object>();
            var watch = Stopwatch.StartNew();
            try { Grab(target, d); }
            catch (Exception e) { d.Clear(); d["error"] = JarvisLauncher.L("La capture de la fenêtre a échoué (", "The window capture failed (") + e.Message + ")."; }
            Post(d);
            JarvisLauncher.Log("Assistant : capture en " + watch.ElapsedMilliseconds + " ms" + (d.ContainsKey("error") ? " (échec)" : ""));
            busy = false;
            if (onUi != null) onUi(Open);
        });
    }

    public static void FromServer() { Start(ScreenGrab.TargetFor(Win.GetForegroundWindow())); }

    // "Agrandir" (#340, from the Assistant): the Dialogue takes over the conversation; the small window steps
    // aside (hidden, its chat kept for "Réduire"), Jarvis's main window comes forward.
    public static void OpenDialogue()
    {
        IntPtr h = Find();
        if (h != IntPtr.Zero) Win.Hide(h);
        if (onUi == null) return;
        onUi(() => Win.FocusOrOpen(browser, true));
    }

    // "Réduire" (#340, from the Dialogue): back to the small window next to the sphere, same conversation
    // (no new capture). A window that was closed starts again with an empty chat.
    public static void Reopen()
    {
        if (onUi == null) return;
        onUi(() =>
        {
            IntPtr h = Find();
            if (h == IntPtr.Zero) { Open(); return; }
            ReduceMain();
            Show(h, Spot(Dpi()));
        });
    }

    // The link under "Modèle hors limite" (#304): Jarvis's main window, on Réglages > Intelligence artificielle.
    // A page still opening gets the hotkey replayed by the server.
    public static void OpenAiSettings()
    {
        if (onUi == null) return;
        onUi(() => Win.FocusOrOpen(browser, true));
        ThreadPool.QueueUserWorkItem(_ => Net.PostHotkey("open-ai-settings"));
    }

    public static void OpenConnectorsSettings()
    {
        if (onUi == null) return;
        onUi(() => Win.FocusOrOpen(browser, true));
        ThreadPool.QueueUserWorkItem(_ => Net.PostHotkey("open-connectors-settings"));
    }

    static void Grab(IntPtr h, Dictionary<string, object> d)
    {
        if (h == IntPtr.Zero || !Win.IsWindow(h) || IsAssistant(h)) { d["error"] = JarvisLauncher.L("Je ne sais pas encore quelle fenêtre regarder : clique dans la fenêtre à me montrer, puis refais Ctrl + clic sur la sphère.", "I don't know which window to look at yet: click in the window to show me, then Ctrl + click the sphere again."); return; }
        string blocked = Actions.Blocked(h);
        if (blocked != null) { d["error"] = blocked; return; }
        if (Win.IsIconic(h)) { d["error"] = JarvisLauncher.L("Cette fenêtre est réduite : affiche-la, puis refais Ctrl + clic sur la sphère.", "This window is minimised: bring it back, then Ctrl + click the sphere again."); return; }
        d["hwnd"] = h.ToInt64().ToString();
        d["title"] = Win.WindowTitle(h);
        d["app"] = Actions.ProcessOf(h);
        using (var bmp = Capture(h)) if (bmp != null) d["image"] = Encode(bmp, 1600, 80);

        string source = "";
        bool truncated = false;
        string text = "";
        try { text = ReadText(h, out source, out truncated); } catch (Exception e) { JarvisLauncher.Log("Assistant : lecture du texte impossible (" + e.Message + ")"); }
        d["text"] = text;
        d["source"] = source;
        d["truncated"] = truncated;
        // Little or no text (a picture, a canvas, an app without accessibility): successive captures while scrolling.
        if (source != "document" && text.Trim().Length < 1500)
        {
            try { ScrollFrames(h, d); } catch (Exception e) { JarvisLauncher.Log("Assistant : défilement impossible (" + e.Message + ")"); }
        }
    }

    // ---- the whole text through UI Automation ----
    static string ReadText(IntPtr h, out string source, out bool truncated)
    {
        source = "";
        truncated = false;
        var root = AutomationElement.FromHandle(h);
        var sb = new StringBuilder();
        // The largest element with a text pattern (web page, mail body, document) gives its whole text, scrolled out or not.
        AutomationElement doc = null;
        double best = 0;
        var cond = new AndCondition(new PropertyCondition(AutomationElement.IsTextPatternAvailableProperty, true), new PropertyCondition(AutomationElement.IsPasswordProperty, false));
        var found = root.FindAll(TreeScope.Subtree, cond);
        for (int i = 0; i < found.Count && i < 60; i++)
        {
            try
            {
                var r = found[i].Current.BoundingRectangle;
                double area = r.IsEmpty ? 0 : r.Width * r.Height;
                if (area > best) { best = area; doc = found[i]; }
            }
            catch { }
        }
        if (doc != null)
        {
            try
            {
                var tp = (TextPattern)doc.GetCurrentPattern(TextPattern.Pattern);
                string t = tp.DocumentRange.GetText(TextMax + 1) ?? "";
                if (t.Trim().Length >= 200) { sb.Append(t); source = "document"; }
                else doc = null;
            }
            catch { doc = null; }
        }
        // The rest of the window (list of mails, buttons, fields), hidden parts included.
        if (sb.Length < TextMax)
        {
            var other = new StringBuilder();
            var seen = new HashSet<string>();
            int count = 0;
            Walk(root, doc, TreeWalker.ControlViewWalker, other, seen, ref count, 0);
            if (other.Length > 0)
            {
                if (sb.Length > 0) sb.Append("\n\n— " + JarvisLauncher.L("Autres éléments de la fenêtre", "Other parts of the window") + " —\n");
                else source = "tree";
                sb.Append(other);
            }
        }
        if (sb.Length > TextMax) { truncated = true; sb.Length = TextMax; }
        return sb.ToString();
    }

    static void Walk(AutomationElement el, AutomationElement skip, TreeWalker w, StringBuilder sb, HashSet<string> seen, ref int count, int depth)
    {
        if (el == null || depth > 30 || count > TreeMax || sb.Length > TextMax) return;
        count++;
        try
        {
            if (skip != null && Automation.Compare(el, skip)) return;
            var c = el.Current;
            if (c.IsPassword) return;
            string t = (c.Name ?? "").Trim();
            object vp;
            if (el.TryGetCurrentPattern(ValuePattern.Pattern, out vp))
            {
                string v = (((ValuePattern)vp).Current.Value ?? "").Trim();
                if (v != "" && v != t) t = t == "" ? v : t + " : " + v;
            }
            if (t != "" && t.Length < 4000 && seen.Add(t)) sb.AppendLine(t);
        }
        catch { return; }
        AutomationElement child = null;
        try { child = w.GetFirstChild(el); } catch { }
        while (child != null && count <= TreeMax)
        {
            Walk(child, skip, w, sb, seen, ref count, depth + 1);
            try { child = w.GetNextSibling(child); } catch { child = null; }
        }
    }

    // ---- successive captures while scrolling (UI Automation scroll: no key, no focus change) ----
    static void ScrollFrames(IntPtr h, Dictionary<string, object> d)
    {
        var root = AutomationElement.FromHandle(h);
        var list = root.FindAll(TreeScope.Subtree, new PropertyCondition(AutomationElement.IsScrollPatternAvailableProperty, true));
        ScrollPattern sp = null;
        double best = 0;
        for (int i = 0; i < list.Count && i < 60; i++)
        {
            try
            {
                var p = (ScrollPattern)list[i].GetCurrentPattern(ScrollPattern.Pattern);
                if (!p.Current.VerticallyScrollable || p.Current.VerticalViewSize >= 100) continue;
                var r = list[i].Current.BoundingRectangle;
                double area = r.IsEmpty ? 0 : r.Width * r.Height;
                if (area > best) { best = area; sp = p; }
            }
            catch { }
        }
        if (sp == null) { d["scroll"] = "none"; return; }
        double start = sp.Current.VerticalScrollPercent;
        var frames = new List<string>();
        string stop = "cap";
        bool restored = false;
        try
        {
            sp.SetScrollPercent(ScrollPattern.NoScroll, 0);
            Thread.Sleep(400);
            long prev = -1;
            int px = 0;
            for (int i = 0; i < MaxScreens; i++)
            {
                if (Actions.Stopped) { stop = "same"; break; }
                using (var bmp = Capture(h))
                {
                    if (bmp == null) break;
                    long sig = Signature(bmp);
                    if (sig == prev) { stop = "same"; break; }
                    prev = sig;
                    frames.Add(Encode(bmp, 1280, 70));
                    px += bmp.Height;
                }
                if (sp.Current.VerticalScrollPercent >= 99.5) { stop = "end"; break; }
                if (px >= MaxScrollPx) { stop = "cap"; break; }
                sp.Scroll(ScrollAmount.NoAmount, ScrollAmount.LargeIncrement);
                Thread.Sleep(400);
            }
        }
        finally
        {
            try { if (start >= 0) sp.SetScrollPercent(ScrollPattern.NoScroll, start); restored = true; } catch { }
        }
        d["frames"] = frames.ToArray();
        d["scroll"] = stop;
        d["restored"] = restored;
    }

    // A coarse print of the picture: the same twice in a row means the scroll did nothing.
    static long Signature(Bitmap b)
    {
        long s = 17;
        for (int y = 0; y < 24; y++)
            for (int x = 0; x < 24; x++)
            {
                Color c = b.GetPixel(Math.Min(b.Width - 1, (x * 2 + 1) * b.Width / 48), Math.Min(b.Height - 1, (y * 2 + 1) * b.Height / 48));
                s = unchecked(s * 31 + ((c.R >> 3) << 10 | (c.G >> 3) << 5 | (c.B >> 3)));
            }
        return s;
    }

    static Bitmap Capture(IntPtr h)
    {
        RC r;
        if (!GetWindowRect(h, out r)) return null;
        int w = r.Right - r.Left, ht = r.Bottom - r.Top;
        if (w < 20 || ht < 20) return null;
        var bmp = new Bitmap(w, ht, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(bmp))
        {
            IntPtr hdc = g.GetHdc();
            bool ok = false;
            try { ok = PrintWindow(h, hdc, 2 /*PW_RENDERFULLCONTENT*/); } finally { g.ReleaseHdc(hdc); }
            if (!ok || ScreenGrab.LooksBlank(bmp)) g.CopyFromScreen(r.Left, r.Top, 0, 0, new Size(w, ht));
        }
        return bmp;
    }

    static string Encode(Bitmap bmp, int maxSide, long quality)
    {
        double k = Math.Min(1.0, Math.Min((double)maxSide / bmp.Width, (double)maxSide / bmp.Height));
        int nw = Math.Max(1, (int)(bmp.Width * k)), nh = Math.Max(1, (int)(bmp.Height * k));
        using (var small = new Bitmap(nw, nh))
        {
            using (var g = Graphics.FromImage(small))
            {
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.DrawImage(bmp, 0, 0, nw, nh);
            }
            return Convert.ToBase64String(ScreenGrab.Jpeg(small, quality));
        }
    }

    static void Post(Dictionary<string, object> d)
    {
        try
        {
            var req = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + JarvisLauncher.Port + "/api/assistant/context");
            req.Method = "POST";
            req.ContentType = "application/json";
            req.Proxy = null;
            req.Timeout = 30000;
            var ser = new System.Web.Script.Serialization.JavaScriptSerializer();
            ser.MaxJsonLength = 30000000;
            var body = Encoding.UTF8.GetBytes(ser.Serialize(d));
            using (var st = req.GetRequestStream()) st.Write(body, 0, body.Length);
            using (req.GetResponse()) { }
        }
        catch (Exception e) { JarvisLauncher.Log("Assistant : envoi de la capture impossible (" + e.Message + ")"); }
    }

    // ---- the chat window: a small Chrome app window next to the sphere (UI thread) ----
    static float Dpi()
    {
        float k = 1f;
        try { using (var g = Graphics.FromHwnd(IntPtr.Zero)) k = g.DpiX / 96f; } catch { }
        return k;
    }

    // its place: to the left of the sphere and above it, inside the screen
    static Rectangle Spot(float k)
    {
        int w = (int)(440 * k), h = (int)(640 * k);
        Point a = anchor != null ? anchor() : Point.Empty;
        var wa = Screen.FromPoint(a).WorkingArea;
        if (a == Point.Empty) a = new Point(wa.Right - 24, wa.Bottom - 24);
        return new Rectangle(
            Math.Max(wa.Left, Math.Min(a.X - w - (int)(16 * k), wa.Right - w)),
            Math.Max(wa.Top, Math.Min(a.Y - h + (int)(60 * k), wa.Bottom - h)),
            w, h);
    }

    // The window may be hidden ("Agrandir" hides it, and it stays so once Jarvis is closed) or minimised:
    // placing and activating it is not enough, it has to be shown.
    static void Show(IntPtr h, Rectangle r)
    {
        if (Win.IsIconic(h)) Win.ShowNoActivate(h);   // restored first, or the place set below would be lost
        Win.SetWindowPos(h, IntPtr.Zero, r.X, r.Y, r.Width, r.Height, 0x0004 /*NOZORDER*/);
        Win.ShowNoActivate(h);
        Win.BringToFront(h);
    }

    static void Open()
    {
        if (opening) return;
        ReduceMain();
        float k = Dpi();
        Rectangle r = Spot(k);

        IntPtr existing = Find();
        if (existing != IntPtr.Zero)
        {
            JarvisLauncher.Log("Assistant : fenêtre " + (Win.IsWindowVisible(existing) ? "déjà ouverte" : "masquée") + ", remise devant");
            Show(existing, r);
            return;
        }
        if (string.IsNullOrEmpty(browser)) return;
        string args = Win.AppArgs("/assistant.html", r.Width, r.Height) + " --window-position=" + r.X + "," + r.Y;
        Win.EnsureMicPermission();   // no effect while the browser already runs
        try { Process.Start(new ProcessStartInfo(browser, args) { UseShellExecute = false }); }
        catch (Exception e) { JarvisLauncher.Log("Assistant : ouverture impossible (" + e.Message + ")"); return; }
        opening = true;
        // Chrome ignores the size and position when its profile already runs (Jarvis's window): set them once it shows.
        var t = new System.Windows.Forms.Timer { Interval = 150 };
        // With Jarvis closed the browser starts from nothing: slower, and its window has its title before it is on
        // screen. Wait until it is visible, or it would be activated too early and stay behind the window in front.
        int tries = 0;
        t.Tick += (s, e) =>
        {
            IntPtr hw = Find();
            bool shown = hw != IntPtr.Zero && Win.IsWindowVisible(hw);
            if (!shown && ++tries <= 100) return;
            t.Stop(); t.Dispose();
            opening = false;
            JarvisLauncher.Log("Assistant : fenêtre " + (shown ? "ouverte" : hw != IntPtr.Zero ? "restée masquée, affichée" : "introuvable après 15 s"));
            if (hw != IntPtr.Zero) Show(hw, r);
        };
        t.Start();
    }
}
