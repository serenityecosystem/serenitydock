// Wire format shared with the app. Mirrors crates/sd-sensors/src/helper.rs;
// the golden vectors in ProtocolTests are the same as the Rust ones.

using System.Buffers.Binary;

namespace SerenityDock.HwHelper;

internal static class Protocol
{
    public const string ShmName = @"Local\SerenityDock.Hw.v1";
    public const int ShmSize = 4096;

    public const uint Magic = 0x57484453; // "SDHW"
    public const ushort Version = 1;
    public const int MaxEntries = 64;
    public const int HeaderLen = 32;
    public const int EntryLen = 8;
    public const int FrameLen = HeaderLen + MaxEntries * EntryLen; // 544
    public const int SeqOffset = 8;

    public const uint FlagElevated = 1;
    public const uint FlagCpuTemp = 2;

    public const int ControlLen = 16;
    public const ushort ControlMagic = 0x4453;
    public const byte ControlConfig = 1;
    public const byte ControlBye = 2;

    /// <summary>Pipe name as NamedPipeClientStream wants it (no \\.\pipe\ prefix).</summary>
    public static string PipeName(int session) => "SerenityDock.HwHelper." + session;
}

/// <summary>Same numbering as SensorId::index() in sd-core.</summary>
internal enum SensorId : ushort
{
    CpuTemp = 0,
    CpuLoad = 1,
    CpuClock = 2,
    CpuFan = 3,
    GpuTemp = 4,
    GpuLoad = 5,
    GpuClock = 6,
    GpuFan = 7,
    RamLoad = 8,
    NetUp = 9,
    NetDown = 10,
    PowerTotal = 11,
}

internal readonly record struct Reading(SensorId Id, float Value, bool Estimated);

internal readonly record struct Control(byte Kind, uint IntervalMs, ushort Wanted)
{
    public bool IsBye => Kind == Protocol.ControlBye;

    public static Control? Decode(ReadOnlySpan<byte> b)
    {
        if (b.Length < Protocol.ControlLen) return null;
        if (BinaryPrimitives.ReadUInt16LittleEndian(b) != Protocol.ControlMagic) return null;
        if (b[3] != Protocol.Version) return null;
        return b[2] switch
        {
            Protocol.ControlConfig => new Control(
                Protocol.ControlConfig,
                BinaryPrimitives.ReadUInt32LittleEndian(b[4..]),
                (ushort)(BinaryPrimitives.ReadUInt32LittleEndian(b[8..]) & 0xFFFF)),
            Protocol.ControlBye => new Control(Protocol.ControlBye, 0, 0),
            _ => null,
        };
    }

    public static bool Wants(ushort mask, SensorId id) => (mask & (1 << (int)id)) != 0;
}

internal static class FrameEncoder
{
    /// <summary>
    /// Write everything except the sequence counter (bytes 8..12), which the
    /// seqlock owns. Readings beyond 64 are dropped; non-finite values are
    /// skipped so the app never sees NaN.
    /// </summary>
    public static void Encode(Span<byte> frame, uint pid, ulong heartbeatMs, uint flags, IReadOnlyList<Reading> readings)
    {
        if (frame.Length < Protocol.FrameLen) throw new ArgumentException("frame too small", nameof(frame));

        BinaryPrimitives.WriteUInt32LittleEndian(frame, Protocol.Magic);
        BinaryPrimitives.WriteUInt16LittleEndian(frame[4..], Protocol.Version);
        BinaryPrimitives.WriteUInt32LittleEndian(frame[12..], pid);
        BinaryPrimitives.WriteUInt64LittleEndian(frame[16..], heartbeatMs);
        BinaryPrimitives.WriteUInt32LittleEndian(frame[24..], flags);
        BinaryPrimitives.WriteUInt32LittleEndian(frame[28..], 0);

        var count = 0;
        foreach (var r in readings)
        {
            if (count == Protocol.MaxEntries) break;
            if (!float.IsFinite(r.Value)) continue;
            var e = frame.Slice(Protocol.HeaderLen + count * Protocol.EntryLen, Protocol.EntryLen);
            BinaryPrimitives.WriteUInt16LittleEndian(e, (ushort)r.Id);
            e[2] = r.Estimated ? (byte)1 : (byte)0;
            e[3] = 0;
            BinaryPrimitives.WriteSingleLittleEndian(e[4..], r.Value);
            count++;
        }
        frame.Slice(Protocol.HeaderLen + count * Protocol.EntryLen,
            (Protocol.MaxEntries - count) * Protocol.EntryLen).Clear();
        BinaryPrimitives.WriteUInt16LittleEndian(frame[6..], (ushort)count);
    }
}
