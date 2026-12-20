using System;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Management;
using System.Reflection;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("Jarvis Setup")]
[assembly: AssemblyProduct("Jarvis")]
[assembly: AssemblyVersion("1.60.0.0")]

static class JarvisSetup
{
    public const string Version = "1.60.0";
    static readonly string Local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
    public static readonly string Dest = Path.Combine(Local, "Programs", "Jarvis");
    const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Jarvis";
    // The installer speaks the language of Windows: French, or English for every other language.
    static readonly bool French = CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "fr";
    public static string L(string fr, string en) { return French ? fr : en; }

    static readonly string[,] Files =
    {
        { "Jarvis.exe", "Jarvis.exe" },
        { "server.js", "server.js" },
        { "agenda.js", "agenda.js" },
        { "meetings.js", "meetings.js" },
        { "meeting-context.js", "meeting-context.js" },
        { "memory.js", "memory.js" },
        { "history-search.js", "history-search.js" },
        { "turns.js", "turns.js" },
        { "ollama.js", "ollama.js" },
        { "backup.js", "backup.js" },
        { "gesture-risk.js", "gesture-risk.js" },
        { "quick-orders.js", "quick-orders.js" },
        { "notify.js", "notify.js" },
        { "mood.js", "mood.js" },
        { "mission.js", "mission.js" },
        { "activity.js", "activity.js" },
        { "history-summary.js", "history-summary.js" },
        { "skills-store.js", "skills-store.js" },
        { "learning.js", "learning.js" },
        { "transcribe.js", "transcribe.js" },
        { "stt-live.js", "stt-live.js" },
        { "updater.js", "updater.js" },
        { "disk-usage.js", "disk-usage.js" },
        { "recorder.js", "recorder.js" },
        { "stt.js", "stt.js" },
        { "native-speech.js", "native-speech.js" },
        { "summary.js", "summary.js" },
        { "providers.js", "providers.js" },
        { "connector.js", "connector.js" },
        { "tools.js", "tools.js" },
        { "focus.js", "focus.js" },
        { "stats.js", "stats.js" },
        { "usage-counter.js", "usage-counter.js" },
        { "feedback.js", "feedback.js" },
        { "profile-source.js", "profile-source.js" },
        { "prompts.js", "prompts.js" },
        { "dictionary-store.js", "dictionary-store.js" },
        { "local-tools.js", "local-tools.js" },
        { "local-files.js", "local-files.js" },
        { "local-shell.js", "local-shell.js" },
        { "browser-pilot.js", "browser-pilot.js" },
        { "mcp.js", "mcp.js" },
        { "mcp-client.js", "mcp-client.js" },
        { "mcp-oauth.js", "mcp-oauth.js" },
        { "notion-mcp.js", "notion-mcp.js" },
        { "services.js", "services.js" },
        { "mcp-import.js", "mcp-import.js" },
        { "agents.js", "agents.js" },
        { "casquettes.js", "casquettes.js" },
        { "clarify.js", "clarify.js" },
        { "actions.js", @"public\actions.js" },
        { "jarvis.ico", "jarvis.ico" },
        { "index.html", @"public\index.html" },
        { "style.css", @"public\style.css" },
        { "app.js", @"public\app.js" },
        { "public-native-speech.js", @"public\native-speech.js" },
        { "turn-ui.js", @"public\turn-ui.js" },
        { "local-models-ui.js", @"public\local-models-ui.js" },
        { "backup-ui.js", @"public\backup-ui.js" },
        { "activity-ui.js", @"public\activity-ui.js" },
        { "sphere.js", @"public\sphere.js" },
        { "notes.js", @"public\notes.js" },
        { "learn-card.js", @"public\learn-card.js" },
        { "memory-ui.js", @"public\memory-ui.js" },
        { "home.js", @"public\home.js" },
        { "identity.js", @"public\identity.js" },
        { "agent-picker.js", @"public\agent-picker.js" },
        { "wake-words.js", @"public\wake-words.js" },
        { "app-launch.js", @"public\app-launch.js" },
        { "focus-ui.js", @"public\focus-ui.js" },
        { "templates-ui.js", @"public\templates-ui.js" },
        { "tools-ui.js", @"public\tools-ui.js" },
        { "agents-ui.js", @"public\agents-ui.js" },
        { "frontmatter.js", @"public\frontmatter.js" },
        { "ask-card.js", @"public\ask-card.js" },
        { "harnais-ui.js", @"public\harnais-ui.js" },
        { "code.js", @"public\code.js" },
        { "modals.js", @"public\modals.js" },
        { "xterm.js", @"public\xterm.js" },
        { "xterm-fit.js", @"public\xterm-fit.js" },
        { "xterm.css", @"public\xterm.css" },
        { "proposal-card.js", @"public\proposal-card.js" },
        { "connect-card.js", @"public\connect-card.js" },
        { "casquettes-ui.js", @"public\casquettes-ui.js" },
        { "mail-ui.js", @"public\mail-ui.js" },
        { "connectors.js", @"public\connectors.js" },
        { "meeting-send.js", @"public\meeting-send.js" },
        { "service-logos.js", @"public\service-logos.js" },
        { "services-catalog.js", @"public\services-catalog.js" },
        { "mcp-ui.js", @"public\mcp-ui.js" },
        { "learning-ui.js", @"public\learning-ui.js" },
        { "notify-ui.js", @"public\notify-ui.js" },
        { "welcome.js", @"public\welcome.js" },
        { "tutorial.js", @"public\tutorial.js" },
        { "stats-ui.js", @"public\stats-ui.js" },
        { "feedback-ui.js", @"public\feedback-ui.js" },
        { "tips.js", @"public\tips.js" },
        { "donate.js", @"public\donate.js" },
        { "dictionary.js", @"public\dictionary.js" },
        { "i18n.js", @"public\i18n.js" },
        { "i18n-es.js", @"public\i18n-es.js" },
        { "i18n-de.js", @"public\i18n-de.js" },
        { "i18n-it.js", @"public\i18n-it.js" },
        { "i18n-pt.js", @"public\i18n-pt.js" },
        { "i18n-ru.js", @"public\i18n-ru.js" },
        { "i18n-zh.js", @"public\i18n-zh.js" },
        { "i18n-ja.js", @"public\i18n-ja.js" },
        { "i18n-hi.js", @"public\i18n-hi.js" },
        { "i18n-bn.js", @"public\i18n-bn.js" },
        { "i18n-ar.js", @"public\i18n-ar.js" },
        { "languages.js", "languages.js" },
        { "mailer.js", "mailer.js" },
        { "connectors-store.js", "connectors-store.js" },
        { "machine.js", "machine.js" },
        { "ai-catalog.js", @"public\ai-catalog.js" },
        { "ai-setup.js", @"public\ai-setup.js" },
        { "rich-select.js", @"public\rich-select.js" },
        { "chain.js", "chain.js" },
        { "chain-ui.js", @"public\chain-ui.js" },
        { "shortcuts.js", "shortcuts.js" },
        { "assistant.js", "assistant.js" },
        { "window-context.js", "window-context.js" },
        { "assistant.html", @"public\assistant.html" },
        { "assistant-ui.js", @"public\assistant-ui.js" },
        { "attachments.js", "attachments.js" },
        { "attach-ui.js", @"public\attach-ui.js" },
        { "shortcuts-ui.js", @"public\shortcuts-ui.js" },
        { "platform.js", @"public\platform.js" },
        { "open-url.js", "open-url.js" },
        { "claude-agents.js", "claude-agents.js" },
        { "harnais-store.js", "harnais-store.js" },
        { "app-code.js", "app-code.js" },
        { "code-sessions.js", "code-sessions.js" },
        { "code-terminal.js", "code-terminal.js" },
        { "github.js", "github.js" },
        { "jarvis-pty.exe", "jarvis-pty.exe" },
        { "manifest.webmanifest", @"public\manifest.webmanifest" },
        { "icon-192.png", @"public\icon-192.png" },
        { "icon-512.png", @"public\icon-512.png" },
        { "icon-assistant-192.png", @"public\icon-assistant-192.png" },
        { "logo-gemini.svg", @"public\logos\gemini.svg" },
        { "logo-openai.svg", @"public\logos\openai.svg" },
        { "logo-claude.svg", @"public\logos\claude.svg" },
        { "logo-mistral.svg", @"public\logos\mistral.svg" },
        { "logo-groq.svg", @"public\logos\groq.svg" },
        { "logo-openrouter.svg", @"public\logos\openrouter.svg" },
        { "logo-ollama.svg", @"public\logos\ollama.svg" },
        { "logo-other.svg", @"public\logos\other.svg" },
        { "logo-pc.svg", @"public\logos\pc.svg" },
        { "logo-chrome.svg", @"public\logos\chrome.svg" },
        { "logos-CREDITS.md", @"public\logos\CREDITS.md" },
    };

