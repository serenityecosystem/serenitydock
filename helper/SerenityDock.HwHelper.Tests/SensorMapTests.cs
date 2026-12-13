using SerenityDock.HwHelper;
using Xunit;

namespace SerenityDock.HwHelper.Tests;

public class SensorMapTests
{
    private const ushort All = 0x0FFF;

    private static Raw R(Hw hw, Kind kind, string name, float? value, int device = 1) =>
        new(hw, device, kind, name, value);

    private static Reading? Find(List<Reading> list, SensorId id) =>
        list.Where(r => r.Id == id).Select(r => (Reading?)r).FirstOrDefault();

    [Fact]
    public void IntelPackageTemperatureWins()
    {
        var raws = new[]
        {
            R(Hw.Cpu, Kind.Temperature, "CPU Core #1", 70),
            R(Hw.Cpu, Kind.Temperature, "CPU Package", 64),
            R(Hw.Cpu, Kind.Temperature, "Core Max", 72),
        };
        Assert.Equal(64f, Find(SensorMap.Map(raws, All), SensorId.CpuTemp)!.Value.Value);
    }

    [Fact]
    public void AmdTctlTdieIsUsed()
    {
        var raws = new[]
        {
            R(Hw.Cpu, Kind.Temperature, "Core (Tctl/Tdie)", 55.5f),
            R(Hw.Cpu, Kind.Temperature, "CCD1 (Tdie)", 50),
        };
        Assert.Equal(55.5f, Find(SensorMap.Map(raws, All), SensorId.CpuTemp)!.Value.Value);
    }

    [Fact]
    public void ImplausibleTemperaturesAreIgnored()
    {
        var raws = new[] { R(Hw.Cpu, Kind.Temperature, "CPU Package", 255), R(Hw.Cpu, Kind.Temperature, "x", null) };
        Assert.Null(Find(SensorMap.Map(raws, All), SensorId.CpuTemp));
    }

    [Fact]
    public void NamedCpuFanIsMeasuredFirstHeaderIsAnEstimate()
    {
        var named = new[] { R(Hw.SuperIO, Kind.Fan, "Fan #1", 900), R(Hw.SuperIO, Kind.Fan, "CPU Fan", 1200) };
        var a = Find(SensorMap.Map(named, All), SensorId.CpuFan)!.Value;
        Assert.Equal(1200f, a.Value);
        Assert.False(a.Estimated);

        var unnamed = new[] { R(Hw.SuperIO, Kind.Fan, "Fan #1", 0), R(Hw.SuperIO, Kind.Fan, "Fan #2", 850) };
        var b = Find(SensorMap.Map(unnamed, All), SensorId.CpuFan)!.Value;
        Assert.Equal(850f, b.Value);
        Assert.True(b.Estimated);
    }

    [Fact]
    public void AmdGpuIsPreferredOverNvidia()
    {
        var raws = new[]
        {
            R(Hw.GpuNvidia, Kind.Temperature, "GPU Core", 40, device: 2),
            R(Hw.GpuAmd, Kind.Temperature, "GPU Core", 61, device: 3),
            R(Hw.GpuAmd, Kind.Load, "GPU Core", 37, device: 3),
            R(Hw.GpuAmd, Kind.Fan, "GPU Fan", 1650, device: 3),
        };
        var map = SensorMap.Map(raws, All);
        Assert.Equal(61f, Find(map, SensorId.GpuTemp)!.Value.Value);
        Assert.Equal(37f, Find(map, SensorId.GpuLoad)!.Value.Value);
        Assert.Equal(1650f, Find(map, SensorId.GpuFan)!.Value.Value);
    }

    [Fact]
    public void PsuTotalIsMeasured()
    {
        var raws = new[]
        {
            R(Hw.Psu, Kind.Power, "Total watts", 310),
            R(Hw.Cpu, Kind.Power, "CPU Package", 90),
        };
        var p = Find(SensorMap.Map(raws, All), SensorId.PowerTotal)!.Value;
        Assert.Equal(310f, p.Value);
        Assert.False(p.Estimated);
    }

    [Fact]
    public void WithoutPsuTotalIsCpuPlusGpusEstimated()
    {
        var raws = new[]
        {
            R(Hw.Cpu, Kind.Power, "CPU Cores", 40),
            R(Hw.Cpu, Kind.Power, "CPU Package", 65),
            R(Hw.GpuNvidia, Kind.Power, "GPU Package", 120, device: 2),
            R(Hw.GpuNvidia, Kind.Power, "GPU Core", 80, device: 2),
        };
        var p = Find(SensorMap.Map(raws, All), SensorId.PowerTotal)!.Value;
        Assert.Equal(185f, p.Value);
        Assert.True(p.Estimated);
    }

    [Fact]
    public void OnlyWantedIndicatorsAreReturned()
    {
        var raws = new[]
        {
            R(Hw.Cpu, Kind.Temperature, "CPU Package", 50),
            R(Hw.SuperIO, Kind.Fan, "CPU Fan", 1000),
        };
        var onlyFan = (ushort)(1 << (int)SensorId.CpuFan);
        var map = SensorMap.Map(raws, onlyFan);
        Assert.Single(map);
        Assert.Equal(SensorId.CpuFan, map[0].Id);
    }

    [Fact]
    public void NothingAvailableIsAnEmptyList()
    {
        Assert.Empty(SensorMap.Map(Array.Empty<Raw>(), All));
    }
}
