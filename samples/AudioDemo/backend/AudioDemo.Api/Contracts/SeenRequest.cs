using CodeBrix.WebPlatform.Core.Mapping;

namespace AudioDemo.Api.Contracts;

/// <summary>A request for a track, as the backend saw it (RequestLog).</summary>
public sealed class SeenRequest
{
    /// <summary>Its number in the log (0 for the first request since the backend started).</summary>
    [WireRequired]
    public int Index { get; set; }

    /// <summary>The path (for example "/api/tracks/music.ogg").</summary>
    [WireRequired]
    public string Path { get; set; }

    /// <summary>The Range header ("" when there was none).</summary>
    [WireRequired]
    public string Range { get; set; }
}
