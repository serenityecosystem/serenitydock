using SerenityDock.HwHelper;
using Xunit;

namespace SerenityDock.HwHelper.Tests;

public class ProtocolTests
{
    // Same golden vectors as crates/sd-sensors/src/helper.rs.
    private const string GoldenHeaderHex = "53444857010003002a0000003412000008070605040302010300000000000000";
    private const string GoldenEntriesHex = "000000000000764203000000008093440b00010000405443";
    private const string ControlGoldenHex = "53440101e8030000f908000000000000";

    private static string Hex(ReadOnlySpan<byte> b) => Convert.ToHexString(b).ToLowerInvariant();

    [Fact]
    public void FrameMatchesTheRustGoldenVector()
    {
        var frame = new byte[Protocol.FrameLen];
        var readings = new List<Reading>
        {
            new(SensorId.CpuTemp, 61.5f, false),
            new(SensorId.CpuFan, 1180f, false),
            new(SensorId.PowerTotal, 212.25f, true),
        };
        FrameEncoder.Encode(frame, 0x1234, 0x0102030405060708UL, 3, readings);
        // The seqlock owns the counter; set it as the Rust test does.
        BitConverter.TryWriteBytes(frame.AsSpan(Protocol.SeqOffset, 4), 42u);

        Assert.Equal(GoldenHeaderHex, Hex(frame.AsSpan(0, 32)));
        Assert.Equal(GoldenEntriesHex, Hex(frame.AsSpan(32, 24)));
        Assert.All(frame.AsSpan(56).ToArray(), b => Assert.Equal((byte)0, b));
    }

    [Fact]
    public void EncoderSkipsNonFiniteAndCapsAtSixtyFour()
    {
        var frame = new byte[Protocol.FrameLen];
        var many = Enumerable.Range(0, 100).Select(_ => new Reading(SensorId.CpuTemp, 1f, false)).ToList();
        many.Insert(0, new Reading(SensorId.CpuFan, float.NaN, false));
        FrameEncoder.Encode(frame, 1, 1, 0, many);
        Assert.Equal(64, BitConverter.ToUInt16(frame, 6));
        Assert.Equal((ushort)SensorId.CpuTemp, BitConverter.ToUInt16(frame, Protocol.HeaderLen));
    }

    [Fact]
    public void EncoderLeavesTheSequenceAlone()
    {
        var frame = new byte[Protocol.FrameLen];
        BitConverter.TryWriteBytes(frame.AsSpan(Protocol.SeqOffset, 4), 7u);
        FrameEncoder.Encode(frame, 1, 1, 0, new List<Reading>());
        Assert.Equal(7u, BitConverter.ToUInt32(frame, Protocol.SeqOffset));
    }

    [Fact]
    public void ControlMatchesTheRustGoldenVector()
    {
        var bytes = Convert.FromHexString(ControlGoldenHex);
        var c = Control.Decode(bytes);
        Assert.NotNull(c);
        Assert.Equal(Protocol.ControlConfig, c!.Value.Kind);
        Assert.Equal(1000u, c.Value.IntervalMs);
        Assert.True(Control.Wants(c.Value.Wanted, SensorId.CpuTemp));
        Assert.True(Control.Wants(c.Value.Wanted, SensorId.PowerTotal));
        Assert.False(Control.Wants(c.Value.Wanted, SensorId.CpuLoad));
    }

    [Fact]
    public void ControlRejectsGarbage()
    {
        Assert.Null(Control.Decode(new byte[16]));
        Assert.Null(Control.Decode(new byte[3]));
        var bye = Convert.FromHexString("53440201000000000000000000000000");
        Assert.True(Control.Decode(bye)!.Value.IsBye);
    }
}
