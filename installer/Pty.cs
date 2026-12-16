// jarvis-pty.exe: runs a program in a Windows pseudo-console (ConPTY) and relays it over stdin and stdout (App Code, #549).
//   jarvis-pty.exe <cols> <rows> --run <command line, as it is>
// stdin takes frames: one letter, the length (4 bytes, little endian), the content. "i" = what is typed (UTF-8),
// "r" = the new size (cols and rows, 2 bytes each, little endian). stdout is the console's output, as it is.
// The program and everything it starts are in a job that dies with this process: when Jarvis closes stdin, or is killed,
// nothing is left behind. Exits with the program's own code. Windows 10 1809 or later.
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Microsoft.Win32.SafeHandles;

static class Pty
{
    const uint EXTENDED_STARTUPINFO_PRESENT = 0x00080000, CREATE_SUSPENDED = 0x00000004, INFINITE = 0xFFFFFFFF;
    const int STARTF_USESTDHANDLES = 0x100, MAX_FRAME = 4 * 1024 * 1024;
    const uint JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x2000;
    static readonly IntPtr PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE = (IntPtr)0x00020016;

    [StructLayout(LayoutKind.Sequential)] struct COORD { public short X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public int dwProcessId, dwThreadId; }
    [StructLayout(LayoutKind.Sequential)] struct STARTUPINFO
    {
        public int cb; public IntPtr lpReserved, lpDesktop, lpTitle;
        public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        public short wShowWindow, cbReserved2; public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }
    [StructLayout(LayoutKind.Sequential)] struct STARTUPINFOEX { public STARTUPINFO StartupInfo; public IntPtr lpAttributeList; }
    [StructLayout(LayoutKind.Sequential)] struct JOBOBJECT_BASIC_LIMIT_INFORMATION
    {
        public long PerProcessUserTimeLimit, PerJobUserTimeLimit; public uint LimitFlags;
        public UIntPtr MinimumWorkingSetSize, MaximumWorkingSetSize; public uint ActiveProcessLimit;
        public UIntPtr Affinity; public uint PriorityClass, SchedulingClass;
    }
    [StructLayout(LayoutKind.Sequential)] struct IO_COUNTERS { public ulong a, b, c, d, e, f; }
    [StructLayout(LayoutKind.Sequential)] struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    {
        public JOBOBJECT_BASIC_LIMIT_INFORMATION Basic; public IO_COUNTERS Io;
        public UIntPtr ProcessMemoryLimit, JobMemoryLimit, PeakProcessMemoryUsed, PeakJobMemoryUsed;
    }

