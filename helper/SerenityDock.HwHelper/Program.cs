// Serenity Dock hardware helper.
//
// Started by Task Scheduler (with highest privileges) when Serenity Dock asks
// for it. Connects to the app's control pipe, checks that the other end
// really is serenitydock.exe from the folder above, then reads hardware
// sensors with LibreHardwareMonitor and writes them into the app's shared
// memory. Exits when the app says goodbye or the pipe closes.
// sd-probe.exe from the same folder is accepted too, for diagnostics.

using System.Diagnostics;
using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Security.Principal;
using LibreHardwareMonitor.Hardware;
using Microsoft.Win32.SafeHandles;

namespace SerenityDock.HwHelper;

internal static class Program
{
    private const int ConnectTimeoutMs = 30_000;

    /// <summary>Exit codes, also visible in Task Scheduler's history.</summary>
    private enum Exit
    {
        Ok = 0,
        AlreadyRunning = 1,
        NoApp = 2,
        WrongServer = 3,
        NoSharedMemory = 4,
    }

    private static int Main()
    {
        using var single = new Mutex(true, @"Local\SerenityDock.HwHelper", out var first);
        if (!first) return (int)Exit.AlreadyRunning;

        var session = Process.GetCurrentProcess().SessionId;
        using var pipe = new NamedPipeClientStream(".", Protocol.PipeName(session), PipeDirection.In);
        try
        {
            pipe.Connect(ConnectTimeoutMs);
        }
        catch (Exception e) when (e is TimeoutException or IOException)
        {
            return (int)Exit.NoApp;
        }
        if (!ServerIsSerenityDock(pipe.SafePipeHandle)) return (int)Exit.WrongServer;

        SharedFrame frame;
        try
        {
            frame = SharedFrame.Open();
        }
        catch (Exception e) when (e is FileNotFoundException or IOException or UnauthorizedAccessException)
        {
            return (int)Exit.NoSharedMemory;
        }

        using (frame)
        {
            var state = new ControlState();
            var reader = new Thread(() => ReadControl(pipe, state)) { IsBackground = true, Name = "control" };
            reader.Start();
            Run(frame, state);
        }
        return (int)Exit.Ok;
    }

    private static void Run(SharedFrame frame, ControlState state)
    {
        var computer = new Computer
        {
            IsCpuEnabled = true,
            IsGpuEnabled = true,
            IsMotherboardEnabled = true,
            IsPsuEnabled = true,
        };
        // Opening probes the hardware and loads the PawnIO driver if it is
        // installed; without it CPU temperatures and fans stay empty.
        computer.Open();
        try
        {
            var pid = (uint)Environment.ProcessId;
            var elevated = IsElevated() ? Protocol.FlagElevated : 0u;
            while (!state.Closed)
            {
                var (interval, wanted) = state.Current;
                if (wanted != 0)
                {
                    var raws = Collect(computer, wanted);
                    var readings = SensorMap.Map(raws, wanted);
                    var flags = elevated | (readings.Any(r => r.Id == SensorId.CpuTemp) ? Protocol.FlagCpuTemp : 0u);
                    frame.Write(pid, (ulong)Environment.TickCount64, flags, readings);
                }
                state.Wait(wanted == 0 ? Timeout.Infinite : (int)Math.Clamp(interval, 250u, 60_000u));
            }
        }
        finally
        {
            computer.Close();
        }
    }

    private static Hw Classify(HardwareType t) => t switch
    {
        HardwareType.Cpu => Hw.Cpu,
        HardwareType.Motherboard => Hw.Motherboard,
        HardwareType.SuperIO => Hw.SuperIO,
        HardwareType.GpuNvidia => Hw.GpuNvidia,
        HardwareType.GpuAmd => Hw.GpuAmd,
        HardwareType.GpuIntel => Hw.GpuIntel,
        HardwareType.Psu => Hw.Psu,
        _ => Hw.Other,
    };

    private static Kind Classify(SensorType t) => t switch
    {
        SensorType.Temperature => Kind.Temperature,
        SensorType.Fan => Kind.Fan,
        SensorType.Power => Kind.Power,
        SensorType.Load => Kind.Load,
        SensorType.Clock => Kind.Clock,
        _ => Kind.Other,
    };

