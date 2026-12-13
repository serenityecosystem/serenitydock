// The writer side of the seqlock over the app's shared memory.

using System.IO.MemoryMappedFiles;
using System.Runtime.CompilerServices;

namespace SerenityDock.HwHelper;

internal sealed unsafe class SharedFrame : IDisposable
{
    private readonly MemoryMappedFile _file;
    private readonly MemoryMappedViewAccessor _view;
    private byte* _base;

    private SharedFrame(MemoryMappedFile file, MemoryMappedViewAccessor view)
    {
        _file = file;
        _view = view;
        byte* p = null;
        _view.SafeMemoryMappedViewHandle.AcquirePointer(ref p);
        _base = p + _view.PointerOffset;

        // A previous helper may have died mid-write and left the counter odd.
        ref var seq = ref Unsafe.AsRef<int>(_base + Protocol.SeqOffset);
        if ((Volatile.Read(ref seq) & 1) == 1) Interlocked.Increment(ref seq);
    }

    /// <summary>Open the section the app created. Throws if the app is not running.</summary>
    public static SharedFrame Open()
    {
        var file = MemoryMappedFile.OpenExisting(Protocol.ShmName, MemoryMappedFileRights.ReadWrite);
        try
        {
            var view = file.CreateViewAccessor(0, Protocol.ShmSize, MemoryMappedFileAccess.ReadWrite);
            return new SharedFrame(file, view);
        }
        catch
        {
            file.Dispose();
            throw;
        }
    }

    public void Write(uint pid, ulong heartbeatMs, uint flags, IReadOnlyList<Reading> readings)
    {
        if (_base == null) throw new ObjectDisposedException(nameof(SharedFrame));
        ref var seq = ref Unsafe.AsRef<int>(_base + Protocol.SeqOffset);
        // Odd: writing. Interlocked operations are full fences, so the reader
        // never sees the new payload with the old (even) counter.
        Interlocked.Increment(ref seq);
        FrameEncoder.Encode(new Span<byte>(_base, Protocol.FrameLen), pid, heartbeatMs, flags, readings);
        Interlocked.Increment(ref seq);
    }

    public void Dispose()
    {
        if (_base != null)
        {
            _view.SafeMemoryMappedViewHandle.ReleasePointer();
            _base = null;
        }
        _view.Dispose();
        _file.Dispose();
    }
}