    [DllImport("kernel32.dll", SetLastError = true)] static extern bool CreatePipe(out SafeFileHandle read, out SafeFileHandle write, IntPtr attributes, int size);
    [DllImport("kernel32.dll")] static extern int CreatePseudoConsole(COORD size, SafeFileHandle input, SafeFileHandle output, uint flags, out IntPtr console);
    [DllImport("kernel32.dll")] static extern int ResizePseudoConsole(IntPtr console, COORD size);
    [DllImport("kernel32.dll")] static extern void ClosePseudoConsole(IntPtr console);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool UpdateProcThreadAttribute(IntPtr list, uint flags, IntPtr attribute, IntPtr value, IntPtr size, IntPtr previous, IntPtr returned);
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessW(string app, StringBuilder commandLine, IntPtr processAttributes, IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string directory, ref STARTUPINFOEX startup, out PROCESS_INFORMATION process);
    [DllImport("kernel32.dll", SetLastError = true)] static extern uint ResumeThread(IntPtr thread);
    [DllImport("kernel32.dll", SetLastError = true)] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool GetExitCodeProcess(IntPtr process, out uint code);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool TerminateProcess(IntPtr process, uint code);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr CreateJobObjectW(IntPtr attributes, IntPtr name);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetInformationJobObject(IntPtr job, int kind, ref JOBOBJECT_EXTENDED_LIMIT_INFORMATION info, int size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetCommandLineW();

    static COORD Size(int cols, int rows) { return new COORD { X = (short)Math.Max(1, Math.Min(cols, 1000)), Y = (short)Math.Max(1, Math.Min(rows, 1000)) }; }
    static Exception Failed(string what) { return new Exception(what + " : " + new Win32Exception(Marshal.GetLastWin32Error()).Message); }

    static int Main(string[] args)
    {
        try { return Run(args); }
        catch (Exception e)
        {
            byte[] m = Encoding.UTF8.GetBytes("jarvis-pty : " + e.Message + "\r\n");
            using (Stream err = Console.OpenStandardError()) err.Write(m, 0, m.Length);
            return 70;
        }
    }

    static int Run(string[] args)
    {
        // the command line is taken as it was written: cutting it into arguments and back would change its quotes
        string all = Marshal.PtrToStringUni(GetCommandLineW());
        int at = all.IndexOf(" --run ", StringComparison.Ordinal), cols, rows;
        if (at < 0 || args.Length < 4 || !int.TryParse(args[0], out cols) || !int.TryParse(args[1], out rows)) throw new Exception("usage: jarvis-pty <cols> <rows> --run <command line>");

        SafeFileHandle consoleIn, typed, shown, consoleOut;
        if (!CreatePipe(out consoleIn, out typed, IntPtr.Zero, 0) || !CreatePipe(out shown, out consoleOut, IntPtr.Zero, 0)) throw Failed("CreatePipe");
        IntPtr console;
        int hr = CreatePseudoConsole(Size(cols, rows), consoleIn, consoleOut, 0, out console);
        if (hr != 0) throw new Exception("CreatePseudoConsole : 0x" + hr.ToString("X8"));
        // the console holds its own copies
        consoleIn.Dispose(); consoleOut.Dispose();

        IntPtr job = CreateJobObjectW(IntPtr.Zero, IntPtr.Zero);
        if (job == IntPtr.Zero) throw Failed("CreateJobObject");
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION limit = new JOBOBJECT_EXTENDED_LIMIT_INFORMATION();
        limit.Basic.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if (!SetInformationJobObject(job, 9, ref limit, Marshal.SizeOf(limit))) throw Failed("SetInformationJobObject");

        IntPtr size = IntPtr.Zero;
        InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
        STARTUPINFOEX startup = new STARTUPINFOEX();
        startup.StartupInfo.cb = Marshal.SizeOf(startup);
        // empty handles: without this the program would write to our own stdout instead of the console
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.lpAttributeList = Marshal.AllocHGlobal(size);
        if (!InitializeProcThreadAttributeList(startup.lpAttributeList, 1, 0, ref size)
            || !UpdateProcThreadAttribute(startup.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, console, (IntPtr)IntPtr.Size, IntPtr.Zero, IntPtr.Zero)) throw Failed("UpdateProcThreadAttribute");
        PROCESS_INFORMATION process;
        if (!CreateProcessW(null, new StringBuilder(all.Substring(at + 7)), IntPtr.Zero, IntPtr.Zero, false, EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED, IntPtr.Zero, null, ref startup, out process)) throw Failed("CreateProcess");
        // in the job before its first instruction: nothing it starts can escape
        if (!AssignProcessToJobObject(job, process.hProcess)) { string why = Failed("AssignProcessToJobObject").Message; TerminateProcess(process.hProcess, 1); throw new Exception(why); }
        ResumeThread(process.hThread);

        object closing = new object();
        bool closed = false;
        Thread reader = new Thread(() => Relay(shown));
        reader.IsBackground = true;
        reader.Start();
        Thread writer = new Thread(() =>
        {
            try
            {
                using (FileStream keys = new FileStream(typed, FileAccess.Write, 1))
                using (Stream input = Console.OpenStandardInput())
                {
                    byte[] head = new byte[5];
                    while (Fill(input, head, 5))
                    {
                        int length = BitConverter.ToInt32(head, 1);
                        if (length < 0 || length > MAX_FRAME) break;
                        byte[] body = new byte[length];
                        if (!Fill(input, body, length)) break;
                        if (head[0] == (byte)'i') { keys.Write(body, 0, length); keys.Flush(); }
                        else if (head[0] == (byte)'r' && length == 4)
                            lock (closing) if (!closed) ResizePseudoConsole(console, Size(BitConverter.ToUInt16(body, 0), BitConverter.ToUInt16(body, 2)));
                    }
                }
            }
            catch (IOException) { }
            catch (ObjectDisposedException) { }
            // Jarvis is gone, or asks to stop: leaving closes the job, and everything in it
            Environment.Exit(129);
        });
        writer.IsBackground = true;
        writer.Start();

        WaitForSingleObject(process.hProcess, INFINITE);
        uint code;
        GetExitCodeProcess(process.hProcess, out code);
        // closing the console sends what is left of its display, then ends the pipe; older Windows wait for the reader
        Thread end = new Thread(() => { lock (closing) { closed = true; ClosePseudoConsole(console); } });
        end.IsBackground = true;
        end.Start();
        reader.Join(5000);
        return unchecked((int)code);
    }

    static void Relay(SafeFileHandle shown)
    {
        byte[] b = new byte[65536];
        try
        {
            using (FileStream from = new FileStream(shown, FileAccess.Read, 1))
            using (Stream to = Console.OpenStandardOutput())
                for (int n; (n = from.Read(b, 0, b.Length)) > 0;) { to.Write(b, 0, n); to.Flush(); }
        }
        catch (IOException) { }   // the end of the pipe, or Jarvis no longer reads: the stdin thread ends the rest
        catch (ObjectDisposedException) { }
    }

    static bool Fill(Stream s, byte[] b, int count)
    {
        for (int at = 0, n; at < count; at += n) if ((n = s.Read(b, at, count - at)) <= 0) return false;
        return true;
    }
}
