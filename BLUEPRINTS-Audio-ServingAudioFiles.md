# CodeBrix.WebPlatform.Audio Blueprints: Serving audio files from the backend

These recipes cover the backend half of an application with sound, which knows
nothing about sound: it serves files from disk with a content type and an
ETag. The sound files live in a small class library whose project copies them
beside every project that references it, so the backend and the tests find the
same files by file name, and adding a sound is adding its file. Each file gets
a strong ETag computed once from its bytes, and every file is the sample's own
work, made with ffmpeg's expression generator and written down beside it.

The actions that serve long tracks are marked so the frontend can read them in
parts: the platform answers the ranged requests, and the generated client gets
functions for a range, for a download from an offset and for the body in
pieces as it arrives. One action sends its downloads deliberately slowly, to
see what a stream does when the network falls behind. A last recipe shows the
small JSON action beside the files, returning its model directly with one
required query value.

Reach for this file when you write the backend actions that hand sound (or any
large file) to a frontend, when you decide where such files live and how they
are named, or when you need a slow server to test against.

This file is one of the CodeBrix.WebPlatform.Audio blueprints. The [index](BLUEPRINTS-Index.md)
lists every recipe across all of the blueprint files and explains the
conventions the code blocks follow.

## Recipes in this file

- [Keep the sound files in a library copied beside the backend, found by file name](#keep-the-sound-files-in-a-library-copied-beside-the-backend-found-by-file-name)
- [Give every served file a strong ETag computed once from its bytes](#give-every-served-file-a-strong-etag-computed-once-from-its-bytes)
- [Make the sample's own sound files and document how each was made](#make-the-samples-own-sound-files-and-document-how-each-was-made)
- [Let the frontend read parts of a file with WireFile CanSeek](#let-the-frontend-read-parts-of-a-file-with-wirefile-canseek)
- [Read a file in pieces as it arrives](#read-a-file-in-pieces-as-it-arrives)
- [Simulate a slow server for underrun testing](#simulate-a-slow-server-for-underrun-testing)
- [Return the model itself and take a required query value](#return-the-model-itself-and-take-a-required-query-value)

## Related blueprints

- [BLUEPRINTS-Audio-StreamingLongTracks.md](BLUEPRINTS-Audio-StreamingLongTracks.md) - the frontend's stream that reads these actions in parts
- [BLUEPRINTS-Audio-LoadingAndPlayingSounds.md](BLUEPRINTS-Audio-LoadingAndPlayingSounds.md) - the short sounds the frontend loads whole
- [BLUEPRINTS-Audio-TestingAudioInThePage.md](BLUEPRINTS-Audio-TestingAudioInThePage.md) - the .NET tests of the sound-file library and the self-test's request counts
- [BLUEPRINTS-ApplicationAndBuild.md](BLUEPRINTS-ApplicationAndBuild.md) - the backend's start-up and the solution these projects sit in

---

## Keeping the sound files beside the backend

### Keep the sound files in a library copied beside the backend, found by file name

**Also seen in.** `CodeBrix.WebPlatform.WebGpu/samples/GraphicsDemo/backend/GraphicsDemo.Assets` (embedded resources instead of files on disk).

**When you want this.** The backend must serve sound files FROM DISK (a physical
file answer, so ranged reads are cheap), and tests must load the same files
without a web host. Adding a sound should be adding a file, with no code to change.

**The shape.** A class library whose project copies `Audio/**` into the output and
publish folder of every project that references it. `AudioLibrary` finds every
file of a known kind in `Audio/effects/` and `Audio/tracks/` beside the assembly,
by lower-case file name, with its content type from the extension; a missing
folder throws with what to do. The backend registers it as a singleton.

**Code.**

```xml
<!-- From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/AudioDemo.Assets.csproj -->
  <ItemGroup>
    <!--
      The sample's sound files (made for the sample with ffmpeg; Audio/AUDIO-FILES.txt says how), copied as they are
      into the output folder of every project that references this one (the backend, the tests) and into a published
      backend, below Audio/. AudioLibrary finds them there, and the backend serves them as FILES from disk (a physical
      file answer, never a byte array built per request). Audio/effects/ holds the short sounds the frontend loads
      whole, Audio/tracks/ the Ogg/Vorbis files it streams.
    -->
    <None Include="Audio\**\*" CopyToOutputDirectory="PreserveNewest" CopyToPublishDirectory="PreserveNewest" />
  </ItemGroup>
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/AudioLibrary.cs
/// <summary>
/// The sample's sound files: every file of a known kind below the Audio/ folder beside this assembly (copied there by
/// the project), in two sets - the short sounds (Audio/effects/: FLAC, WAV, MP3) and the tracks (Audio/tracks/:
/// Ogg/Vorbis). A file is known by its FILE NAME in lower case; adding a sound is adding its file (and its line in
/// Audio/AUDIO-FILES.txt), with no code to change. Found once, when the library is made; the bytes stay on disk. The
/// library only knows files and their content types: what is in them is the frontend's business. Every member is safe
/// to call from several threads at once.
/// </summary>
public sealed class AudioLibrary
{
    /// <summary>The content type of an Ogg file (Ogg/Vorbis). Not application/octet-stream: that type is compressed.</summary>
    public const string OggContentType = "audio/ogg";

    /// <summary>The content type of a FLAC file.</summary>
    public const string FlacContentType = "audio/flac";

    /// <summary>The content type of a WAV file.</summary>
    public const string WavContentType = "audio/wav";

    /// <summary>The content type of an MP3 file.</summary>
    public const string Mp3ContentType = "audio/mpeg";

    /// <summary>The folder of the short sounds, below the audio folder.</summary>
    public const string EffectsFolderName = "effects";

    /// <summary>The folder of the tracks, below the audio folder.</summary>
    public const string TracksFolderName = "tracks";

    private readonly Dictionary<string, AudioFile> effects;
    private readonly Dictionary<string, AudioFile> tracks;

    /// <summary>Finds the files in the Audio/ folder beside this assembly.</summary>
    /// <exception cref="DirectoryNotFoundException">The folder is missing.</exception>
    public AudioLibrary()
        : this(Path.Combine(AppContext.BaseDirectory, "Audio"))
    {
    }

    /// <summary>Finds the files in an audio folder (with effects/ and tracks/ below it).</summary>
    /// <param name="audioFolder">The folder.</param>
    /// <exception cref="ArgumentNullException"><paramref name="audioFolder"/> is null.</exception>
    /// <exception cref="DirectoryNotFoundException">The folder, or one of its two sub-folders, is missing.</exception>
    public AudioLibrary(string audioFolder)
    {
        ArgumentNullException.ThrowIfNull(audioFolder);
        effects = Find(Path.Combine(audioFolder, EffectsFolderName));
        tracks = Find(Path.Combine(audioFolder, TracksFolderName));
        EffectNames = SortedNames(effects);
        TrackNames = SortedNames(tracks);
    }

    /// <summary>The names of the short sounds, in ordinal order.</summary>
    public IReadOnlyList<string> EffectNames { get; }

    /// <summary>The names of the tracks, in ordinal order.</summary>
    public IReadOnlyList<string> TrackNames { get; }

    /// <summary>A short sound by its name (any case); null when there is none.</summary>
    /// <param name="name">The file name, such as "kick.flac".</param>
    /// <returns>The file, or null.</returns>
    public AudioFile GetEffect(string name) => Get(effects, name);

    /// <summary>A track by its name (any case); null when there is none.</summary>
    /// <param name="name">The file name, such as "music.ogg".</param>
    /// <returns>The file, or null.</returns>
    public AudioFile GetTrack(string name) => Get(tracks, name);
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/AudioLibrary.cs
    /// <summary>The content type of a sound file by its extension; null for a file of another kind.</summary>
    /// <param name="path">The file's name or path.</param>
    /// <returns>The content type, or null.</returns>
    public static string ContentTypeOf(string path)
    {
        ArgumentNullException.ThrowIfNull(path);
        return Path.GetExtension(path).ToLowerInvariant() switch
        {
            ".ogg" => OggContentType,
            ".flac" => FlacContentType,
            ".wav" => WavContentType,
            ".mp3" => Mp3ContentType,
            _ => null,
        };
    }

    private static AudioFile Get(Dictionary<string, AudioFile> files, string name)
    {
        if (name == null) return null;
        return files.TryGetValue(name.ToLowerInvariant(), out AudioFile file) ? file : null;
    }

    private static Dictionary<string, AudioFile> Find(string folder)
    {
        if (!Directory.Exists(folder))
        {
            throw new DirectoryNotFoundException("The sound folder '" + folder + "' is missing. The AudioDemo.Assets project copies Audio/ into the output folder of every project that references it.");
        }

        Dictionary<string, AudioFile> files = new Dictionary<string, AudioFile>(StringComparer.Ordinal);
        foreach (string path in Directory.GetFiles(folder))
        {
            string contentType = ContentTypeOf(path);
            if (contentType == null) continue;
            string name = Path.GetFileName(path).ToLowerInvariant();
            files[name] = new AudioFile(name, path, contentType);
        }

        return files;
    }
```

The backend project references it (and turns the SDK's static web assets off, so
a development or test host serves exactly the built frontend folder):

```xml
<!-- Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/AudioDemo.Api.csproj -->
<Project Sdk="Microsoft.NET.Sdk.Web">

  <PropertyGroup>
    <Nullable>disable</Nullable>
    <ImplicitUsings>disable</ImplicitUsings>
    <!-- ... -->
    <StaticWebAssetsEnabled>false</StaticWebAssetsEnabled>
    <!-- ... -->
  </PropertyGroup>

  <PropertyGroup>
    <WebPlatformPackageVersion>...</WebPlatformPackageVersion>
  </PropertyGroup>

  <ItemGroup>
    <!-- The platform's backend library; it brings CodeBrix.WebPlatform.Core with it. -->
    <PackageReference Include="CodeBrix.WebPlatform.Backend..." Version="$(WebPlatformPackageVersion)" />
  </ItemGroup>

  <ItemGroup>
    <!-- The sample's sound files (AudioDemo.Assets): copied beside this backend, served from disk. -->
    <ProjectReference Include="..\AudioDemo.Assets\AudioDemo.Assets.csproj" />
  </ItemGroup>

</Project>
```

**Watch for.** Names are compared in lower case and only within their set, so
`../tracks/music.ogg` asked of the effects set is simply not found (the tests check
it).

**See also.** "Test the sound-file library with xUnit v3 and SilverAssertions"
in BLUEPRINTS-Audio-TestingAudioInThePage.md for the tests of this library.

### Give every served file a strong ETag computed once from its bytes

**When you want this.** HTTP caching, and the stream's check that a file did not
change between two ranged reads, need an ETag that changes exactly when the bytes
do.

**The shape.** When the library is made, each file's SHA-256 is computed once and
quoted as lower-case hex; the bytes are not kept.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/AudioFile.cs
/// <summary>
/// One sound file the backend serves as it is, from disk: its name, where it is, its content type, its size and a
/// strong entity tag for HTTP caching and for the frontend's check that a file did not change between two ranged
/// reads. The bytes are not kept: they are read from the file for every answer.
/// </summary>
public sealed class AudioFile
{
    /// <summary>Describes a file on disk (its entity tag is computed from its bytes once, here).</summary>
    /// <param name="name">The file's name: its file name in lower case (for example "music.ogg").</param>
    /// <param name="path">The full path of the file.</param>
    /// <param name="contentType">The file's content type (for example "audio/ogg").</param>
    /// <exception cref="ArgumentNullException">An argument is null.</exception>
    public AudioFile(string name, string path, string contentType)
    {
        ArgumentNullException.ThrowIfNull(name);
        ArgumentNullException.ThrowIfNull(path);
        ArgumentNullException.ThrowIfNull(contentType);
        Name = name;
        Path = path;
        ContentType = contentType;
        using FileStream stream = File.OpenRead(path);
        Length = stream.Length;
        ETag = "\"" + Convert.ToHexStringLower(SHA256.HashData(stream)) + "\"";
    }

    /// <summary>The file's name (its file name in lower case).</summary>
    public string Name { get; }

    /// <summary>The full path of the file on disk.</summary>
    public string Path { get; }

    /// <summary>The file's content type.</summary>
    public string ContentType { get; }

    /// <summary>The file's size in bytes.</summary>
    public long Length { get; }

    /// <summary>A strong entity tag (the quoted lower-case hex SHA-256 of the bytes), for an HTTP ETag header.</summary>
    public string ETag { get; }
}
```

### Make the sample's own sound files and document how each was made

**When you want this.** Test and demo sounds with no licence question: generate
them with ffmpeg's expression generator and keep the exact command of each beside
the files, with what the file is for.

**The shape.** `AUDIO-FILES.txt` in the sound folder (also a Solution Item) lists
each file's purpose, then its command; derived files (a cut of another) come after
their source. The file's header says every sound was made for the sample with the
expression generator (no recording, no sample library, nothing downloaded), so the
files are the sample's own work under the repository's licence and need no notice.

**Code.**

```text
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt
effects/ - short sounds, mono, 48 kHz, loaded whole by the frontend:
  tick.flac, tock.flac   metronome beats (1 kHz and 2 kHz, a few tens of milliseconds)
  kick.flac, snare.flac  drum-like sounds (a falling sine; noise and a low tone)
  chime.flac             a bell-like tone with harmonics, 1.6 s
  step.flac              a footstep-like thud (for positional sound)
  buzz.flac              eight harmonics of 110 Hz, 2 s, with a 20 ms fade at each end (for the
                         filter sweep and distortion: NOT for looping whole - the fades make a hole
                         of about 40 ms at every wrap)
  buzz-seamless.flac     the same eight harmonics of 110 Hz, exactly 2 s and NO fades, made for
                         looping whole: 2 s is a whole number of cycles of every harmonic (220 of
                         110 Hz), so the sample after the last is the first again and the loop
                         joins exactly (the circling sound of the positional page)
  beep.flac, beep.wav, beep.mp3
                         the same 660 Hz beep in the three formats the browser decodes

tracks/ - Ogg/Vorbis files, streamed by the frontend:
  music.ogg              2 minutes, 44.1 kHz stereo, 120 beats a minute: intro 00:00-00:10 (a
                         pad), section A 00:10-00:40 (kick, hat, bass on A), section B 00:40-01:10
                         (kick, snare, bass on F), section C 01:10-01:40 (kick, a bell arpeggio,
                         bass on C), outro 01:40-02:00; a high "ding" starts each section
  ambient.ogg            a 16 s pad, 48 kHz stereo, seamless as a loop
  tone500-48k.ogg        a steady 500 Hz tone, 48 kHz mono, 150 s (joins, drift, rate)
  tone441-44k.ogg        a steady 441 Hz tone, 44.1 kHz mono, 40 s (joins through the resampler)
  loop500-48k.ogg        500 Hz, exactly 4 s (whole periods), 48 kHz mono (seamless loops)
  clicks-48k.ogg         a tick every 0.5 s (a louder one every 10 s), 48 kHz mono, 150 s (exact
                         positions, seeks, drift): click k begins at sample 24000 * k
  clicks-2s-48k.ogg      a tick once every 2 s, 48 kHz mono, 120 s (60 clicks; 120 s is a whole
```

```text
# From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Assets/Audio/AUDIO-FILES.txt
tick.flac
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "aevalsrc=exprs='0.6*sin(2*PI*1000*t)*exp(-120*t)':s=48000:c=mono:n=1000:d=1.04,atrim=end_sample=1920" -c:a flac -sample_fmt s16 -compression_level 8 -map_metadata -1 -fflags +bitexact -flags:a +bitexact tick.flac
```

**Watch for.** The sample's rule: a new file comes with its line there; no file
from anywhere else (MAINTAINER-README, THE RULES).

## Serving files the page reads in parts

### Let the frontend read parts of a file with WireFile CanSeek

**Also seen in.** `CodeBrix.WebPlatform/samples/SoundAndPicture/backend/SoundAndPicture.Api/Controllers/TracksController.cs` (the same action); the file sources of BrixInvaders and GameEngineDemo (a file source always answers ranges).

**When you want this.** The page seeks in a long file (a music track) or reads
a large file piece by piece. For streamed tracks it is what lets the audio
engine seek, learn the length from the file's end and loop with bounded reads.

**The shape.** `[WireFile(CanSeek = true)]` makes the backend answer HTTP
range requests for the FileResult the action returns (a physical file, bytes,
or a seekable stream), and gives the frontend two more functions:
`<name>_range(.., ByteRange) -> FilePart` and
`<name>_stream_from(.., offset) -> ByteStream`. Each part carries the file's
ETag, so code that assembles a file from several requests can tell when it
changed in between. Asking a plain `[WireFile]` action for a range fails with
`range_not_supported` without downloading the file.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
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
```

An unknown name answers 404 with the platform's standard problem body, listing
the tracks there are:

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
    private IActionResult NotFoundProblem(string file)
        => new ApiProblemResult(ApiProblems.NotFound("There is no track named '" + file + "'. The tracks are: " + string.Join(", ", library.TrackNames) + "."));
```

The seekable answer can also be a stream result, here one that sends slowly:

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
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
```

The build generates five functions for the action (generated code, in
`src/generated/api.rs`):

```rust
// Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/generated/api.rs
    /// The address of `GET /api/tracks/{file}` (open to everyone), a file for the browser to fetch.
    pub fn track_url(file: &str) -> String {
        format!("/api/tracks/{}", encode(file))
    }

    /// `GET /api/tracks/{file}` (open to everyone), the file read as bytes.
    pub async fn track_bytes(file: &str) -> ApiResult<Vec<u8>> {
        client::send_bytes(Method::GET, &format!("/api/tracks/{}", encode(file)), None, Auth::Public).await
    }

    /// `GET /api/tracks/{file}` (open to everyone), the file's body in pieces as they arrive.
    pub async fn track_stream(file: &str) -> ApiResult<client::ByteStream> {
        client::send_stream(Method::GET, &format!("/api/tracks/{}", encode(file)), None, Auth::Public).await
    }

    /// `GET /api/tracks/{file}` (open to everyone), a part of the file, with where it sits and the size of the whole file.
    pub async fn track_range(file: &str, range: client::ByteRange) -> ApiResult<client::FilePart> {
        client::send_range(Method::GET, &format!("/api/tracks/{}", encode(file)), None, Auth::Public, range).await
    }

    /// `GET /api/tracks/{file}` (open to everyone), the file's body in pieces from a byte offset to its end.
    pub async fn track_stream_from(file: &str, offset: u64) -> ApiResult<client::ByteStream> {
        client::send_stream_from(Method::GET, &format!("/api/tracks/{}", encode(file)), None, Auth::Public, offset).await
    }
```

The engine's ranges map onto the client's, and each ranged answer hands over
where its bytes start, the whole size and the ETag:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
/// The crate's byte range as the platform client's (the same three shapes).
pub fn client_range(range: AudioRange) -> ByteRange {
    match range {
        AudioRange::From { start } => ByteRange::From { start },
        AudioRange::Span { start, length } => ByteRange::Span { start, length },
        AudioRange::Last { length } => ByteRange::Last { length },
    }
}
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
async fn serve_loop(stream: OggStream, source: TrackSource) {
    while let Some(requests) = stream.next_requests().await {
        for request in requests {
            match request {
                StreamRequest::FetchRange { id, range } => {
                    let range = client_range(range);
                    let answer = match &source {
                        TrackSource::Seekable(file) => tracks::track_range(file, range).await,
                        // No ranged function is generated for a plain action; asking anyway shows what happens
                        // (the server answers the whole file, which the client refuses: range_not_supported).
                        TrackSource::Plain(file) => client::send_range(Method::GET, &tracks::plain_track_url(file), None, Auth::Public, range).await,
                        TrackSource::Slow(file, rate) => tracks::slow_track_range(file, *rate, range).await,
                        TrackSource::Changing(file) => tracks::changing_track_range(file, range).await,
                    };
                    match answer {
                        Ok(part) => stream.provide_range(id, part.start, &part.bytes, part.total_size, part.etag.as_deref()),
                        Err(error) => stream.range_failed(id, &error.message()),
                    }
                }
```

**Watch for.**
- Give the result an ETag that changes with the file
  (`new EntityTagHeaderValue(...)`): `PhysicalFile(path, type)` alone sends
  Last-Modified but no ETag, and the frontend tells a changed file only by its
  ETag. AudioDemo's `ChangingTrack` answers a new tag every time to prove the
  frontend notices. The platform's client sends no If-Range, so the ETag is
  how a file that changed between reads is noticed.
- Serve a track with its real content type, `audio/ogg`, not
  `application/octet-stream` (which is compressed).
- Return a physical file, or a stream over the file - never a byte array built
  per request.
- No answer of a CanSeek action is compressed, whatever `CompressResponses`
  says.
- A range that starts at or past the end is 416 (`is_range_not_satisfiable()`).

**See also.** "Stream a long Ogg/Vorbis track: open it and answer its requests
with the generated client" and "Start or seek a stream on an exact sample with
few ranged reads" in BLUEPRINTS-Audio-StreamingLongTracks.md for what the
engine's stream does with these answers; "Read a file in pieces as it arrives" for the stream functions
alone; "Simulate a slow server for underrun testing" for the slow action in
full; the CodeBrix.WebPlatform AGENT-README, FILES WHOSE PARTS MAY BE
REQUESTED, and FILES IN PIECES AND IN PARTS under THE SHARED RUST CRATE.

### Read a file in pieces as it arrives

**Also seen in.** BrixInvaders and GameEngineDemo (the `stream` functions generated for their file sources).

**When you want this.** A long file the page can start using before it has
all arrived, and should never hold whole.

**The shape.** `<name>_stream` sends the same request as `_bytes` but returns
a `ByteStream` once the status is settled: `next().await` gives each piece as
it arrives, `etag()` is known before the first piece. A plain `[WireFile]`
action can only be read from its start this way: only `<name>_bytes`,
`<name>_stream` and `<name>_url` are generated for it, so a reader cannot seek
beyond what has arrived, learns the length only at the end, and downloads the
file again for every loop pass and every seek.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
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
```

The build generates the frontend's function for it (generated code, in
`src/generated/api.rs`):

```rust
// Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/generated/api.rs
    /// `GET /api/tracks/plain/{file}` (open to everyone), the file's body in pieces as they arrive.
    pub async fn plain_track_stream(file: &str) -> ApiResult<client::ByteStream> {
        client::send_stream(Method::GET, &format!("/api/tracks/plain/{}", encode(file)), None, Auth::Public).await
    }
```

The audio engine's request loop pumps the pieces into the decoder (the plain
source is used only from offset 0):

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
                StreamRequest::StreamFrom { id, offset } => {
                    let (stream, source) = (stream.clone(), source.clone());
                    spawn_local(async move {
                        let body = match &source {
                            TrackSource::Seekable(file) => tracks::track_stream_from(file, offset).await,
                            TrackSource::Plain(file) if offset == 0 => tracks::plain_track_stream(file).await,
                            TrackSource::Plain(file) => client::send_stream_from(Method::GET, &tracks::plain_track_url(file), None, Auth::Public, offset).await,
                            TrackSource::Slow(file, rate) => tracks::slow_track_stream_from(file, *rate, offset).await,
                            TrackSource::Changing(file) => tracks::changing_track_stream_from(file, offset).await,
                        };
                        match body {
                            // The answer's ETag first: a file replaced on the server since the stream's
                            // earlier answers is noticed (false: this download is not wanted).
                            Ok(mut body) if stream.stream_answered(id, body.etag()) => {
                                if let Err(error) = stream.pump(id, async || body.next().await).await {
                                    web::console_log(&format!("a download of {source:?} broke off: {}", error.message()));
                                }
                            }
                            Ok(_) => {}
                            Err(error) => {
                                web::console_log(&format!("a download of {source:?} failed: {}", error.message()));
                                stream.end_of_bytes(id);
                            }
                        }
                    });
                }
```

**Watch for.**
- Dropping a `ByteStream` stops the download. One kept but not read keeps a
  connection open, and over HTTP/1.1 other requests queue behind it: drop it
  and ask again later from where you stopped.
- `total_size()` is `None` for a compressed answer.

**See also.** "Stream a track from an action that cannot seek" in
BLUEPRINTS-Audio-StreamingLongTracks.md for how the audio engine's stream reads
such an action; "Let the frontend read parts of a file with WireFile CanSeek"
for the rest of this request loop.

### Simulate a slow server for underrun testing

**When you want this.** To see what a stream does when the network falls behind,
on a fast development machine.

**The shape.** A seekable action whose DOWNLOADS (no Range header, or an open
"bytes=n-" range) go through a read-only stream that delivers a twentieth of the
rate after each 50 ms wait; short ranged reads come at once (a server that is slow
to stream). Seeking is passed through, so the platform still answers ranges from
the same stream. The frontend reads it with open-ended downloads, or it would not
be slow.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/TracksController.cs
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
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/ThrottledStream.cs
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
```

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/ThrottledStream.cs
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
```

The frontend's request loop calls the generated functions with the rate:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
                        TrackSource::Slow(file, rate) => tracks::slow_track_range(file, *rate, range).await,
```

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/demo.rs
                            TrackSource::Slow(file, rate) => tracks::slow_track_stream_from(file, *rate, offset).await,
```

**See also.** "Let the frontend read parts of a file with WireFile CanSeek" for
the ranged answers this action keeps, and the whole request loop.

## A small JSON action beside the files

### Return the model itself and take a required query value

**Also seen in.** `CodeBrix.WebPlatform.Plotter/samples/PlotterDemo/backend/PlotterDemo.Api/Controllers/StationController.cs` (`History`, `[FromQuery] int count`).

**When you want this.** A small read endpoint with one number that the page
must always send.

**The shape.** The action returns `List<SeenRequest>` directly: the return
type declares the 200 answer. Its parameter is a single value with no
attribute, so it travels in the query string, and because `int` is not
nullable and has no default it is required: the generated function takes
`since: i32` and uses `QueryString::push`, not `push_opt`.

**Code.**

```csharp
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/backend/AudioDemo.Api/Controllers/RequestsController.cs
/// <summary>The log of the track requests (RequestLog), for the frontend's self-test.</summary>
[ApiController]
[AllowAnonymous]
[Route("api/requests")]
public sealed class RequestsController : ControllerBase
{
    private readonly RequestLog log;

    /// <summary>Creates the controller.</summary>
    /// <param name="log">The request log (one for the backend).</param>
    public RequestsController(RequestLog log)
    {
        this.log = log;
    }

    /// <summary>The track requests from number <paramref name="since"/> on, in order.</summary>
    /// <param name="since">The number of the first request wanted (0 for all).</param>
    /// <returns>The requests.</returns>
    [HttpGet]
    public List<SeenRequest> Requests([FromQuery] int since) => log.Since(since);
```

The build generates the frontend's module for the controller (generated code,
in `src/generated/api.rs`):

```rust
// Adapted from CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/generated/api.rs
/// `AudioDemo.Api.Controllers.RequestsController`
pub mod requests {
    use super::*;

    /// `GET /api/requests` (open to everyone).
    pub async fn requests(since: i32) -> ApiResult<Vec<SeenRequest>> {
        let query_string = QueryString::new().push("since", since).build();
        client::send_json(Method::GET, &format!("/api/requests{}", query_string), None, Auth::Public).await
    }
}
```

The self-test asks for the log length and for everything since a number:

```rust
// From CodeBrix.WebPlatform.Audio/samples/AudioDemo/frontend/src/selftest/checks_streams.rs
/// The backend's request log length now.
pub async fn requests_now() -> i32 {
    requests::requests(0).await.map(|r| r.len() as i32).unwrap_or(0)
}
```

**Watch for.** The generated client always sends a required value; the
backend still owns its range. PlotterDemo checks its required `count` itself
and answers `ApiProblems.Validation("count", ...)` when it is out of range.

**See also.** "Count the backend requests a page makes, from the page" in
BLUEPRINTS-Audio-TestingAudioInThePage.md for the log behind this action and
how the self-test uses it.
