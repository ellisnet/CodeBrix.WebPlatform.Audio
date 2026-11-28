using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Xml;
using System.Xml.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Platform;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;

/// <summary>
/// THE FAMILY RULE: the Audio package depends on the platform only. Neither it nor its crate names
/// another member of the CodeBrix.WebPlatform family - no package, no project, no crate - so that
/// an application can take this package alone or beside any other member. Checked without naming
/// any member: every project file outside <c>samples/</c> references, of the
/// <c>CodeBrix.WebPlatform.*</c> packages, only the platform's own (Core, Backend, BackendMapper,
/// FrontendBuilder and its host-tools packages) and this repository's, the library project only
/// Core; every project reference stays inside the repository; the first-party crate names, of the
/// <c>codebrix-*</c> crates, only the platform's browser-free types crate (never the platform's main
/// crate, never another family crate); the crate set names none; and the vendor folder holds none.
/// </summary>
public static class FamilyCheck
{
    /// <summary>The check's name.</summary>
    public const string Name = "Family: the package and its crate name no other member of the CodeBrix.WebPlatform family, only the platform";

    /// <summary>The prefix of the family's package ids.</summary>
    public const string FamilyPackagePrefix = "CodeBrix.WebPlatform.";

    /// <summary>The prefix of the family's crate names.</summary>
    public const string FamilyCratePrefix = "codebrix-";

    /// <summary>The platform's own packages (by id without the licence suffix), which any project may reference.</summary>
    public static readonly IReadOnlyList<string> PlatformPackages = new[]
    {
        "CodeBrix.WebPlatform.Core", "CodeBrix.WebPlatform.Backend", "CodeBrix.WebPlatform.BackendMapper", "CodeBrix.WebPlatform.FrontendBuilder",
    };

    /// <summary>This repository's own package (by id without the licence suffix), and the names of its projects.</summary>
    public const string OwnPrefix = "CodeBrix.WebPlatform.Audio";

    private static readonly HashSet<string> BuildOutputDirectoryNames = new(StringComparer.OrdinalIgnoreCase) { "bin", "obj", "target", "artifacts", "TestResults", ".git", ".vs", ".idea", "vendor" };

    /// <summary>
    /// Runs the check on the repository.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    public static CheckResult Run(RepositoryLayout layout)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var problems = new List<string>();
        var projects = 0;
        foreach (var project in ProjectFiles(layout.Root, layout.Samples))
        {
            projects++;
            problems.AddRange(CheckProject(layout, project));
        }

        if (File.Exists(layout.FirstPartyManifest))
        {
            problems.AddRange(CheckCrateManifest(File.ReadAllText(layout.FirstPartyManifest), layout.Relative(layout.FirstPartyManifest), new[] { PlatformRelease.TypesCrateName }));
        }

        if (File.Exists(layout.CrateSetManifest))
        {
            problems.AddRange(CheckCrateManifest(File.ReadAllText(layout.CrateSetManifest), layout.Relative(layout.CrateSetManifest), Array.Empty<string>()));
        }

        if (Directory.Exists(layout.Vendor))
        {
            foreach (var crate in CrateSnapshot.FromDirectory(layout.Vendor).Crates.Where(c => c.Name.StartsWith(FamilyCratePrefix, StringComparison.Ordinal)))
            {
                problems.Add($"{layout.VendorRelative}/{crate.Folder}: a crate of the CodeBrix.WebPlatform family is vendored; the platform's crates reach a frontend through its patch table and another member's crates through its own package - remove it");
            }
        }

