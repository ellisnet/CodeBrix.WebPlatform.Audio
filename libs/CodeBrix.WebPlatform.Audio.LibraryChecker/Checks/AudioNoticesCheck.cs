using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Xml;
using System.Xml.Linq;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;

/// <summary>
/// The HAND-WRITTEN header of the Audio package's notices
/// (<c>Rust/notices/notices-header-AudioCrates.txt</c>, the opening of the GENERATED
/// THIRD-PARTY-NOTICES-AudioCrates.txt) and its packing. Checked: the header exists; it states that
/// codebrix-audio is this repository's own code under Apache-2.0; it names every crate the crate
/// set chooses by name (the names of the crate set's dependencies; the generated parts list the
/// rest); while lewton is vendored, it credits stb_vorbis, whose inverse MDCT lewton's translates
/// (the generator does not read that from the crate); the generated file carries the same; and
/// the Audio project packs the generated file beside its archive (tools/audio-crates).
/// </summary>
public static class AudioNoticesCheck
{
    /// <summary>The check's name.</summary>
    public const string Name = "Notices: THIRD-PARTY-NOTICES-AudioCrates.txt is packed, and it and its header state the crate is ours and name the crates chosen by name";

    /// <summary>The folder inside the Audio package that holds the archive and the notices.</summary>
    public const string PackagePath = "tools/audio-crates";

    /// <summary>Runs the check on the repository's files.</summary>
    /// <param name="layout">The repository's folders.</param>
    public static CheckResult Run(RepositoryLayout layout)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var header = File.Exists(layout.NoticesHeaderFile) ? File.ReadAllText(layout.NoticesHeaderFile, Encoding.UTF8) : null;
        var notices = File.Exists(layout.NoticesFile) ? File.ReadAllText(layout.NoticesFile, Encoding.UTF8) : null;
        var project = File.Exists(layout.AudioProjectFile) ? File.ReadAllText(layout.AudioProjectFile) : null;
        var chosen = ChosenCrates(layout);
        var lewtonVendored = Directory.Exists(layout.Vendor) && Directory.EnumerateDirectories(layout.Vendor, "lewton-*").Any();
        var noticesFromProject = Path.GetRelativePath(Path.GetDirectoryName(layout.AudioProjectFile), layout.NoticesFile);
        return Check(header, layout.Relative(layout.NoticesHeaderFile), notices, layout.Relative(layout.NoticesFile), project, layout.Relative(layout.AudioProjectFile), noticesFromProject, chosen, lewtonVendored);
    }

    /// <summary>The crates the crate set chooses by name: the names of its dependencies, sorted.</summary>
    /// <param name="layout">The repository's folders.</param>
    public static IReadOnlyList<string> ChosenCrates(RepositoryLayout layout)
    {
        ArgumentNullException.ThrowIfNull(layout);
        return File.Exists(layout.CrateSetManifest)
            ? CargoManifest.Parse(File.ReadAllText(layout.CrateSetManifest)).Dependencies.Select(d => d.Name).Distinct(StringComparer.Ordinal).OrderBy(n => n, StringComparer.Ordinal).ToList()
            : Array.Empty<string>();
    }

    /// <summary>
    /// Checks the header text, the generated notices text and the project file that packs the
    /// generated notices.
    /// </summary>
    /// <param name="headerText">The hand-written header, or <c>null</c> when it does not exist.</param>
    /// <param name="headerShown">Its path as the messages show it.</param>
    /// <param name="noticesText">The generated notices file, or <c>null</c> when it does not exist.</param>
    /// <param name="noticesShown">Its path as the messages show it.</param>
    /// <param name="projectText">The Audio project file, or <c>null</c> when it does not exist.</param>
    /// <param name="projectShown">Its path as the messages show it.</param>
    /// <param name="noticesFromProject">The generated notices file's path relative to the project's folder.</param>
    /// <param name="chosenCrates">The crates the crate set chooses by name.</param>
    /// <param name="lewtonVendored">True when lewton is in the vendor folder.</param>
    public static CheckResult Check(string headerText, string headerShown, string noticesText, string noticesShown, string projectText, string projectShown, string noticesFromProject, IReadOnlyList<string> chosenCrates, bool lewtonVendored)
    {
        ArgumentNullException.ThrowIfNull(noticesFromProject);
        ArgumentNullException.ThrowIfNull(chosenCrates);
        var problems = new List<string>();
        if (headerText == null)
        {
            problems.Add($"{headerShown} does not exist; it is hand-written - write it with the crate's own-code statement and the credits of the crates chosen by name");
        }
        else
        {
            problems.AddRange(CheckText(headerText, headerShown, chosenCrates, lewtonVendored));
        }

        if (noticesText == null)
        {
            problems.Add($"{noticesShown} does not exist; it is generated from the header - run `LibraryChecker notices --write`");
        }
        else
        {
            problems.AddRange(CheckText(noticesText, noticesShown, chosenCrates, lewtonVendored));
        }

        if (projectText == null)
        {
            problems.Add($"{projectShown} does not exist");
        }
        else if (!PacksNotices(projectText, noticesFromProject))
        {
            problems.Add($"{projectShown} does not pack {noticesFromProject.Replace('/', '\\')}: add <None Include=\"{noticesFromProject.Replace('/', '\\')}\" Pack=\"true\" PackagePath=\"{PackagePath.Replace('/', '\\')}\" ... /> so that the notices travel beside the archive");
        }

        return new CheckResult(Name, problems, new[] { $"the crates chosen by name: {(chosenCrates.Count == 0 ? "none" : string.Join(", ", chosenCrates))}" });
    }

    private static IEnumerable<string> CheckText(string text, string shown, IReadOnlyList<string> chosenCrates, bool lewtonVendored)
    {
        var flat = Regex.Replace(text, @"\s+", " ");
        foreach (var required in new[] { FirstPartyCrateCheck.AudioCrateName, "Apache-2.0" })
        {
            if (!flat.Contains(required, StringComparison.Ordinal))
            {
                yield return $"{shown} does not say \"{required}\"; it states that the crate codebrix-audio is this repository's own code under its Apache-2.0 LICENSE";
            }
        }

        foreach (var crate in chosenCrates.Where(c => !Regex.IsMatch(flat, @"(?<![A-Za-z0-9_-])" + Regex.Escape(c) + @"(?![A-Za-z0-9_-])")))
        {
            yield return $"{shown} does not name {crate}, which the crate set chooses by name; the header says what each crate chosen by name is for";
        }

        if (lewtonVendored && !flat.Contains("stb_vorbis", StringComparison.Ordinal))
        {
            yield return $"{shown} does not credit stb_vorbis; lewton's inverse MDCT is a translation of stb_vorbis's (its src/imdct.rs says so), and the generator does not read that from the crate";
        }
    }

    private static bool PacksNotices(string projectText, string noticesFromProject)
    {
        XDocument document;
        try
        {
            document = XDocument.Parse(projectText);
        }
        catch (XmlException)
        {
            return false;
        }

        static string Normal(string path) => (path ?? string.Empty).Trim().Replace('\\', '/').TrimEnd('/');
        return document.Descendants().Where(e => e.Name.LocalName == "None").Any(e =>
            string.Equals(Normal((string)e.Attribute("Include")), Normal(noticesFromProject), StringComparison.Ordinal)
            && string.Equals((string)e.Attribute("Pack"), "true", StringComparison.OrdinalIgnoreCase)
            && string.Equals(Normal((string)e.Attribute("PackagePath")), PackagePath, StringComparison.Ordinal));
    }
}