    /// <summary>Update only the hardware the wanted indicators need, then list its sensors.</summary>
    private static List<Raw> Collect(Computer computer, ushort wanted)
    {
        bool W(SensorId id) => Control.Wants(wanted, id);
        var needCpu = W(SensorId.CpuTemp) || W(SensorId.PowerTotal);
        var needBoard = W(SensorId.CpuFan);
        var needGpu = W(SensorId.GpuTemp) || W(SensorId.GpuLoad) || W(SensorId.GpuClock) || W(SensorId.GpuFan)
                      || W(SensorId.PowerTotal);
        var needPsu = W(SensorId.PowerTotal);

        var raws = new List<Raw>();
        var device = 0;
        foreach (var hardware in computer.Hardware)
        {
            var hw = Classify(hardware.HardwareType);
            var needed = hw switch
            {
                Hw.Cpu => needCpu,
                Hw.Motherboard or Hw.SuperIO => needBoard,
                Hw.GpuNvidia or Hw.GpuAmd or Hw.GpuIntel => needGpu,
                Hw.Psu => needPsu,
                _ => false,
            };
            device++;
            if (!needed) continue;

            hardware.Update();
            AddSensors(raws, hw, device, hardware);
            foreach (var sub in hardware.SubHardware)
            {
                sub.Update();
                // Super I/O chips (where the fan headers are) hang under the motherboard.
                AddSensors(raws, Classify(sub.HardwareType) == Hw.SuperIO ? Hw.SuperIO : hw, device, sub);
            }
        }
        return raws;
    }

    private static void AddSensors(List<Raw> raws, Hw hw, int device, IHardware hardware)
    {
        foreach (var s in hardware.Sensors)
        {
            raws.Add(new Raw(hw, device, Classify(s.SensorType), s.Name ?? string.Empty, s.Value));
        }
    }

    private static void ReadControl(NamedPipeClientStream pipe, ControlState state)
    {
        var buf = new byte[Protocol.ControlLen];
        try
        {
            while (true)
            {
                pipe.ReadExactly(buf);
                var msg = Control.Decode(buf);
                if (msg is null) continue;
                if (msg.Value.IsBye) break;
                state.Set(msg.Value.IntervalMs, msg.Value.Wanted);
            }
        }
        catch (Exception e) when (e is IOException or EndOfStreamException or ObjectDisposedException)
        {
            // The app closed or crashed.
        }
        state.Close();
    }

    private static bool IsElevated()
    {
        using var id = WindowsIdentity.GetCurrent();
        return new WindowsPrincipal(id).IsInRole(WindowsBuiltInRole.Administrator);
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetNamedPipeServerProcessId(SafePipeHandle pipe, out uint serverProcessId);

    /// <summary>Executables shipped next to the hwhelper folder that may drive the helper.</summary>
    private static readonly string[] TrustedServers = { "serenitydock.exe", "sd-probe.exe" };

    /// <summary>
    /// The helper runs elevated, so it only talks to Serenity Dock's own
    /// executables in the folder that contains the helper's own folder.
    /// </summary>
    private static bool ServerIsSerenityDock(SafePipeHandle pipe)
    {
        if (!GetNamedPipeServerProcessId(pipe, out var pid)) return false;
        try
        {
            using var server = Process.GetProcessById((int)pid);
            var path = server.MainModule?.FileName;
            if (path is null) return false;
            var appDir = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, ".."));
            var actual = Path.GetFullPath(path);
            return TrustedServers.Any(name => string.Equals(
                actual, Path.Combine(appDir, name), StringComparison.OrdinalIgnoreCase));
        }
        catch (Exception e) when (e is ArgumentException or InvalidOperationException
                                      or System.ComponentModel.Win32Exception)
        {
            return false;
        }
    }
}

/// <summary>Configuration shared between the control reader and the sampling loop.</summary>
internal sealed class ControlState
{
    private readonly object _lock = new();
    private uint _interval = 1000;
    private ushort _wanted;
    private bool _closed;

    public bool Closed
    {
        get { lock (_lock) return _closed; }
    }

    public (uint Interval, ushort Wanted) Current
    {
        get { lock (_lock) return (_interval, _wanted); }
    }

    public void Set(uint interval, ushort wanted)
    {
        lock (_lock)
        {
            _interval = interval;
            _wanted = wanted;
            Monitor.PulseAll(_lock);
        }
    }

    public void Close()
    {
        lock (_lock)
        {
            _closed = true;
            Monitor.PulseAll(_lock);
        }
    }

    /// <summary>Sleep for <paramref name="ms"/>, or until the configuration changes or the app leaves.</summary>
    public void Wait(int ms)
    {
        lock (_lock)
        {
            if (!_closed) Monitor.Wait(_lock, ms);
        }
    }
}
