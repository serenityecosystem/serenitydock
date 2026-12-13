// Picks one value per indicator out of everything LibreHardwareMonitor
// reports. Kept free of LHM types so the rules can be unit-tested.

namespace SerenityDock.HwHelper;

internal enum Hw { Cpu, Motherboard, SuperIO, GpuNvidia, GpuAmd, GpuIntel, Psu, Other }

internal enum Kind { Temperature, Fan, Power, Load, Clock, Other }

internal readonly record struct Raw(Hw Hardware, int Device, Kind Kind, string Name, float? Value)
{
    /// <summary>The value; only call on sensors already filtered to have one.</summary>
    public float V => Value ?? 0f;
}

internal static class SensorMap
{
    private static bool Has(string name, string part) =>
        name.Contains(part, StringComparison.OrdinalIgnoreCase);

    /// <summary>The first candidate matching the earliest pattern, else null.</summary>
    private static Raw? Prefer(IReadOnlyList<Raw> candidates, params string[] patterns)
    {
        foreach (var p in patterns)
        {
            foreach (var c in candidates)
            {
                if (Has(c.Name, p)) return c;
            }
        }
        return null;
    }

    private static Raw Largest(IReadOnlyList<Raw> candidates)
    {
        var best = candidates[0];
        foreach (var c in candidates)
        {
            if (c.V > best.V) best = c;
        }
        return best;
    }

    private static float? CpuTemperature(List<Raw> all)
    {
        var temps = all.Where(r => r.Hardware == Hw.Cpu && r.Kind == Kind.Temperature && r.V > 0 && r.V < 125)
                       .ToList();
        if (temps.Count == 0) return null;
        // Intel: "CPU Package". AMD: "Core (Tctl/Tdie)". Then per-core summaries.
        var pick = Prefer(temps, "Package", "Tctl/Tdie", "Tdie", "Tctl", "Core Max", "Core Average") ?? Largest(temps);
        return pick.V;
    }

    private static (float Value, bool Estimated)? CpuFan(List<Raw> all)
    {
        var fans = all.Where(r => (r.Hardware == Hw.Motherboard || r.Hardware == Hw.SuperIO)
                                  && r.Kind == Kind.Fan && r.V > 0)
                      .ToList();
        if (fans.Count == 0) return null;
        var named = Prefer(fans, "CPU");
        if (named.HasValue) return (named.Value.V, false);
        // Most boards wire the CPU cooler to the first header, but the name
        // does not say so: flag it as an estimate.
        return (fans[0].V, true);
    }

    /// <summary>Sensors of the GPU NVML does not cover first: AMD, then Intel, then NVIDIA.</summary>
    private static List<Raw> PreferredGpu(List<Raw> all)
    {
        foreach (var hw in new[] { Hw.GpuAmd, Hw.GpuIntel, Hw.GpuNvidia })
        {
            var devices = all.Where(r => r.Hardware == hw).Select(r => r.Device).ToList();
            if (devices.Count > 0)
            {
                var first = devices.Min();
                return all.Where(r => r.Hardware == hw && r.Device == first).ToList();
            }
        }
        return new List<Raw>();
    }

    private static float? GpuValue(List<Raw> gpu, Kind kind)
    {
        var list = gpu.Where(r => r.Kind == kind).ToList();
        if (list.Count == 0) return null;
        var pick = Prefer(list, "GPU Core", "Core") ?? list[0];
        return pick.V;
    }

    private static float? GpuFan(List<Raw> gpu)
    {
        foreach (var r in gpu)
        {
            if (r.Kind == Kind.Fan && r.V > 0) return r.V;
        }
        return null;
    }

    private static (float Value, bool Estimated)? TotalPower(List<Raw> all)
    {
        // A monitored PSU (e.g. Corsair with a USB link) knows the real total.
        var psu = all.Where(r => r.Hardware == Hw.Psu && r.Kind == Kind.Power && r.V > 0).ToList();
        if (psu.Count > 0)
        {
            var total = Prefer(psu, "Total") ?? Largest(psu);
            return (total.V, false);
        }

        var cpu = all.Where(r => r.Hardware == Hw.Cpu && r.Kind == Kind.Power && r.V > 0).ToList();
        if (cpu.Count == 0) return null;
        var cpuWatts = (Prefer(cpu, "Package") ?? Largest(cpu)).V;

        // One figure per GPU: its largest power sensor is the board or package total.
        var gpuWatts = all.Where(r => (r.Hardware == Hw.GpuNvidia || r.Hardware == Hw.GpuAmd || r.Hardware == Hw.GpuIntel)
                                      && r.Kind == Kind.Power && r.V > 0)
                          .GroupBy(r => (r.Hardware, r.Device))
                          .Sum(g => g.Max(r => r.V));
        return (cpuWatts + gpuWatts, true);
    }

    public static List<Reading> Map(IEnumerable<Raw> raws, ushort wanted)
    {
        var all = raws.Where(r => r.Value.HasValue && float.IsFinite(r.Value.Value)).ToList();
        var result = new List<Reading>();

        void Add(SensorId id, float? value, bool estimated)
        {
            if (Control.Wants(wanted, id) && value.HasValue) result.Add(new Reading(id, value.Value, estimated));
        }

        Add(SensorId.CpuTemp, CpuTemperature(all), false);
        var fan = CpuFan(all);
        if (fan.HasValue) Add(SensorId.CpuFan, fan.Value.Value, fan.Value.Estimated);

        var gpu = PreferredGpu(all);
        Add(SensorId.GpuTemp, GpuValue(gpu, Kind.Temperature), false);
        Add(SensorId.GpuLoad, GpuValue(gpu, Kind.Load), false);
        Add(SensorId.GpuClock, GpuValue(gpu, Kind.Clock), false);
        Add(SensorId.GpuFan, GpuFan(gpu), false);

        var power = TotalPower(all);
        if (power.HasValue) Add(SensorId.PowerTotal, power.Value.Value, power.Value.Estimated);
        return result;
    }
}