        return new CheckResult(Name, problems, new[] { $"{projects} project files, the first-party crate, the crate set and the vendor folder read" });
    }

    /// <summary>
    /// Checks a crate manifest's dependencies: of the <c>codebrix-*</c> crates it may name only those
    /// in <paramref name="allowed"/>.
    /// </summary>
    /// <param name="manifestText">The Cargo.toml.</param>
    /// <param name="manifestShown">Its path as the messages show it.</param>
    /// <param name="allowed">The family crates it may name (the platform's types crate, for the first-party crate).</param>
    public static IEnumerable<string> CheckCrateManifest(string manifestText, string manifestShown, IReadOnlyCollection<string> allowed)
    {
        ArgumentNullException.ThrowIfNull(manifestText);
        ArgumentNullException.ThrowIfNull(allowed);
        foreach (var dependency in CargoManifest.Parse(manifestText).Dependencies)
        {
            if (dependency.Name.StartsWith(FamilyCratePrefix, StringComparison.Ordinal) && !allowed.Contains(dependency.Name))
            {
                yield return allowed.Count == 0
                    ? $"{manifestShown}: [{dependency.Section}] {dependency.Name} - the crate set names no crate of the CodeBrix.WebPlatform family"
                    : $"{manifestShown}: [{dependency.Section}] {dependency.Name} - of the CodeBrix.WebPlatform family's crates the first-party crate names only {string.Join(", ", allowed)} (the platform's browser-free crate), never the platform's main crate or another member's crate";
            }
        }
    }

    /// <summary>
    /// Checks one project file's package and project references.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="projectFile">The project file.</param>
    public static IEnumerable<string> CheckProject(RepositoryLayout layout, string projectFile)
    {
        ArgumentNullException.ThrowIfNull(layout);
        ArgumentNullException.ThrowIfNull(projectFile);
        var shown = layout.Relative(projectFile);
        XDocument document;
        try
        {
            document = XDocument.Load(projectFile);
        }
        catch (XmlException exception)
        {
            return new[] { $"{shown} is not a readable project file: {exception.Message}" };
        }

        var problems = new List<string>();
        var isLibrary = RepositoryLayout.PackageProjectFiles.Any(p => string.Equals(layout.Combine(p), Path.GetFullPath(projectFile), StringComparison.Ordinal));
        foreach (var reference in document.Descendants().Where(e => e.Name.LocalName == "PackageReference"))
        {
            var id = (string)reference.Attribute("Include") ?? (string)reference.Attribute("Update") ?? string.Empty;
            if (!id.StartsWith(FamilyPackagePrefix, StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }

            var bare = id.EndsWith(".ApacheLicenseForever", StringComparison.OrdinalIgnoreCase) ? id.Substring(0, id.Length - ".ApacheLicenseForever".Length) : id;
            var platform = PlatformPackages.Any(p => string.Equals(bare, p, StringComparison.OrdinalIgnoreCase))
                || bare.StartsWith("CodeBrix.WebPlatform.FrontendBuilder.", StringComparison.OrdinalIgnoreCase);
            var own = bare.Equals(OwnPrefix, StringComparison.OrdinalIgnoreCase) || bare.StartsWith(OwnPrefix + ".", StringComparison.OrdinalIgnoreCase);
            if (!platform && !own)
            {
                problems.Add($"{shown} references the package {id}, another member of the CodeBrix.WebPlatform family; this repository depends on the platform's packages only");
            }
            else if (isLibrary && !string.Equals(bare, "CodeBrix.WebPlatform.Core", StringComparison.OrdinalIgnoreCase))
            {
                problems.Add($"{shown} references {id}; the library references the platform's Core only (never FrontendBuilder from a library)");
            }
        }

        foreach (var reference in document.Descendants().Where(e => e.Name.LocalName == "ProjectReference"))
        {
            var include = ((string)reference.Attribute("Include") ?? string.Empty).Replace('\\', Path.DirectorySeparatorChar);
            var target = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(projectFile), include));
            if (!(target + Path.DirectorySeparatorChar).StartsWith(layout.Root + Path.DirectorySeparatorChar, StringComparison.Ordinal) || target.StartsWith(layout.Samples + Path.DirectorySeparatorChar, StringComparison.Ordinal))
            {
                problems.Add($"{shown} references the project {include.Replace('\\', '/')}, outside this repository's own projects; reference a package instead");
            }
            else if (!Path.GetFileName(target).StartsWith(OwnPrefix, StringComparison.Ordinal))
            {
                problems.Add($"{shown} references the project {include.Replace('\\', '/')}, which is not one of this repository's projects ({OwnPrefix}*)");
            }
        }

        return problems;
    }

    private static IEnumerable<string> ProjectFiles(string root, string samples)
    {
        var pending = new Stack<string>();
        pending.Push(root);
        while (pending.Count > 0)
        {
            var directory = pending.Pop();
            foreach (var file in Directory.EnumerateFiles(directory, "*.csproj").OrderBy(f => f, StringComparer.Ordinal))
            {
                yield return file;
            }

            foreach (var subdirectory in Directory.EnumerateDirectories(directory))
            {
                if (!BuildOutputDirectoryNames.Contains(Path.GetFileName(subdirectory)) && !string.Equals(subdirectory, samples, StringComparison.Ordinal))
                {
                    pending.Push(subdirectory);
                }
            }
        }
    }
}
