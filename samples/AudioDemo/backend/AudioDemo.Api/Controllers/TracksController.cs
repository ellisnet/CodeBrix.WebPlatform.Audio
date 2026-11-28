using System.IO;
using System.Threading;
using AudioDemo.Assets;
using CodeBrix.WebPlatform.Backend.Problems;
using CodeBrix.WebPlatform.Core.Mapping;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Net.Http.Headers;

namespace AudioDemo.Api.Controllers;

/// <summary>
/// The tracks (AudioDemo.Assets, Audio/tracks/: Ogg/Vorbis files), served from disk as audio/ogg with a strong entity
/// tag, in four ways:
///   - api/tracks/{file}: <c>[WireFile(CanSeek = true)]</c> - the file can be read in parts (the platform answers range
///     requests for it), so the frontend's audio engine streams it, seeks in it and loops it with ranged reads
///     (generated <c>track_range</c> and <c>track_stream_from</c>);
///   - api/tracks/plain/{file}: plain <c>[WireFile]</c> - streamed from its start only (generated
///     <c>plain_track_stream</c>): no seeking beyond what has arrived, no length before the end;
///   - api/tracks/slow/{file}?bytesPerSecond=n: seekable, but its downloads sent at most n bytes a second - a
///     deliberately slow server, for the underrun behaviour;
///   - api/tracks/changing/{file}: seekable, but every answer carries a new entity tag - a file that changes between
///     ranged reads, which the frontend must report.
/// Every answer is a FILE result (a physical file, or a stream over the file): never a byte array built per request.
/// </summary>
[ApiController]
[AllowAnonymous]
[Route("api/tracks")]
public sealed class TracksController : ControllerBase
{
    private static int changes;

    private readonly AudioLibrary library;

    /// <summary>Creates the controller.</summary>
    /// <param name="library">The sound files (one for the backend).</param>
    public TracksController(AudioLibrary library)
    {
        this.library = library;
    }

    /// <summary>A track by its file name (such as "music.ogg"), readable in parts.</summary>
    /// <param name="file">The file name.</param>
    /// <returns>The file from disk (audio/ogg) with its entity tag (206 for a range request), or 404 with the standard problem body.</returns>
    [HttpGet("{file}")]
    [WireFile(CanSeek = true)]
    public IActionResult Track(string file)
    {
        AudioFile track = library.GetTrack(file);
        if (track == null) return NotFoundProblem(file);
        return PhysicalFile(track.Path, track.ContentType, null, new EntityTagHeaderValue(track.ETag));
    }

    /// <summary>A track by its file name, streamed from its start only (no range answers).</summary>
    /// <param name="file">The file name.</param>
    /// <returns>The whole file from disk (audio/ogg) with its entity tag, or 404 with the standard problem body.</returns>
    [HttpGet("plain/{file}")]
    [WireFile]
    public IActionResult PlainTrack(string file)
    {
        AudioFile track = library.GetTrack(file);
        if (track == null) return NotFoundProblem(file);
        return PhysicalFile(track.Path, track.ContentType, null, new EntityTagHeaderValue(track.ETag));
    }

    /// <summary>
    /// A track by its file name, readable in parts, whose DOWNLOADS are sent slowly: at most <paramref name="bytesPerSecond"/>
    /// bytes a second for the whole file or a part to its end ("bytes=n-"), while the short parts a seek reads
    /// ("bytes=a-b", "bytes=-n") come at once - a server that is slow to stream.
    /// </summary>
    /// <param name="file">The file name.</param>
    /// <param name="bytesPerSecond">The most bytes sent per second (at least 1000).</param>
    /// <returns>The file (audio/ogg) with its entity tag, or 404 with the standard problem body.</returns>
    [HttpGet("slow/{file}")]
    [WireFile(CanSeek = true)]
    public IActionResult SlowTrack(string file, [FromQuery] int bytesPerSecond)
    {
        AudioFile track = library.GetTrack(file);
        if (track == null) return NotFoundProblem(file);
        string range = Request.Headers.Range.ToString();
        bool download = range.Length == 0 || range.EndsWith('-');
        if (!download) return PhysicalFile(track.Path, track.ContentType, null, new EntityTagHeaderValue(track.ETag));
        Stream stream = new ThrottledStream(System.IO.File.OpenRead(track.Path), System.Math.Max(1000, bytesPerSecond));
        return File(stream, track.ContentType, null, new EntityTagHeaderValue(track.ETag));
    }

    /// <summary>A track by its file name, readable in parts, whose entity tag is different in every answer (as if the file changed between requests).</summary>
    /// <param name="file">The file name.</param>
    /// <returns>The file from disk (audio/ogg) with a new entity tag each time, or 404 with the standard problem body.</returns>
    [HttpGet("changing/{file}")]
    [WireFile(CanSeek = true)]
    public IActionResult ChangingTrack(string file)
    {
        AudioFile track = library.GetTrack(file);
        if (track == null) return NotFoundProblem(file);
        int change = Interlocked.Increment(ref changes);
        return PhysicalFile(track.Path, track.ContentType, null, new EntityTagHeaderValue("\"changing-" + change + "\""));
    }

    private IActionResult NotFoundProblem(string file)
        => new ApiProblemResult(ApiProblems.NotFound("There is no track named '" + file + "'. The tracks are: " + string.Join(", ", library.TrackNames) + "."));
}