    [STAThread]
    static void Main(string[] args)
    {
        bool silent = args.Length > 0 && args[0].Equals("/S", StringComparison.OrdinalIgnoreCase);
        if (silent)
        {
            try { Install(true, ""); Environment.Exit(0); }
            catch (Exception e) { Console.Error.WriteLine(e); Environment.Exit(1); }
        }
        Application.EnableVisualStyles();
        // Update (launched by the app, or Jarvis already installed): no wizard, just a small progress window.
        bool update = args.Length > 0 && args[0].Equals("/update", StringComparison.OrdinalIgnoreCase);
        if (update || IsInstalled()) Application.Run(new UpdateForm());
        else Application.Run(new SetupForm());
    }

    public static bool IsInstalled()
    {
        try
        {
            using (var k = Registry.CurrentUser.OpenSubKey(UninstallKey))
                if (k != null && File.Exists(Path.Combine(Dest, "Jarvis.exe"))) return true;
        }
        catch { }
        return false;
    }

    // Keeps the user's earlier choice: the desktop shortcut stays if it is there, stays away if it is not.
    public static bool HasDesktopShortcut()
    {
        return File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Jarvis.lnk"));
    }

    public static void Install(bool desktopShortcut, string harnessFolder)
    {
        StopRunningJarvis();
        Directory.CreateDirectory(Path.Combine(Dest, "public"));
        Directory.CreateDirectory(Path.Combine(Dest, @"public\logos"));
        Directory.CreateDirectory(Path.Combine(Dest, "node"));
        for (int i = 0; i < Files.GetLength(0); i++)
            Extract(Files[i, 0], Path.Combine(Dest, Files[i, 1]), false);
        // Jarvis's own Node.js: nothing to install by hand, and always the version Jarvis is tested with.
        Extract("node.exe.gz", Path.Combine(Dest, @"node\node.exe"), true);
        Extract("node-LICENSE.gz", Path.Combine(Dest, @"node\LICENSE"), true);

        // The common folder for the code apps' skills and agents (#372): Jarvis reads this marker at its
        // first launch only; afterwards the folder lives in its settings and can be changed there.
        if (!string.IsNullOrWhiteSpace(harnessFolder))
        {
            string data = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Jarvis");
            Directory.CreateDirectory(data);
            File.WriteAllText(Path.Combine(data, "harnais-dossier.txt"), harnessFolder.Trim());
        }

        RemoveStaleFiles();

        string exe = Path.Combine(Dest, "Jarvis.exe");
        // A shortcut an antivirus refuses must not stop the install before the version is registered (#406).
        try { CreateShortcut(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Jarvis.lnk"), exe); } catch { }
        string desktopLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Jarvis.lnk");
        try
        {
            if (desktopShortcut) CreateShortcut(desktopLnk, exe);
            else if (File.Exists(desktopLnk)) File.Delete(desktopLnk);
        }
        catch { }

        using (var k = Registry.CurrentUser.CreateSubKey(UninstallKey))
        {
            k.SetValue("DisplayName", "Jarvis");
            k.SetValue("DisplayVersion", Version);
            k.SetValue("Publisher", "Jarvis");
            k.SetValue("DisplayIcon", exe + ",0");
            k.SetValue("InstallLocation", Dest);
            k.SetValue("UninstallString", "\"" + exe + "\" --uninstall");
            k.SetValue("NoModify", 1, RegistryValueKind.DWord);
            k.SetValue("NoRepair", 1, RegistryValueKind.DWord);
            k.SetValue("EstimatedSize", 130000, RegistryValueKind.DWord);
        }

        // Start with Windows so the shortcuts always work.
        using (var run = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run"))
            run.SetValue("Jarvis", "\"" + exe + "\" --tray");
    }

    // Code files of older versions (planner.js, public/schedule-ui.js...) stay behind otherwise (#406).
    // Only .js/.html/.css directly in the app folder or in public\ are considered; logos, node and data are never touched.
    static void RemoveStaleFiles()
    {
        var keep = new System.Collections.Generic.HashSet<string>(StringComparer.OrdinalIgnoreCase);
        for (int i = 0; i < Files.GetLength(0); i++) keep.Add(Path.Combine(Dest, Files[i, 1]));
        foreach (string dir in new[] { Dest, Path.Combine(Dest, "public") })
        {
            try
            {
                foreach (string f in Directory.GetFiles(dir))
                {
                    string ext = Path.GetExtension(f).ToLowerInvariant();
                    if (ext != ".js" && ext != ".html" && ext != ".css") continue;
                    if (keep.Contains(f)) continue;
                    try { File.Delete(f); } catch { }
                }
            }
            catch { }
        }
    }

    // Opens Jarvis, retrying for a while: an antivirus may hold the brand-new Jarvis.exe while it scans it
    // ("Access denied"), although the install itself has worked (#406).
    public static bool StartJarvis(string args)
    {
        string exe = Path.Combine(Dest, "Jarvis.exe");
        for (int attempt = 0; ; attempt++)
        {
            try
            {
                Process.Start(new ProcessStartInfo(exe, args) { UseShellExecute = true, WorkingDirectory = Dest });
                return true;
            }
            catch (Exception)
            {
                if (attempt >= 15) return false;
                Thread.Sleep(2000);
            }
        }
    }

    public static string BlockedMessage()
    {
        return L("Jarvis est bien installé, mais Windows ou votre antivirus en bloque l'ouverture pour l'instant (analyse en cours).\n\nAttendez une à deux minutes, puis ouvrez Jarvis depuis le menu Démarrer. Si votre antivirus l'a mis en quarantaine, restaurez-le et ajoutez une exception pour le dossier :\n" + Dest,
                 "Jarvis is installed, but Windows or your antivirus is blocking it from opening for now (scan in progress).\n\nWait a minute or two, then open Jarvis from the Start menu. If your antivirus quarantined it, restore it and add an exception for the folder:\n" + Dest);
    }

    static void Extract(string resource, string target, bool gzip)
    {
        using (var res = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource))
        {
            if (res == null) throw new Exception(L("Fichier manquant dans l'installeur : ", "File missing from the installer: ") + resource);
            for (int attempt = 0; ; attempt++)
            {
                try
                {
                    res.Position = 0;
                    using (var f = File.Create(target))
                    {
                        if (gzip) { using (var z = new GZipStream(res, CompressionMode.Decompress, true)) z.CopyTo(f); }
                        else res.CopyTo(f);
                    }
                    break;
                }
                catch (Exception e)
                {
                    // a file still in use, or held by an antivirus scan ("Access denied", #406)
                    if (!(e is IOException) && !(e is UnauthorizedAccessException)) throw;
                    if (attempt >= 20) throw;
                    Thread.Sleep(500);
                }
            }
        }
    }

    static void CreateShortcut(string lnkPath, string exe)
    {
        Type t = Type.GetTypeFromProgID("WScript.Shell");
        dynamic shell = Activator.CreateInstance(t);
        dynamic lnk = shell.CreateShortcut(lnkPath);
        lnk.TargetPath = exe;
        lnk.WorkingDirectory = Path.GetDirectoryName(exe);
        lnk.IconLocation = exe + ",0";
        lnk.Description = L("Jarvis, votre assistant vocal", "Jarvis, your voice assistant");
        lnk.Save();
    }

    static void StopRunningJarvis()
    {
        string needle = Dest.ToLowerInvariant();
        string browserNeedle = "\\jarvis\\navigateur";
        try
        {
            using (var s = new ManagementObjectSearcher("SELECT ProcessId, ExecutablePath, CommandLine FROM Win32_Process WHERE Name='Jarvis.exe' OR Name='node.exe' OR Name='jarvis-pty.exe' OR Name='chrome.exe' OR Name='msedge.exe'"))
            {
                foreach (ManagementObject p in s.Get())
                {
                    string path = (((p["ExecutablePath"] as string) ?? "") + " " + ((p["CommandLine"] as string) ?? "")).ToLowerInvariant();
                    // The Jarvis browser window (--user-data-dir=...\Jarvis\Navigateur) would otherwise survive the update and keep the old page.
                    // Only browsers using that profile match, never the user's other Chrome/Edge windows.
                    if (!path.Contains(needle) && !path.Contains(browserNeedle)) continue;
                    try { Process.GetProcessById(Convert.ToInt32(p["ProcessId"])).Kill(); } catch { }
                }
            }
        }
        catch { }
        Thread.Sleep(500);
    }
}

class SetupForm : JarvisForm
{
    readonly Label info = new Label();
    readonly JarvisCheck desktop = new JarvisCheck();
    readonly JarvisCheck launch = new JarvisCheck();
    // The common folder for the code apps' skills and agents (#372): optional, a sane default when left alone.
    readonly JarvisCheck harnais = new JarvisCheck();
    readonly JarvisButton harnaisPick = new JarvisButton();
    readonly Label harnaisDir = new Label();
    readonly JarvisButton action = new JarvisButton();
    bool done;

    public SetupForm()
    {
        Text = JarvisSetup.L("Installation de Jarvis", "Install Jarvis");
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        ClientSize = new Size(460, 306);

        var logo = new PictureBox
        {
            Image = new Icon(Icon, 64, 64).ToBitmap(),
            SizeMode = PictureBoxSizeMode.CenterImage,
            BackColor = JarvisTheme.Bg,
            Bounds = new Rectangle(20, 24, 72, 72)
        };
        var title = new Label
        {
            Text = "Jarvis",
            Font = new Font("Segoe UI Light", 22f),
            ForeColor = JarvisTheme.Ink,
            BackColor = JarvisTheme.Bg,
            Bounds = new Rectangle(108, 20, 330, 40)
        };
        info.Text = JarvisSetup.L("Votre assistant vocal personnel.\nInstallé pour vous seul, il démarrera avec Windows.\nRien d'autre à installer.", "Your personal voice assistant.\nInstalled for you only, it will start with Windows.\nNothing else to install.");
        info.ForeColor = JarvisTheme.Ink;
        info.BackColor = JarvisTheme.Bg;
        info.Bounds = new Rectangle(110, 66, 330, 56);

        desktop.Text = JarvisSetup.L("Créer un raccourci sur le Bureau", "Create a desktop shortcut");
        desktop.Checked = true;
        desktop.Bounds = new Rectangle(110, 122, 330, 26);
        launch.Text = JarvisSetup.L("Lancer Jarvis à la fin", "Start Jarvis when done");
        launch.Checked = true;
        launch.Bounds = new Rectangle(110, 150, 330, 26);

        harnais.Text = JarvisSetup.L("Rassembler les skills et agents des apps de code (Claude Code, Vibe…) dans un dossier commun", "Gather the code apps' skills and agents (Claude Code, Vibe…) into one common folder");
        harnais.Checked = false;
        harnais.Bounds = new Rectangle(110, 178, 330, 40);
        harnaisPick.Text = JarvisSetup.L("Choisir le dossier…", "Choose the folder…");
        harnaisPick.Bounds = new Rectangle(110, 222, 150, 28);
        harnaisPick.Enabled = false;
        harnaisPick.Click += (s, e) =>
        {
            using (var d = new FolderBrowserDialog())
            {
                d.Description = JarvisSetup.L("Dossier où Jarvis rassemblera les skills et agents des apps de code.", "The folder where Jarvis gathers the code apps' skills and agents.");
                d.ShowNewFolderButton = true;
                if (d.ShowDialog(this) == DialogResult.OK) harnaisDir.Text = d.SelectedPath;
            }
        };
        harnaisDir.ForeColor = JarvisTheme.Ink;
        harnaisDir.BackColor = JarvisTheme.Bg;
        harnaisDir.AutoEllipsis = true;
        harnaisDir.Bounds = new Rectangle(268, 227, 172, 20);
        harnais.CheckedChanged += (s, e) => { harnaisPick.Enabled = harnais.Checked; if (!harnais.Checked) harnaisDir.Text = ""; };

        action.Text = JarvisSetup.L("Installer", "Install");
        action.Bounds = new Rectangle(330, 258, 110, 34);
        action.Click += OnAction;
        AcceptButton = action;

        Controls.AddRange(new Control[] { logo, title, info, desktop, launch, harnais, harnaisPick, harnaisDir, action });
    }

    void OnAction(object sender, EventArgs e)
    {
        if (done) { Close(); return; }
        action.Enabled = desktop.Enabled = launch.Enabled = harnais.Enabled = harnaisPick.Enabled = false;
        info.Text = JarvisSetup.L("Installation en cours…", "Installing…");
        Refresh();
        try
        {
            JarvisSetup.Install(desktop.Checked, harnais.Checked ? harnaisDir.Text : "");
            done = true;
            info.Text = desktop.Checked
                ? JarvisSetup.L("Jarvis est installé !\nVous le trouverez dans le menu Démarrer et sur le Bureau.", "Jarvis is installed!\nYou'll find it in the Start menu and on the desktop.")
                : JarvisSetup.L("Jarvis est installé !\nVous le trouverez dans le menu Démarrer.", "Jarvis is installed!\nYou'll find it in the Start menu.");
            action.Text = JarvisSetup.L("Terminer", "Finish");
            action.Enabled = true;
            if (launch.Checked)
            {
                info.Text = JarvisSetup.L("Jarvis est installé, ouverture…", "Jarvis is installed, opening…");
                Refresh();
                Cursor = Cursors.WaitCursor;
                bool started = JarvisSetup.StartJarvis("");
                Cursor = Cursors.Default;
                if (!started) JarvisBox.Show(this, JarvisSetup.BlockedMessage(), JarvisBoxKind.Error, false, false);
                else info.Text = desktop.Checked
                    ? JarvisSetup.L("Jarvis est installé !\nVous le trouverez dans le menu Démarrer et sur le Bureau.", "Jarvis is installed!\nYou'll find it in the Start menu and on the desktop.")
                    : JarvisSetup.L("Jarvis est installé !\nVous le trouverez dans le menu Démarrer.", "Jarvis is installed!\nYou'll find it in the Start menu.");
            }
        }
        catch (Exception ex)
        {
            info.Text = JarvisSetup.L("L'installation a échoué.", "The installation failed.");
            JarvisBox.Show(this, ex.Message, JarvisBoxKind.Error, false, false);
            action.Text = JarvisSetup.L("Fermer", "Close");
            action.Enabled = true;
            done = true;
        }
    }
}

// Shown instead of the wizard when Jarvis is already installed: reinstalls on its own, restarts Jarvis, closes itself.
class UpdateForm : JarvisForm
{
    public UpdateForm()
    {
        Text = "Jarvis";
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        ControlBox = false;
        ClientSize = new Size(360, 100);
        var label = new Label
        {
            Text = JarvisSetup.L("Mise à jour de Jarvis…", "Updating Jarvis…"),
            ForeColor = JarvisTheme.Ink,
            BackColor = JarvisTheme.Bg,
            Bounds = new Rectangle(20, 22, 320, 28)
        };
        var bar = new ProgressBar
        {
            Style = ProgressBarStyle.Marquee,
            Bounds = new Rectangle(20, 56, 320, 14)
        };
        Controls.AddRange(new Control[] { label, bar });
        Shown += OnShown;
    }

    void OnShown(object sender, EventArgs e)
    {
        bool desktop = JarvisSetup.HasDesktopShortcut();
        var worker = new Thread(delegate ()
        {
            string error = null;
            try
            {
                JarvisSetup.Install(desktop, "");
                // no --tray: the Jarvis window opens again
                if (!JarvisSetup.StartJarvis("")) error = JarvisSetup.BlockedMessage();
            }
            catch (Exception ex) { error = ex.Message; }
            try
            {
                BeginInvoke(new MethodInvoker(delegate ()
                {
                    if (error != null)
                        JarvisBox.Show(this, error, JarvisBoxKind.Error, false, false);
                    Close();
                }));
            }
            catch { }
        });
        worker.IsBackground = true;
        worker.Start();
    }
}
