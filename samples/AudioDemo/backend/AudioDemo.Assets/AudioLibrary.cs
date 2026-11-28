using System;
using System.Collections.Generic;
using System.IO;

namespace AudioDemo.Assets;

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

    private static IReadOnlyList<string> SortedNames(Dictionary<string, AudioFile> files)
    {
        List<string> names = new List<string>(files.Keys);
        names.Sort(StringComparer.Ordinal);
        return names;
    }
}
