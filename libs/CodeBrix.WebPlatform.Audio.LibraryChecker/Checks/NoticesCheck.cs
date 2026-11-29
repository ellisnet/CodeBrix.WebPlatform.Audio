using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using CodeBrix.RustTools.Licensing;
using CodeBrix.RustTools.Notices;
using CodeBrix.RustTools.Projects;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;

/// <summary>
/// Writes, or checks, the generated notices of the vendored crates
/// (<c>Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt</c>, packed into the Audio package): the
/// hand-written header beside it, then Part 1, the crates compiled into a platform application
/// that uses codebrix-audio, and Part 2, the rest of the vendored crates, each with its license
/// texts.
/// </summary>
public static class NoticesCheck
{
    /// <summary>The check's name when the file is compared.</summary>
    public const string Name = "Notices: THIRD-PARTY-NOTICES-AudioCrates.txt is up to date";

    /// <summary>
    /// Builds the notices text from the license audits.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="audits">The license audits.</param>
    /// <exception cref="FileNotFoundException">The notices header file is missing.</exception>
    public static string Generate(RepositoryLayout layout, LicenseAudits audits)
    {
        ArgumentNullException.ThrowIfNull(layout);
        ArgumentNullException.ThrowIfNull(audits);
        var lockFile = CargoLockFile.Load(layout.CrateSetLock);
        var linkedIds = new HashSet<string>(audits.Application.Findings.Select(f => f.PackageId), StringComparer.Ordinal);
        var vendoredOnly = audits.Vendored.Findings.Where(f => !linkedIds.Contains(f.PackageId)).ToList();
        var sections = new[]
        {
            new ThirdPartyNoticesSection
            {
                Title = "PART 1 - the crates compiled into a platform application that uses codebrix-audio",
                Introduction = "These crates are linked into the WebAssembly file of a platform application whose frontend uses\n"
                    + "the crate codebrix-audio this package brings (an application compiles in those it uses). Some of\n"
                    + "them are also among the platform's own crates, at the same version and with the same content.\n"
                    + "Their source is in the crate archive of the CodeBrix.WebPlatform.Audio package, and in the\n"
                    + $"repository at {layout.VendorRelative}, unmodified - except web-sys, the\n"
                    + "platform's copy, changed as the header says (each changed file carries a notice of the change).",
                Report = audits.Application,
                LockFile = lockFile,
            },
            new ThirdPartyNoticesSection
            {
                Title = "PART 2 - the crates that are carried but not compiled into an application",
                Introduction = "These crates are named by the crate set's Cargo.lock - for build scripts and procedural macros,\n"
                    + "which run while an application is compiled, and for other targets - and cargo needs them to\n"
                    + "resolve a frontend offline, so the package carries them, unmodified. None of their code is in an\n"
                    + "application's WebAssembly file.",
                Report = new LicenseAuditReport { Findings = vendoredOnly, Policy = audits.Vendored.Policy, Scope = audits.Vendored.Scope },
                LockFile = lockFile,
            },
        };
        return ThirdPartyNoticesGenerator.Generate(sections, new ThirdPartyNoticesOptions { Header = ReadHeader(layout.NoticesHeaderFile) });
    }

    /// <summary>
    /// Compares the generated text with the committed notices file.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="audits">The license audits.</param>
    public static CheckResult Check(RepositoryLayout layout, LicenseAudits audits)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var problems = new List<string>();
        var expected = Generate(layout, audits);
        var shown = layout.Relative(layout.NoticesFile);
        if (!File.Exists(layout.NoticesFile))
        {
            problems.Add($"{shown} does not exist; run `LibraryChecker notices --write`");
        }
        else
        {
            var actual = File.ReadAllText(layout.NoticesFile, Encoding.UTF8).Replace("\r\n", "\n", StringComparison.Ordinal);
            if (!string.Equals(actual, expected, StringComparison.Ordinal))
            {
                problems.Add($"{shown} differs from what the header and the vendored crates produce; run `LibraryChecker notices --write` and review the change");
            }
        }

        return new CheckResult(Name, problems);
    }

    /// <summary>
    /// Writes the notices file (line feeds, UTF-8 without a byte-order mark).
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="audits">The license audits.</param>
    /// <returns>True when the file's content changed.</returns>
    public static bool Write(RepositoryLayout layout, LicenseAudits audits)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var text = Generate(layout, audits);
        var existing = File.Exists(layout.NoticesFile) ? File.ReadAllText(layout.NoticesFile, Encoding.UTF8) : null;
        if (string.Equals(existing, text, StringComparison.Ordinal))
        {
            return false;
        }

        Directory.CreateDirectory(layout.NoticesFolder);
        File.WriteAllText(layout.NoticesFile, text, new UTF8Encoding(false));
        return true;
    }

    private static string ReadHeader(string path)
    {
        if (!File.Exists(path))
        {
            throw new FileNotFoundException($"The notices header '{path}' does not exist. It is hand-written; create it before generating the notices.", path);
        }

        return File.ReadAllText(path, Encoding.UTF8);
    }
}
