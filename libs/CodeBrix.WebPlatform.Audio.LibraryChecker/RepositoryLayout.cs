using System;
using System.Collections.Generic;
using System.IO;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker;

/// <summary>
/// The folders and files of the CodeBrix.WebPlatform.Audio repository that the maintainer tool
/// checks, all derived from the repository root (the folder that holds
/// CodeBrix.WebPlatform.Audio.slnx and the licence allowlist): the crates the Audio package
/// carries, their crate set and lock file, the first-party crate, the notices, the licence
/// allowlist, the project files and the documents. Nothing under <c>samples/</c> is checked.
/// </summary>
public sealed class RepositoryLayout
{
    /// <summary>The file, relative to the repository root, that marks it (with the solution).</summary>
    public const string MarkerFile = "tools/licensing/license-allowlist.json";

    /// <summary>The solution file at the repository root.</summary>
    public const string SolutionFile = "CodeBrix.WebPlatform.Audio.slnx";

    /// <summary>The packable library projects, relative to the repository root.</summary>
    public static readonly IReadOnlyList<string> PackageProjectFiles = new[]
    {
        "src/CodeBrix.WebPlatform.Audio/CodeBrix.WebPlatform.Audio.csproj",
    };

    /// <summary>
    /// Creates a layout for a known root folder.
    /// </summary>
    /// <param name="root">The repository root.</param>
    public RepositoryLayout(string root)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(root);
        Root = Path.GetFullPath(root);
    }

    /// <summary>The repository root.</summary>
    public string Root { get; }

    /// <summary>The folder of the Audio library's Rust material.</summary>
    public string AudioRust => Combine("src/CodeBrix.WebPlatform.Audio/Rust");

    /// <summary>The manifest folder that names the crate set (what <c>cargo vendor</c> takes).</summary>
    public string CrateSet => Path.Combine(AudioRust, "audio-crates");

    /// <summary>The manifest of the crate set.</summary>
    public string CrateSetManifest => Path.Combine(CrateSet, "Cargo.toml");

    /// <summary>The lock file of the crate set.</summary>
    public string CrateSetLock => Path.Combine(CrateSet, "Cargo.lock");

    /// <summary>
    /// The first-party crate of this repository (codebrix-audio): carried in the same archive as
    /// the vendored crates, in vendored form, but ours - not third-party.
    /// </summary>
    public string FirstPartyCrate => Path.Combine(AudioRust, "codebrix-audio");

    /// <summary>The manifest of the first-party crate.</summary>
    public string FirstPartyManifest => Path.Combine(FirstPartyCrate, "Cargo.toml");

    /// <summary>The Audio library's project file.</summary>
    public string AudioProjectFile => Combine(PackageProjectFiles[0]);

    /// <summary>The vendored crates, which the Audio package carries as one archive.</summary>
    public string Vendor => Path.Combine(AudioRust, "vendor");

    /// <summary>The vendored crates, relative to the repository root, with forward slashes.</summary>
    public string VendorRelative => Relative(Vendor);

    /// <summary>The upgrade notes of the vendored crates.</summary>
    public string Vendoring => Path.Combine(AudioRust, "vendoring");

    /// <summary>The upgrade notes of the crate set, which the messages point at.</summary>
    public string UpgradeNotes => Path.Combine(Vendoring, "lewton-ogg", "UPGRADE-README.txt");

    /// <summary>The folder of the crates' notices: the hand-written header and the generated file.</summary>
    public string NoticesFolder => Path.Combine(AudioRust, "notices");

    /// <summary>The hand-written opening of the crates' notices.</summary>
    public string NoticesHeaderFile => Path.Combine(NoticesFolder, "notices-header-AudioCrates.txt");

    /// <summary>The generated notices of the vendored crates, packed into the Audio package.</summary>
    public string NoticesFile => Path.Combine(NoticesFolder, "THIRD-PARTY-NOTICES-AudioCrates.txt");

    /// <summary>The root notices file, packed into the package and written by hand.</summary>
    public string RootNoticesFile => Combine("THIRD-PARTY-NOTICES.txt");

    /// <summary>The map of the repository's documents.</summary>
    public string ReadmeIndexFile => Combine("README-INDEX.txt");

    /// <summary>The licence policy folder.</summary>
    public string Licensing => Combine("tools/licensing");

    /// <summary>The licence allowlist that only the repository owner edits.</summary>
    public string AllowlistFile => Combine(MarkerFile);

    /// <summary>The sample applications, which this tool does not check.</summary>
    public string Samples => Combine("samples");

    /// <summary>
    /// True when a folder is the repository root.
    /// </summary>
    /// <param name="directory">The folder.</param>
    public static bool IsRoot(string directory)
        => !string.IsNullOrWhiteSpace(directory)
            && File.Exists(Path.Combine(directory, SolutionFile))
            && File.Exists(Path.Combine(directory, MarkerFile.Replace('/', Path.DirectorySeparatorChar)));

    /// <summary>
    /// Finds the repository root by walking up from <paramref name="start"/>.
    /// </summary>
    /// <param name="start">Where to start; a file path is reduced to its folder.</param>
    /// <returns>The layout, or <c>null</c> when no repository root was found.</returns>
    public static RepositoryLayout Find(string start)
    {
        if (string.IsNullOrWhiteSpace(start))
        {
            return null;
        }

        for (var directory = new DirectoryInfo(Path.GetFullPath(start)); directory != null; directory = directory.Parent)
        {
            if (IsRoot(directory.FullName))
            {
                return new RepositoryLayout(directory.FullName);
            }
        }

        return null;
    }

    /// <summary>A path below the root, relative to it with forward slashes.</summary>
    /// <param name="path">A full path.</param>
    public string Relative(string path) => Path.GetRelativePath(Root, path).Replace('\\', '/');

    /// <summary>A path below the root, from a path relative to it with forward slashes.</summary>
    /// <param name="relative">The relative path.</param>
    public string Combine(string relative) => Path.Combine(Root, relative.Replace('/', Path.DirectorySeparatorChar));
}
