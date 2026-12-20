// Jarvis acting on the computer (#162): the Windows side of local-tools.js.
// The server sends "act-*" orders through the recorder link; each answer goes back to /api/actions/result.
// Every order is checked again here: the target window must belong to the allowed app, sensitive windows
// (password managers, UAC, banks) and password fields are refused, keys come from a closed list.
// Ctrl + Alt + Esc is the emergency stop: it releases the keys and tells the server to cancel everything.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Printing;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Automation;
using System.Windows.Forms;

static class Actions
{
    static volatile IntPtr lastWindow = IntPtr.Zero;
    static System.Threading.Timer tracker;
    static volatile bool cancelled;
    // A mission (#529) is armed by the server (act-mission): a real mouse move or click, or a double Escape in the
    // keyboard hook (Launcher.cs), stops it. Our own events are injected (LLMHF_INJECTED).
    static volatile bool missionActive;
    static IntPtr mouseHook = IntPtr.Zero;
    static LowLevelMouseProc mouseProc;

    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr hWnd, int id, uint mods, uint vk);
    [DllImport("user32.dll")] static extern int GetMessage(out MSG msg, IntPtr hWnd, uint min, uint max);
    [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr hwnd; public uint message; public IntPtr wParam, lParam; public uint time; public int x, y; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int x, y; }
    [StructLayout(LayoutKind.Sequential)] struct MSLLHOOKSTRUCT { public POINT pt; public uint mouseData, flags, time; public UIntPtr dwExtraInfo; }
    delegate IntPtr LowLevelMouseProc(int nCode, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SetWindowsHookEx(int idHook, LowLevelMouseProc fn, IntPtr hMod, uint threadId);
    [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr hhk, int nCode, IntPtr wParam, IntPtr lParam);
    [DllImport("kernel32.dll", CharSet = CharSet.Auto)] static extern IntPtr GetModuleHandle(string name);

    [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Explicit)] struct InputUnion { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public InputUnion u; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] inputs, int size);

    // Processes and titles Jarvis never reads or types into.
    static readonly string[] BlockedProcesses = { "keepass", "keepassxc", "1password", "bitwarden", "lastpass", "dashlane", "enpass", "nordpass", "roboform", "keeper",
        "consent", "credentialuibroker", "logonui", "lockapp", "securityhealthsystray", "secpol", "mmc", "regedit", "taskmgr", "cmd", "powershell", "pwsh", "windowsterminal", "wt" };
    static readonly string[] BlockedTitles = { "mot de passe", "password", "contrôle de compte", "user account control", "banque", "bank", "paypal", "carte bancaire", "credit card",
        "sécurité windows", "windows security", "gestionnaire d'identification", "credential manager" };

    public static void Start()
    {
        tracker = new System.Threading.Timer(_ =>
        {
            try
            {
                IntPtr t = Dictation.TargetFor(Win.GetForegroundWindow());
                if (t != IntPtr.Zero) lastWindow = t;
            }
            catch { }
        }, null, 1000, 400);
        var th = new Thread(HotkeyLoop) { IsBackground = true, Name = "arret-urgence" };
        th.Start();
        var mh = new Thread(MouseLoop) { IsBackground = true, Name = "souris-mission" };
        mh.Start();
    }

    // ---- a mission armed (#529): pause as soon as the user touches the mouse ----
    public static bool MissionActive { get { return missionActive; } }

    static void MouseLoop()
    {
        try
        {
            mouseProc = MouseProc;
            using (var cur = Process.GetCurrentProcess())
            using (var mod = cur.MainModule)
                mouseHook = SetWindowsHookEx(14 /*WH_MOUSE_LL*/, mouseProc, GetModuleHandle(mod.ModuleName), 0);
            if (mouseHook == IntPtr.Zero) return;
            MSG m;
            while (GetMessage(out m, IntPtr.Zero, 0, 0) > 0) { }
        }
        catch (Exception e) { JarvisLauncher.Log("Mission (souris) : " + e.Message); }
    }

    static IntPtr MouseProc(int nCode, IntPtr wParam, IntPtr lParam)
    {
        if (nCode >= 0 && missionActive)
        {
            int msg = wParam.ToInt32();
            // move, buttons down/up, wheel
            if (msg == 0x0200 || (msg >= 0x0201 && msg <= 0x020C))
            {
                MSLLHOOKSTRUCT ms = (MSLLHOOKSTRUCT)Marshal.PtrToStructure(lParam, typeof(MSLLHOOKSTRUCT));
                if ((ms.flags & 1u) == 0) StopMission("souris");
            }
        }
        return CallNextHookEx(mouseHook, nCode, wParam, lParam);
    }

    // Stops a running mission from here (mouse, double Escape): releases the keys and tells the server why.
    // Queued: it may be called from a low-level hook, where sending input would be unwise.
    static readonly object missionGate = new object();
    public static void StopMission(string source)
    {
        lock (missionGate) { if (!missionActive) return; missionActive = false; }
        ThreadPool.QueueUserWorkItem(_ =>
        {
            EmergencyStop();
            Net.PostJson("/api/actions/stop", new Dictionary<string, object> { { "source", source } });
            JarvisLauncher.Log(source == "souris" ? "Mission : pause (souris touchée)" : "Mission : arrêtée (" + source + ")");
        });
    }

    static void HotkeyLoop()
    {
        try
        {
            // MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_ESCAPE; posted to this thread's queue (no window needed)
            if (!RegisterHotKey(IntPtr.Zero, 0x4A01, 0x0002 | 0x0001 | 0x4000, 0x1B)) { JarvisLauncher.Log("Arrêt d'urgence : raccourci Ctrl + Alt + Échap indisponible."); return; }
            MSG m;
            while (GetMessage(out m, IntPtr.Zero, 0, 0) > 0)
            {
                if (m.message != 0x0312 /*WM_HOTKEY*/) continue;
                EmergencyStop();
                Net.PostJson("/api/actions/stop", new Dictionary<string, object> { { "source", "raccourci" } });
            }
        }
        catch (Exception e) { JarvisLauncher.Log("Arrêt d'urgence : " + e.Message); }
    }

    static void EmergencyStop()
    {
        cancelled = true;
        ReleaseModifiers();
    }
    // Read by the Assistant's scrolling capture (Assistant.cs): Ctrl + Alt + Esc stops it too.
    public static bool Stopped { get { return cancelled; } }

    // ---- the Assistant's window (#251): type its draft in the window captured by Ctrl + click on the sphere ----
    // Text only: a line break is Shift + Enter, so a chat app never sends the message; the user sends it.
    static void TypeInWindow(Dictionary<string, object> msg, Dictionary<string, object> d)
    {
        long v;
        IntPtr h = long.TryParse(Str(msg, "hwnd"), out v) ? new IntPtr(v) : IntPtr.Zero;
        string proc = Str(msg, "app").ToLowerInvariant(), text = Str(msg, "text");
        if (h == IntPtr.Zero || !Win.IsWindow(h)) { d["error"] = JarvisLauncher.L("La fenêtre capturée n'est plus ouverte : refais Ctrl + clic sur la sphère.", "The captured window is no longer open: Ctrl + click the sphere again."); return; }
        if (proc != "" && ProcessOf(h) != proc) { d["error"] = JarvisLauncher.L("La fenêtre a changé : refais Ctrl + clic sur la sphère.", "The window changed: Ctrl + click the sphere again."); return; }
        string blocked = Blocked(h);
        if (blocked != null) { d["error"] = blocked; return; }
        if (text.Length > 5000) text = text.Substring(0, 5000);
        Win.Activate(h);
        Thread.Sleep(300);
        IntPtr fg = Win.GetForegroundWindow();
        if (fg != h && Win.WindowPid(fg) != Win.WindowPid(h)) { d["error"] = JarvisLauncher.L("La fenêtre capturée n'a pas pu passer au premier plan : action annulée.", "The captured window couldn't come to the front: action cancelled."); return; }
        if (FocusIsPassword()) { d["error"] = JarvisLauncher.L("Refusé : Jarvis n'écrit jamais dans un champ de mot de passe.", "Refused: Jarvis never types into a password field."); return; }
        var list = new List<INPUT>();
        foreach (char ch in text)
        {
            if (ch == '\r') continue;
            if (ch == '\n')
            {
                list.Add(KeyInput(0x10, false)); list.Add(KeyInput(0x0D, false)); list.Add(KeyInput(0x0D, true)); list.Add(KeyInput(0x10, true));
                continue;
            }
            var down = new INPUT { type = 1 };
            down.u.ki = new KEYBDINPUT { wScan = ch, dwFlags = 4 /*UNICODE*/, dwExtraInfo = Win.Marker };
            var up = new INPUT { type = 1 };
            up.u.ki = new KEYBDINPUT { wScan = ch, dwFlags = 4 | 2 /*UNICODE | KEYUP*/, dwExtraInfo = Win.Marker };
            list.Add(down); list.Add(up);
        }
        int size = Marshal.SizeOf(typeof(INPUT));
        for (int i = 0; i < list.Count; i += 100)
        {
            if (cancelled) { ReleaseModifiers(); d["error"] = JarvisLauncher.L("Action arrêtée.", "Action stopped."); return; }
            if (Win.GetForegroundWindow() != fg) { ReleaseModifiers(); d["error"] = JarvisLauncher.L("La fenêtre a changé pendant l'écriture : arrêt.", "The window changed while typing: stopped."); return; }
            var batch = list.GetRange(i, Math.Min(100, list.Count - i)).ToArray();
            SendInput((uint)batch.Length, batch, size);
            Thread.Sleep(5);
        }
        d["ok"] = true;
        d["message"] = JarvisLauncher.L("Brouillon écrit dans la fenêtre : relis-le avant de l'envoyer.", "Draft typed in the window: read it before sending.");
    }

    public static void Handle(string cmd, Dictionary<string, object> msg)
    {
        if (cmd == "act-stop") { missionActive = false; EmergencyStop(); return; }
        if (cmd == "act-mission") { missionActive = msg.ContainsKey("on") && msg["on"] is bool && (bool)msg["on"]; cancelled = false; return; }
        cancelled = false;
        ThreadPool.QueueUserWorkItem(_ => Run(cmd, msg));
    }

    static string Str(Dictionary<string, object> m, string k) { return m.ContainsKey(k) && m[k] != null ? Convert.ToString(m[k]) : ""; }

    static void Run(string cmd, Dictionary<string, object> msg)
    {
        var d = new Dictionary<string, object> { { "id", Str(msg, "id") } };
        try
        {
            if (cmd == "act-open") Open(Str(msg, "path"), d);
            else if (cmd == "act-print") Print(Str(msg, "file"), Str(msg, "printer"), Str(msg, "copies"), d);
            else if (cmd == "act-read") ReadWindow(d);
            else if (cmd == "act-clipboard") ReadClipboard(d);
            else if (cmd == "act-input") Input(msg, d);
            else if (cmd == "act-controls") ListControls(msg, d);   // numbered buttons and fields (#525)
            else if (cmd == "act-guide") Guide(msg, d);             // circles the button to click (#526)
            else if (cmd == "act-window") TypeInWindow(msg, d);   // the Assistant's window (#251)
            else d["error"] = JarvisLauncher.L("Action inconnue.", "Unknown action.");
        }
        catch (Exception e) { d["error"] = JarvisLauncher.L("L'action a échoué (", "The action failed (") + e.Message + ")."; }
        Net.PostJson("/api/actions/result", d);
    }

    // ---- open an allowed app ----
    static void Open(string exe, Dictionary<string, object> d)
    {
        if (exe == "" || exe.IndexOfAny(new[] { '"', '<', '>', '|', '*', '?' }) >= 0) { d["error"] = JarvisLauncher.L("Appli invalide.", "Invalid app."); return; }
        string ext = Path.GetExtension(exe).ToLowerInvariant();
        if (ext != "" && ext != ".exe") { d["error"] = JarvisLauncher.L("Seuls les programmes .exe peuvent être lancés.", "Only .exe programs can be started."); return; }
        // ShellExecute finds apps registered in App Paths (excel.exe, winword.exe…) as well as full paths.
        using (Process.Start(new ProcessStartInfo(exe) { UseShellExecute = true })) { }
        d["ok"] = true;
        d["message"] = JarvisLauncher.L("Appli lancée : ", "App started: ") + Path.GetFileNameWithoutExtension(exe) + ".";
    }

    // ---- print through the file's own "print" verb ----
    static void Print(string file, string printer, string copiesText, Dictionary<string, object> d)
    {
        if (!File.Exists(file)) { d["error"] = JarvisLauncher.L("Document introuvable.", "Document not found."); return; }
        if (printer != "")
        {
            bool known = false;
            foreach (string p in PrinterSettings.InstalledPrinters) if (string.Equals(p, printer, StringComparison.OrdinalIgnoreCase)) { known = true; printer = p; }
            if (!known)
            {
                var names = new List<string>();
                foreach (string p in PrinterSettings.InstalledPrinters) names.Add(p);
                d["error"] = JarvisLauncher.L("Imprimante inconnue. Imprimantes de ce PC : ", "Unknown printer. Printers on this PC: ") + string.Join(", ", names.ToArray()) + ".";
                return;
            }
        }
        var info = new ProcessStartInfo(file);
        string verb = printer != "" ? "printto" : "print";
        if (!info.Verbs.Any(v => string.Equals(v, verb, StringComparison.OrdinalIgnoreCase)))
        {
            if (verb == "printto" && info.Verbs.Any(v => string.Equals(v, "print", StringComparison.OrdinalIgnoreCase))) { d["error"] = JarvisLauncher.L("L'appli de ce document ne sait pas choisir l'imprimante : redemande sans préciser d'imprimante (imprimante par défaut).", "This document's app can't pick a printer: ask again without naming one (default printer)."); return; }
            d["error"] = JarvisLauncher.L("Aucune appli de ce PC ne sait imprimer ce type de document directement : ouvre-le et imprime-le toi-même.", "No app on this PC can print this kind of document directly: open it and print it yourself.");
            return;
        }
        int copies = 1;
        int.TryParse(copiesText, out copies);
        copies = Math.Max(1, Math.Min(5, copies));
        for (int i = 0; i < copies && !cancelled; i++)
        {
            var psi = new ProcessStartInfo(file) { UseShellExecute = true, Verb = verb, WindowStyle = ProcessWindowStyle.Hidden };
            if (verb == "printto") psi.Arguments = "\"" + printer + "\"";
            using (Process.Start(psi)) { }
            if (i + 1 < copies) Thread.Sleep(2500);
        }
        if (cancelled) { d["error"] = JarvisLauncher.L("Impression arrêtée.", "Printing stopped."); return; }
        d["ok"] = true;
        d["message"] = JarvisLauncher.L("Envoyé à l'impression : ", "Sent to the printer: ") + Path.GetFileName(file) + " (" + copies + ")" + ".";
    }

    // ---- read-only: window text through UI Automation, and the clipboard ----
    public static string ProcessOf(IntPtr h)
    {
        try { using (var p = Process.GetProcessById((int)Win.WindowPid(h))) return p.ProcessName.ToLowerInvariant(); }
        catch { return ""; }
    }

    public static string Blocked(IntPtr h)
    {
        string proc = ProcessOf(h), title = (Win.WindowTitle(h) ?? "").ToLowerInvariant();
        if (BlockedProcesses.Contains(proc)) return JarvisLauncher.L("Refusé : Jarvis ne lit ni n'écrit dans cette fenêtre (application sensible).", "Refused: Jarvis never reads or types in this window (sensitive app).");
        foreach (string t in BlockedTitles) if (title.Contains(t)) return JarvisLauncher.L("Refusé : cette fenêtre semble sensible (mot de passe, banque, sécurité).", "Refused: this window looks sensitive (password, bank, security).");
        return null;
    }

    static void ReadWindow(Dictionary<string, object> d)
    {
        IntPtr h = lastWindow;
        if (h == IntPtr.Zero || !Win.IsWindow(h)) { d["error"] = JarvisLauncher.L("Je ne sais pas encore quelle fenêtre lire : clique sur la fenêtre, puis redemande-moi.", "I don't know which window to read yet: click the window, then ask again."); return; }
        string blocked = Blocked(h);
        if (blocked != null) { d["error"] = blocked; return; }
        var root = AutomationElement.FromHandle(h);
        var sb = new StringBuilder();
        var seen = new HashSet<string>();
        int count = 0;
        Walk(root, TreeWalker.ControlViewWalker, sb, seen, ref count, 0);
        d["ok"] = true;
        d["title"] = Win.WindowTitle(h);
        d["app"] = ProcessOf(h);
        string text = sb.ToString();
        d["text"] = text.Length > 8000 ? text.Substring(0, 8000) : text;
    }

    static void Walk(AutomationElement el, TreeWalker w, StringBuilder sb, HashSet<string> seen, ref int count, int depth)
    {
        if (el == null || depth > 25 || count > 600 || sb.Length > 9000) return;
        count++;
        try
        {
            var c = el.Current;
            if (!c.IsOffscreen && !c.IsPassword)
            {
                string t = (c.Name ?? "").Trim();
                object vp;
                if (el.TryGetCurrentPattern(ValuePattern.Pattern, out vp))
                {
                    string v = ((ValuePattern)vp).Current.Value ?? "";
                    if (v.Trim() != "" && v.Trim() != t) t = t == "" ? v.Trim() : t + " : " + v.Trim();
                }
                if (t != "" && t.Length < 2000 && seen.Add(t)) sb.AppendLine(t);
            }
            if (c.IsPassword) return;
        }
        catch { return; }
        AutomationElement child = null;
        try { child = w.GetFirstChild(el); } catch { }
        while (child != null && count <= 600)
        {
            Walk(child, w, sb, seen, ref count, depth + 1);
            try { child = w.GetNextSibling(child); } catch { child = null; }
        }
    }

    static void ReadClipboard(Dictionary<string, object> d)
    {
        string text = null;
        var th = new Thread(() => { try { if (Clipboard.ContainsText()) text = Clipboard.GetText(); } catch { } });
        th.SetApartmentState(ApartmentState.STA);
        th.Start();
        th.Join(3000);
        if (string.IsNullOrEmpty(text)) { d["error"] = JarvisLauncher.L("Le presse-papiers ne contient pas de texte.", "The clipboard holds no text."); return; }
        d["ok"] = true;
        d["title"] = JarvisLauncher.L("Presse-papiers", "Clipboard");
        d["text"] = text.Length > 8000 ? text.Substring(0, 8000) : text;
    }

    // ---- keyboard and clicks, inside one allowed app ----
    static IntPtr FindAppWindow(string proc)
    {
        IntPtr h = lastWindow;
        if (h != IntPtr.Zero && Win.IsWindow(h) && ProcessOf(h) == proc) return h;
        // the main window of explorer.exe is the taskbar: a folder window is asked for by its class
        if (proc == "explorer") return FindWindow("CabinetWClass", null);
        foreach (var p in Process.GetProcessesByName(proc))
        {
            try { if (p.MainWindowHandle != IntPtr.Zero) return p.MainWindowHandle; }
            catch { }
            finally { p.Dispose(); }
        }
        return IntPtr.Zero;
    }

    static void Input(Dictionary<string, object> msg, Dictionary<string, object> d)
    {
        string proc = Str(msg, "app").ToLowerInvariant(), op = Str(msg, "op"), list = Str(msg, "list"), text = Str(msg, "text"), key = Str(msg, "key"), control = Str(msg, "control"), dir = Str(msg, "dir");
        int n = 0;
        int.TryParse(Str(msg, "n"), out n);
        Ctl picked = null;
        IntPtr h = IntPtr.Zero;
        if (Str(msg, "active") != "" && proc == "")
        {
            // a simple order (#528) goes to the window the user was in, if its app is allowed
            h = lastWindow;
            proc = h != IntPtr.Zero && Win.IsWindow(h) ? ProcessOf(h) : "";
            if (proc == "") { d["error"] = JarvisLauncher.L("Je ne sais pas encore dans quelle fenêtre agir : clique dessus, puis redemande-moi.", "I don't know which window to act in yet: click it, then ask again."); return; }
            if (!Strings(msg, "allowed").Contains(proc)) { d["error"] = JarvisLauncher.L("« ", "“") + proc + JarvisLauncher.L(" » n'est pas une appli autorisée : ajoute-la dans Réglages > Contrôle de l'ordinateur.", "” isn't an allowed app: add it in Settings > Computer control."); return; }
        }
        if (proc == "" || BlockedProcesses.Contains(proc)) { d["error"] = JarvisLauncher.L("Appli refusée.", "App refused."); return; }
        if (n > 0)
        {
            lock (listed) if (list == listId) picked = listed.FirstOrDefault(x => x.N == n);
            if (picked == null || !Same(picked)) { d["error"] = Changed(); return; }
            h = listWindow;
            if (!Win.IsWindow(h) || ProcessOf(h) != proc) { d["error"] = Changed(); return; }
        }
        if (h == IntPtr.Zero) h = FindAppWindow(proc);
        if (h == IntPtr.Zero) { d["error"] = JarvisLauncher.L("L'appli « ", "The app “") + proc + JarvisLauncher.L(" » n'est pas ouverte.", "” isn't open."); return; }
        string blocked = Blocked(h);
        if (blocked != null) { d["error"] = blocked; return; }
        // already in front, or one of its menus is: activating the window would close the menu
        IntPtr front = Win.GetForegroundWindow();
        if (front != h && !Popups(h).Contains(front)) { Win.Activate(h); Thread.Sleep(250); }
        // Checked again right before the gesture: the foreground window must still be the allowed app.
        IntPtr fg = Win.GetForegroundWindow();
        if (ProcessOf(fg) != proc || Blocked(fg) != null) { d["error"] = JarvisLauncher.L("La fenêtre au premier plan n'est pas l'appli autorisée : action annulée.", "The window in front isn't the allowed app: action cancelled."); return; }
        if (cancelled) { d["error"] = JarvisLauncher.L("Action arrêtée.", "Action stopped."); return; }

        if (op == "ecrire")
        {
            if (FocusIsPassword()) { d["error"] = JarvisLauncher.L("Refusé : Jarvis n'écrit jamais dans un champ de mot de passe.", "Refused: Jarvis never types into a password field."); return; }
            Win.TypeText(text.Length > 2000 ? text.Substring(0, 2000) : text);
            d["message"] = JarvisLauncher.L("Texte écrit dans ", "Text typed in ") + proc + ".";
        }
        else if (op == "touche")
        {
            ushort[] combo = KeyCombo(key);
            if (combo == null) { d["error"] = JarvisLauncher.L("Touche non autorisée.", "Key not allowed."); return; }
            Press(combo);
            d["message"] = JarvisLauncher.L("Touche ", "Key ") + key + ".";
        }
        else if (op == "defiler")
        {
            Press(new ushort[] { (ushort)(dir == "haut" ? 0x21 : 0x22) });
            d["message"] = JarvisLauncher.L("Défilement.", "Scrolled.");
        }
        else if (op == "cliquer" || op == "remplir")
        {
            if (picked == null)
            {
                List<Ctl> close;
                picked = FindByName(Scan(h), control, op == "remplir", out close);
                if (picked == null)
                {
                    bool twins = close.Count > 1 && close.All(x => SameName(x.Name, control));
                    if (!twins) d["near"] = close.Select(x => x.Name).Distinct().Take(6).ToArray();
                    d["error"] = twins ? JarvisLauncher.L("Plusieurs boutons s'appellent « ", "Several buttons are called “") + control + JarvisLauncher.L(" » : redemande avec la liste des boutons.", "”: ask again with the list of buttons.")
                        : JarvisLauncher.L("Je ne trouve pas « ", "I can't find “") + control + JarvisLauncher.L(" » dans la fenêtre.", "” in the window.");
                    return;
                }
            }
            else if (!Same(picked)) { d["error"] = Changed(); return; }
            var el = picked.El;
            if (control == "") control = JarvisLauncher.L("bouton n° ", "button no. ") + n;
            if (el.Current.IsPassword) { d["error"] = JarvisLauncher.L("Refusé : champ de mot de passe.", "Refused: password field."); return; }
            if (op == "remplir")
            {
                object vp;
                if (!el.TryGetCurrentPattern(ValuePattern.Pattern, out vp) || ((ValuePattern)vp).Current.IsReadOnly) { d["error"] = JarvisLauncher.L("Ce champ ne peut pas être rempli.", "This field can't be filled."); return; }
                ((ValuePattern)vp).SetValue(text.Length > 2000 ? text.Substring(0, 2000) : text);
                d["message"] = JarvisLauncher.L("Champ rempli : ", "Field filled: ") + control + ".";
            }
            else
            {
                if (!Invoke(el)) { d["error"] = JarvisLauncher.L("« ", "“") + control + JarvisLauncher.L(" » ne se clique pas.", "” can't be clicked."); return; }
                d["message"] = JarvisLauncher.L("Clic sur « ", "Clicked “") + control + JarvisLauncher.L(" ».", "”.");
            }
        }
        else { d["error"] = JarvisLauncher.L("Action inconnue.", "Unknown action."); return; }
        d["ok"] = true;
    }

    static bool FocusIsPassword()
    {
        try { var f = AutomationElement.FocusedElement; return f != null && f.Current.IsPassword; }
        catch { return true; }
    }

    // ---- the buttons and fields of a window (#525) ----
    // The elements of the last list are kept: a click by number goes to that very element, and is refused when its name or
    // its kind changed meanwhile (Explorer reuses its rows for other files).
    class Ctl { public int N; public string Kind, Name; public AutomationElement El; }
    static readonly List<Ctl> listed = new List<Ctl>();
    static string listId = "";
    static IntPtr listWindow = IntPtr.Zero;
    const int MAX_CONTROLS = 150, MAX_ROWS = 60;

    static readonly Dictionary<int, string> Kinds = new Dictionary<int, string>
    {
        { ControlType.Button.Id, "button" }, { ControlType.SplitButton.Id, "button" }, { ControlType.MenuItem.Id, "menu" }, { ControlType.TabItem.Id, "tab" },
        { ControlType.ListItem.Id, "item" }, { ControlType.TreeItem.Id, "item" }, { ControlType.DataItem.Id, "item" }, { ControlType.Hyperlink.Id, "link" },
        { ControlType.CheckBox.Id, "check" }, { ControlType.RadioButton.Id, "radio" }, { ControlType.ComboBox.Id, "combo" }, { ControlType.Edit.Id, "edit" }, { ControlType.Document.Id, "document" },
    };
    static bool IsField(string kind) { return kind == "edit" || kind == "document" || kind == "combo"; }
    static bool SameName(string a, string b) { return string.Equals((a ?? "").Trim(), (b ?? "").Trim(), StringComparison.CurrentCultureIgnoreCase); }
    static string Changed() { return JarvisLauncher.L("Ce bouton a changé entre-temps : rien n'a été cliqué. Redemande-moi.", "This button changed meanwhile: nothing was clicked. Ask me again."); }
    static string[] Strings(Dictionary<string, object> m, string k)
    {
        var a = m.ContainsKey(k) ? m[k] as System.Collections.IEnumerable : null;
        return a == null || a is string ? new string[0] : a.Cast<object>().Select(x => Convert.ToString(x).ToLowerInvariant()).ToArray();
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc fn, IntPtr l);

    // Menus and flyouts open in windows of their own: those of the same program that belong to h or have a menu's class.
    static List<IntPtr> Popups(IntPtr h)
    {
        var found = new List<IntPtr>();
        uint pid = Win.WindowPid(h);
        EnumProc fn = (w, l) =>
        {
            if (w == h || !IsWindowVisible(w) || Win.WindowPid(w) != pid) return true;
            string c = Win.WindowClass(w);
            if (c == "Shell_TrayWnd" || c == "Shell_SecondaryTrayWnd" || c == "Progman" || c == "WorkerW") return true;
            if (GetWindow(w, 4 /*GW_OWNER*/) == h || c == "#32768" || c.StartsWith("Xaml_WindowedPopup") || c.Contains("PopupWindowSiteBridge") || c == "DropDown") found.Add(w);
            return found.Count < 6;
        };
        EnumWindows(fn, IntPtr.Zero);
        return found;
    }

    // The label a person would use: the name, else the label beside a field, else the tooltip.
    static string NameOf(AutomationElement el)
    {
        var c = el.Current;
        string t = (c.Name ?? "").Trim();
        if (t == "" && c.LabeledBy != null) t = (c.LabeledBy.Current.Name ?? "").Trim();
        if (t == "") t = (c.HelpText ?? "").Trim();
        t = System.Text.RegularExpressions.Regex.Replace(t, @"\s+", " ");
        return t.Length > 120 ? t.Substring(0, 120) : t;
    }

    // Password fields are left out altogether; a field is listed by its label, never with what it holds.
    static List<Ctl> Scan(IntPtr h)
    {
        var res = new List<Ctl>();
        var kinds = new OrCondition(Kinds.Keys.Select(id => (Condition)new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.LookupById(id))).ToArray());
        var usable = new AndCondition(kinds, new PropertyCondition(AutomationElement.IsOffscreenProperty, false), new PropertyCondition(AutomationElement.IsEnabledProperty, true),
            new PropertyCondition(AutomationElement.IsPasswordProperty, false));
        var windows = Popups(h);   // an open menu first: it is what the user is looking at
        windows.Add(h);
        int rows = 0, unnamed = 0;
        foreach (IntPtr w in windows)
        {
            if (Blocked(w) != null) continue;
            AutomationElementCollection all;
            try { all = AutomationElement.FromHandle(w).FindAll(TreeScope.Descendants, usable); } catch { continue; }
            for (int i = 0; i < all.Count && i < 3000 && res.Count < MAX_CONTROLS; i++)
            {
                if (cancelled) return res;
                try
                {
                    var el = all[i];
                    string kind = Kinds[el.Current.ControlType.Id], name = NameOf(el);
                    if (kind == "item" && ++rows > MAX_ROWS) continue;
                    if (kind == "edit")
                    {
                        // the cells of a file list are read-only "fields"
                        object vp;
                        if (el.TryGetCurrentPattern(ValuePattern.Pattern, out vp) && ((ValuePattern)vp).Current.IsReadOnly) continue;
                    }
                    if (name == "" && ++unnamed > 15) continue;
                    res.Add(new Ctl { N = res.Count + 1, Kind = kind, Name = name, El = el });
                }
                catch { }
            }
        }
        return res;
    }

    static bool Same(Ctl c)
    {
        try
        {
            var cur = c.El.Current;
            return Kinds.ContainsKey(cur.ControlType.Id) && Kinds[cur.ControlType.Id] == c.Kind && cur.IsEnabled && !cur.IsOffscreen && !cur.IsPassword && NameOf(c.El) == c.Name;
        }
        catch { return false; }   // gone
    }

    // Exactly that name, once. Otherwise null, with the ones that come close: never "the first that looks like it".
    static Ctl FindByName(List<Ctl> all, string name, bool field, out List<Ctl> close)
    {
        close = new List<Ctl>();
        if (string.IsNullOrWhiteSpace(name)) return null;
        var side = all.Where(x => IsField(x.Kind) == field && x.Name != "").ToList();
        var exact = side.Where(x => SameName(x.Name, name)).ToList();
        if (exact.Count == 1) return exact[0];
        close = exact.Count > 1 ? exact : side.Where(x => x.Name.IndexOf(name.Trim(), StringComparison.CurrentCultureIgnoreCase) >= 0).ToList();
        return null;
    }

    static IntPtr WindowFor(Dictionary<string, object> msg, Dictionary<string, object> d)
    {
        string proc = Str(msg, "app").ToLowerInvariant();
        IntPtr h = proc != "" ? FindAppWindow(proc) : lastWindow;
        if (h == IntPtr.Zero || !Win.IsWindow(h))
        {
            d["error"] = proc != "" ? JarvisLauncher.L("L'appli « ", "The app “") + proc + JarvisLauncher.L(" » n'est pas ouverte.", "” isn't open.")
                : JarvisLauncher.L("Je ne sais pas encore quelle fenêtre lire : clique sur la fenêtre, puis redemande-moi.", "I don't know which window to read yet: click the window, then ask again.");
            return IntPtr.Zero;
        }
        string blocked = Blocked(h);
        if (blocked == null && Strings(msg, "never").Contains(ProcessOf(h))) blocked = JarvisLauncher.L("Refusé : cette appli est dans ta liste « Jamais ».", "Refused: this app is in your “Never” list.");
        if (blocked != null) { d["error"] = blocked; return IntPtr.Zero; }
        return h;
    }

    static void ListControls(Dictionary<string, object> msg, Dictionary<string, object> d)
    {
        IntPtr h = WindowFor(msg, d);
        if (h == IntPtr.Zero) return;
        var all = Scan(h);
        lock (listed)
        {
            listed.Clear();
            listed.AddRange(all);
            listId = Guid.NewGuid().ToString("N");
            listWindow = h;
            d["list"] = listId;
        }
        d["ok"] = true;
        d["title"] = Win.WindowTitle(h);
        d["app"] = ProcessOf(h);
        d["items"] = all.Select(c => new Dictionary<string, object> { { "n", c.N }, { "kind", c.Kind }, { "name", c.Name } }).ToArray();
    }

    // ---- the guide (#526): circles the button, waits for the user's own click, goes on. It never clicks. ----
    static volatile int guideRun;
    static void Guide(Dictionary<string, object> msg, Dictionary<string, object> d)
    {
        IntPtr h = WindowFor(msg, d);
        if (h == IntPtr.Zero) return;
        var raw = msg.ContainsKey("steps") ? msg["steps"] as System.Collections.IEnumerable : null;
        var steps = raw == null ? new List<Dictionary<string, object>>() : raw.Cast<object>().OfType<Dictionary<string, object>>().ToList();
        if (steps.Count == 0) { d["error"] = JarvisLauncher.L("Le guide est vide.", "The guide is empty."); return; }
        int run = ++guideRun, total;   // a newer guide replaces this one
        int.TryParse(Str(msg, "of"), out total);
        if (Win.GetForegroundWindow() != h) Win.Activate(h);
        Thread.Sleep(250);
        using (var ring = new RingHost())
        {
            for (int i = 0; i < steps.Count; i++)
            {
                string name = Str(steps[i], "control"), text = Str(steps[i], "text");
                int n;
                int.TryParse(Str(steps[i], "n"), out n);
                Ctl target = null;
                if (n > 0) lock (listed) if (Str(msg, "list") == listId) target = listed.FirstOrDefault(x => x.N == n);
                if (target != null && !Same(target)) target = null;
                // a menu or a window takes a moment to open
                for (var until = DateTime.UtcNow.AddSeconds(8); target == null && name != "" && DateTime.UtcNow < until; )
                {
                    if (cancelled || run != guideRun) break;
                    var all = Scan(h);
                    List<Ctl> a, b;
                    target = FindByName(all, name, false, out a) ?? FindByName(all, name, true, out b);
                    if (target == null) Thread.Sleep(300);
                }
                if (cancelled || run != guideRun) { d["error"] = JarvisLauncher.L("Guide arrêté.", "Guide stopped."); return; }
                if (target == null)
                {
                    if (i == 0) { d["error"] = JarvisLauncher.L("Je ne trouve pas « ", "I can't find “") + name + JarvisLauncher.L(" » dans la fenêtre.", "” in the window."); return; }
                    // the next screen is not the one expected: the model looks at it and goes on
                    d["ok"] = true; d["again"] = true;
                    d["message"] = JarvisLauncher.L("Étapes faites : ", "Steps done: ") + i + ".";
                    return;
                }
                string end = WaitClick(ring, target, (total > 1 ? (i + 1) + "/" + total + "  " : "") + text, run);
                if (end != null) { d["error"] = end; return; }
                ring.Hide();
                Thread.Sleep(350);
            }
        }
        d["ok"] = true;
        d["message"] = JarvisLauncher.L("Guide terminé.", "Guide finished.");
    }

    // null once the user clicked inside the control (or used it from the keyboard: it is gone), else why it ended.
    static string WaitClick(RingHost ring, Ctl c, string text, int run)
    {
        var until = DateTime.UtcNow.AddMinutes(3);
        var look = DateTime.MinValue;
        var r = Rectangle.Empty;
        bool wasDown = true, inside = false;   // a button already held when the step starts does not count
        int missing = 0;
        while (DateTime.UtcNow < until)
        {
            if (cancelled || run != guideRun) return JarvisLauncher.L("Guide arrêté.", "Guide stopped.");
            bool down = ((Win.GetAsyncKeyState(SystemInformation.MouseButtonsSwapped ? 2 : 1)) & 0x8000) != 0;
            if (down && !wasDown) inside = r.Contains(Cursor.Position);
            if (!down && wasDown && inside) return null;
            wasDown = down;
            if (!down && DateTime.UtcNow > look)
            {
                look = DateTime.UtcNow.AddMilliseconds(400);
                try
                {
                    var b = Same(c) ? c.El.Current.BoundingRectangle : System.Windows.Rect.Empty;
                    if (b.IsEmpty || b.Width < 1 || b.Height < 1) { if (++missing >= 3) return null; }
                    else
                    {
                        missing = 0;
                        r = new Rectangle((int)b.X, (int)b.Y, (int)b.Width, (int)b.Height);
                        ring.Show(r, text);
                    }
                }
                catch { if (++missing >= 3) return null; }
            }
            Thread.Sleep(25);
        }
        return JarvisLauncher.L("Guide arrêté : pas de clic depuis 3 minutes.", "Guide stopped: no click for 3 minutes.");
    }

    // The circle has its own thread, so it stays drawn whatever the guide or the rest of Jarvis is doing.
    class RingHost : IDisposable
    {
        GuideRing form;
        public RingHost()
        {
            var ready = new ManualResetEvent(false);
            var th = new Thread(() =>
            {
                form = new GuideRing();
                var handle = form.Handle;   // created here, so BeginInvoke works before the first Show
                ready.Set();
                Application.Run();
            }) { IsBackground = true, Name = "guide" };
            th.SetApartmentState(ApartmentState.STA);
            th.Start();
            ready.WaitOne(5000);
        }
        void Do(Action a) { try { if (form != null) form.BeginInvoke(a); } catch { } }
        public void Show(Rectangle target, string text) { Do(() => form.Aim(target, text)); }
        public void Hide() { Do(() => form.Clear()); }
        public void Dispose() { Do(() => { form.Dispose(); Application.ExitThread(); }); }
    }

    // A violet ring around the control and what to do beside it. Clicks go through it: the user really clicks the button.
    class GuideRing : Form
    {
        static readonly Color Key = Color.FromArgb(1, 2, 3);
        Rectangle target;
        string text = "";
        RectangleF ringBox, labelBox;
        readonly Font font = new Font("Segoe UI Semibold", 12f);

        public GuideRing()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            StartPosition = FormStartPosition.Manual;
            TopMost = true;
            BackColor = Key;
            TransparencyKey = Key;
            DoubleBuffered = true;
            Text = "Jarvis guide";
        }
        protected override bool ShowWithoutActivation { get { return true; } }
        protected override CreateParams CreateParams
        {
            get { var p = base.CreateParams; p.ExStyle |= 0x20 /*TRANSPARENT*/ | 0x80 /*TOOLWINDOW*/ | 0x08000000 /*NOACTIVATE*/ | 0x8 /*TOPMOST*/; return p; }
        }
        public void Clear() { target = Rectangle.Empty; Hide(); }
        public void Aim(Rectangle r, string t)
        {
            if (r != target || t != text || !Visible)
            {
                target = r; text = t;
                const int pad = 8;
                var screen = Screen.FromRectangle(r).WorkingArea;
                SizeF s;
                using (var g = CreateGraphics()) s = g.MeasureString(t, font, 380);
                var ring = Rectangle.Inflate(r, pad, pad);
                var label = new Rectangle(ring.Left, ring.Bottom + 8, (int)s.Width + 26, (int)s.Height + 16);
                if (label.Bottom > screen.Bottom) label.Y = ring.Top - 8 - label.Height;
                if (label.Top < screen.Top) label.Y = Math.Max(screen.Top, r.Top + pad);   // a very tall control: inside it
                if (label.Right > screen.Right) label.X = Math.Max(screen.Left, screen.Right - label.Width);
                var all = Rectangle.Inflate(Rectangle.Union(ring, label), 4, 4);
                ringBox = new RectangleF(ring.X - all.X, ring.Y - all.Y, ring.Width, ring.Height);
                labelBox = new RectangleF(label.X - all.X, label.Y - all.Y, label.Width, label.Height);
                Bounds = all;
                if (!Visible) Show();
                Invalidate();
            }
            Win.SetWindowPos(Handle, (IntPtr)(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 /*NOSIZE|NOMOVE|NOACTIVATE*/);
        }
        static GraphicsPath Round(RectangleF b, float k)
        {
            var p = new GraphicsPath();
            k = Math.Min(k, Math.Min(b.Width, b.Height) / 2);
            p.AddArc(b.X, b.Y, 2 * k, 2 * k, 180, 90); p.AddArc(b.Right - 2 * k, b.Y, 2 * k, 2 * k, 270, 90);
            p.AddArc(b.Right - 2 * k, b.Bottom - 2 * k, 2 * k, 2 * k, 0, 90); p.AddArc(b.X, b.Bottom - 2 * k, 2 * k, 2 * k, 90, 90);
            p.CloseFigure();
            return p;
        }
        protected override void OnPaint(PaintEventArgs e)
        {
            // no smoothing: the transparent colour would leave a dark edge around the curves
            var g = e.Graphics;
            using (var p = Round(ringBox, 10)) using (var pen = new Pen(Color.FromArgb(124, 77, 255), 5)) g.DrawPath(pen, p);
            using (var p = Round(labelBox, 10)) using (var b = new SolidBrush(Color.FromArgb(24, 20, 42))) g.FillPath(b, p);
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
            using (var b = new SolidBrush(Color.White)) g.DrawString(text, font, b, new RectangleF(labelBox.X + 13, labelBox.Y + 8, labelBox.Width - 20, labelBox.Height - 10));
        }
        protected override void Dispose(bool disposing) { if (disposing) font.Dispose(); base.Dispose(disposing); }
    }

    static bool Invoke(AutomationElement el)
    {
        object p;
        if (el.TryGetCurrentPattern(InvokePattern.Pattern, out p)) { ((InvokePattern)p).Invoke(); return true; }
        if (el.TryGetCurrentPattern(TogglePattern.Pattern, out p)) { ((TogglePattern)p).Toggle(); return true; }
        if (el.TryGetCurrentPattern(SelectionItemPattern.Pattern, out p)) { ((SelectionItemPattern)p).Select(); return true; }
        if (el.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out p)) { ((ExpandCollapsePattern)p).Expand(); return true; }
        return false;
    }

    // The closed list of keys (same names as local-tools.js KEYS).
    static ushort[] KeyCombo(string k)
    {
        const ushort CTRL = 0x11, SHIFT = 0x10;
        switch (k)
        {
            case "ctrl+s": return new ushort[] { CTRL, 0x53 };
            case "ctrl+c": return new ushort[] { CTRL, 0x43 };
            case "ctrl+v": return new ushort[] { CTRL, 0x56 };
            case "ctrl+x": return new ushort[] { CTRL, 0x58 };
            case "ctrl+a": return new ushort[] { CTRL, 0x41 };
            case "ctrl+z": return new ushort[] { CTRL, 0x5A };
            case "ctrl+y": return new ushort[] { CTRL, 0x59 };
            case "ctrl+f": return new ushort[] { CTRL, 0x46 };
            case "ctrl+p": return new ushort[] { CTRL, 0x50 };
            case "ctrl+n": return new ushort[] { CTRL, 0x4E };
            case "ctrl+t": return new ushort[] { CTRL, 0x54 };
            case "ctrl+tab": return new ushort[] { CTRL, 0x09 };
            case "ctrl+shift+tab": return new ushort[] { CTRL, SHIFT, 0x09 };
            case "ctrl+w": return new ushort[] { CTRL, 0x57 };
            case "tab": return new ushort[] { 0x09 };
            case "shift+tab": return new ushort[] { SHIFT, 0x09 };
            case "entree": return new ushort[] { 0x0D };
            case "echap": return new ushort[] { 0x1B };
            case "espace": return new ushort[] { 0x20 };
            case "haut": return new ushort[] { 0x26 };
            case "bas": return new ushort[] { 0x28 };
            case "gauche": return new ushort[] { 0x25 };
            case "droite": return new ushort[] { 0x27 };
            case "pageup": return new ushort[] { 0x21 };
            case "pagedown": return new ushort[] { 0x22 };
            case "debut": return new ushort[] { 0x24 };
            case "fin": return new ushort[] { 0x23 };
            case "retour": return new ushort[] { 0x08 };
        }
        return null;
    }

    static INPUT KeyInput(ushort vk, bool up)
    {
        var inp = new INPUT { type = 1 };
        uint ext = (vk >= 0x21 && vk <= 0x28) ? 1u : 0u; // arrows, page and home/end keys are extended keys
        inp.u.ki = new KEYBDINPUT { wVk = vk, dwFlags = (up ? 2u : 0u) | ext, dwExtraInfo = Win.Marker };
        return inp;
    }

    static void Press(ushort[] combo)
    {
        var list = new List<INPUT>();
        foreach (var k in combo) list.Add(KeyInput(k, false));
        for (int i = combo.Length - 1; i >= 0; i--) list.Add(KeyInput(combo[i], true));
        SendInput((uint)list.Count, list.ToArray(), Marshal.SizeOf(typeof(INPUT)));
    }

    static void ReleaseModifiers()
    {
        try
        {
            var list = new List<INPUT>();
            foreach (ushort k in new ushort[] { 0x10, 0x11, 0x12, 0x5B, 0x5C }) list.Add(KeyInput(k, true));
            SendInput((uint)list.Count, list.ToArray(), Marshal.SizeOf(typeof(INPUT)));
        }
        catch { }
    }
}
