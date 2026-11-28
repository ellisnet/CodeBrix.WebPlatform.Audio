using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;

namespace AudioDemo.Api.Controllers;

/// <summary>
/// A read-only, seekable stream over another one that delivers at most a given number of bytes a second (pieces of a
/// twentieth of that, each after a 50 ms wait): a deliberately slow server for the underrun behaviour. Seeking (which
/// the platform's range answers do) is passed through.
/// </summary>
public sealed class ThrottledStream : Stream
{
    private readonly Stream inner;
    private readonly int piece;

    /// <summary>Wraps a stream.</summary>
    /// <param name="inner">The stream to read from (it is disposed with this one).</param>
    /// <param name="bytesPerSecond">The most bytes a second.</param>
    /// <exception cref="ArgumentNullException"><paramref name="inner"/> is null.</exception>
    public ThrottledStream(Stream inner, int bytesPerSecond)
    {
        ArgumentNullException.ThrowIfNull(inner);
        this.inner = inner;
        piece = Math.Max(1, bytesPerSecond / 20);
    }

    /// <inheritdoc/>
    public override bool CanRead => true;

    /// <inheritdoc/>
    public override bool CanSeek => inner.CanSeek;

    /// <inheritdoc/>
    public override bool CanWrite => false;

    /// <inheritdoc/>
    public override long Length => inner.Length;

    /// <inheritdoc/>
    public override long Position { get => inner.Position; set => inner.Position = value; }

    /// <inheritdoc/>
    public override void Flush()
    {
    }

    /// <inheritdoc/>
    public override int Read(byte[] buffer, int offset, int count)
    {
        Thread.Sleep(50);
        return inner.Read(buffer, offset, Math.Min(count, piece));
    }

    /// <inheritdoc/>
    public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken cancellationToken = default)
    {
        await Task.Delay(50, cancellationToken);
        return await inner.ReadAsync(buffer[..Math.Min(buffer.Length, piece)], cancellationToken);
    }

    /// <inheritdoc/>
    public override Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken)
        => ReadAsync(buffer.AsMemory(offset, count), cancellationToken).AsTask();

    /// <inheritdoc/>
    public override long Seek(long offset, SeekOrigin origin) => inner.Seek(offset, origin);

    /// <inheritdoc/>
    public override void SetLength(long value) => throw new NotSupportedException();

    /// <inheritdoc/>
    public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();

    /// <inheritdoc/>
    protected override void Dispose(bool disposing)
    {
        if (disposing) inner.Dispose();
        base.Dispose(disposing);
    }
}
