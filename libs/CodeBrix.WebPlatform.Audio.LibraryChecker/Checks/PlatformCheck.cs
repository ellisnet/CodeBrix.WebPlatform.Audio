using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Xml.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Platform;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;

/// <summary>
/// The agreement with the platform. THE STRICT RULE for crate bundles, checked here so that a
/// consumer never meets it: every vendored crate whose name the platform's crates also hold must be
/// there at the same version with the same <c>.cargo-checksum.json</c>, and none may be at a version
/// the platform does not carry. THE BINDING CRATES (wasm-bindgen, js-sys, web-sys,
/// wasm-bindgen-futures): the first-party crate names each at exactly the platform's version, and
/// the crate set names and the vendor folder holds it at that version, so that the repository is
/// self-contained and a frontend has one copy of each. And THE CORE PIN: the platform release the
/// comparison uses is the one the package of this repository pins Core to.
/// </summary>
public static class PlatformCheck
{
    /// <summary>The package id of the platform's Core library, which every crate-bearing package pins exactly.</summary>
    public const string CorePackageId = "CodeBrix.WebPlatform.Core.ApacheLicenseForever";

    /// <summary>The package id of the FrontendBuilder library this tool compares against.</summary>
    public const string FrontendBuilderPackageId = "CodeBrix.WebPlatform.FrontendBuilder.ApacheLicenseForever";

    /// <summary>The browser binding crates the first-party crate shares with the platform.</summary>
    public static readonly IReadOnlyList<string> BindingCrateNames = new[] { "wasm-bindgen", "js-sys", "web-sys", "wasm-bindgen-futures" };

    private static readonly Regex ExactVersion = new Regex(@"^=\s*(?<version>\d+\.\d+\.\d+([-+][0-9A-Za-z.+-]+)?)$", RegexOptions.CultureInvariant);

    /// <summary>
    /// Runs the strict-rule check against the platform release this tool references.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    public static CheckResult StrictRule(RepositoryLayout layout)
    {
        ArgumentNullException.ThrowIfNull(layout);
        return StrictRule(CrateSnapshot.FromDirectory(layout.Vendor), PlatformRelease.LoadCrates(), PlatformRelease.Version, layout.Relative(layout.CrateSet));
    }

    /// <summary>
    /// Compares a vendor folder with the platform's crates under the strict rule.
    /// </summary>
    /// <param name="ours">This repository's vendored crates.</param>
    /// <param name="platform">The platform's crates.</param>
    /// <param name="platformVersion">The platform version, for the messages.</param>
    /// <param name="crateSetShown">The crate set's folder as the messages show it.</param>
    public static CheckResult StrictRule(CrateSnapshot ours, CrateSnapshot platform, string platformVersion, string crateSetShown = "the crate set")
    {
        ArgumentNullException.ThrowIfNull(ours);
        ArgumentNullException.ThrowIfNull(platform);
        var name = $"Platform: every crate the platform also carries is at the platform's version, with the same content (CodeBrix.WebPlatform {platformVersion})";
        var problems = new List<string>();
        var shared = 0;
        var ownOnly = 0;
        foreach (var crate in ours.Crates)
        {
            var platformVersions = platform.Find(crate.Name);
            if (platformVersions.Count == 0)
            {
                ownOnly++;
                continue;
            }

            var same = platformVersions.FirstOrDefault(p => string.Equals(p.Version, crate.Version, StringComparison.Ordinal));
            if (same == null)
            {
                problems.Add($"{crate.Name}: this repository vendors version {crate.Version}, but the platform's crates carry version {string.Join(" and ", platformVersions.Select(p => p.Version))}");
            }
            else if (!same.HasSameContentAs(crate))
            {
                problems.Add($"{crate.Name} {crate.Version}: this repository and the platform's crates both carry it, with different content (.cargo-checksum.json differs)");
            }
            else
            {
                shared++;
            }
        }

        if (problems.Count > 0)
        {
            problems.Add($"A consumer's build would stop on these. Re-resolve the crate set ({crateSetShown}) against the platform's Cargo.lock (the one CodeBrix.WebPlatform {platformVersion} carries) and re-vendor (`LibraryChecker revendor`); the Core pin of the package must name that same platform version.");
        }

        return new CheckResult(name, problems, new[]
        {
            $"{ours.Crates.Count} vendored crates: {shared} shared with the platform's {platform.Crates.Count} at identical content, {ownOnly} that the platform does not carry",
        });
    }

    /// <summary>
    /// Runs the binding-crate check on the repository's first-party crate, crate set and vendor
    /// folder, against the platform release this tool references.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    public static CheckResult BindingCrates(RepositoryLayout layout)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var crate = File.Exists(layout.FirstPartyManifest) ? File.ReadAllText(layout.FirstPartyManifest) : string.Empty;
        var set = File.Exists(layout.CrateSetManifest) ? File.ReadAllText(layout.CrateSetManifest) : string.Empty;
        var vendored = Directory.Exists(layout.Vendor) ? CrateSnapshot.FromDirectory(layout.Vendor) : CrateSnapshot.Empty(layout.Vendor);
        return BindingCrates(crate, layout.Relative(layout.FirstPartyManifest), set, layout.Relative(layout.CrateSetManifest), vendored, PlatformRelease.LoadCrates(), PlatformRelease.Version);
    }

    /// <summary>
    /// Checks the browser binding crates: every one the first-party crate names is named at EXACTLY
    /// the version the platform carries, the crate set names it at the same version, and the vendor
    /// folder holds it at that version (this repository is self-contained; the strict rule then
    /// keeps its content the platform's). A binding crate the vendor folder holds but the
    /// first-party crate does not name is listed as a note.
    /// </summary>
    /// <param name="crateManifest">The first-party crate's Cargo.toml.</param>
    /// <param name="crateShown">Its path as the messages show it.</param>
    /// <param name="setManifest">The crate set's Cargo.toml.</param>
    /// <param name="setShown">Its path as the messages show it.</param>
    /// <param name="vendored">This repository's vendored crates.</param>
    /// <param name="platform">The platform's crates.</param>
    /// <param name="platformVersion">The platform version, for the messages.</param>
    public static CheckResult BindingCrates(string crateManifest, string crateShown, string setManifest, string setShown, CrateSnapshot vendored, CrateSnapshot platform, string platformVersion)
    {
        ArgumentNullException.ThrowIfNull(crateManifest);
        ArgumentNullException.ThrowIfNull(setManifest);
        ArgumentNullException.ThrowIfNull(vendored);
        ArgumentNullException.ThrowIfNull(platform);
        var name = $"Platform: the browser binding crates are named at the platform's versions and vendored at them (CodeBrix.WebPlatform {platformVersion})";
        var crate = CargoManifest.Parse(crateManifest);
        var set = CargoManifest.Parse(setManifest);
        var problems = new List<string>();
        var notes = new List<string>();
        var named = new List<string>();
        foreach (var binding in BindingCrateNames)
        {
            var platformVersions = platform.Find(binding).Select(c => c.Version).Distinct(StringComparer.Ordinal).ToList();
            var uses = crate.Dependencies.Where(d => d.Name == binding).ToList();
            if (uses.Count == 0)
            {
                if (vendored.Find(binding).Count > 0)
                {
                    notes.Add($"{binding} is vendored but {crateShown} does not name it");
                }

                continue;
            }

            if (platformVersions.Count == 0)
            {
                problems.Add($"{crateShown}: {binding} - the platform's crates carry no {binding}; a binding crate must be the platform's");
                continue;
            }

            foreach (var use in uses)
            {
                var exact = use.Requirement == null ? Match.Empty : ExactVersion.Match(use.Requirement.Trim());
                if (!exact.Success || !platformVersions.Contains(exact.Groups["version"].Value, StringComparer.Ordinal))
                {
                    problems.Add($"{crateShown}: [{use.Section}] {binding} = \"{use.Requirement}\" - name exactly the platform's version (\"={string.Join("\" or \"=", platformVersions)}\")");
                    continue;
                }

                var version = exact.Groups["version"].Value;
                named.Add(binding + " " + version);
                var inSet = set.Dependencies.Where(d => d.Name == binding).ToList();
                if (inSet.Count == 0)
                {
                    problems.Add($"{setShown}: names no {binding}; the crate set names every binding crate the first-party crate uses, at the same version, so that the vendor folder holds it");
                }
                else if (!inSet.Any(d => d.Requirement != null && ExactVersion.Match(d.Requirement.Trim()) is var m && m.Success && m.Groups["version"].Value == version))
                {
                    problems.Add($"{setShown}: {binding} is named as \"{string.Join("\", \"", inSet.Select(d => d.Requirement))}\"; name it as \"={version}\", the version the first-party crate and the platform use");
                }

                if (!vendored.Find(binding).Any(c => c.Version == version))
                {
                    problems.Add($"{binding} {version} is not in the vendor folder; re-vendor the crate set (`LibraryChecker revendor`), so that the repository is self-contained");
                }
            }
        }

        notes.Insert(0, named.Count == 0
            ? "the first-party crate names no browser binding crate"
            : $"named at the platform's versions and vendored: {string.Join(", ", named.Distinct(StringComparer.Ordinal))}");
        return new CheckResult(name, problems, notes);
    }

    /// <summary>
    /// Confirms that every package of this repository that references the platform's Core pins it
    /// to exactly the platform version this tool compares against.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    public static CheckResult CorePin(RepositoryLayout layout) => CorePin(layout, PlatformRelease.Version);

    /// <summary>
    /// Confirms the Core pins against a given platform version.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="platformVersion">The platform version the crates are compared against.</param>
    public static CheckResult CorePin(RepositoryLayout layout, string platformVersion)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var name = $"Platform: the package pins Core to the platform version the crates are checked against ({platformVersion})";
        var problems = new List<string>();
        var notes = new List<string>();
        var expected = "[" + platformVersion + "]";
        var pinned = 0;
        foreach (var relative in RepositoryLayout.PackageProjectFiles)
        {
            var path = layout.Combine(relative);
            if (!File.Exists(path))
            {
                problems.Add($"{relative} does not exist");
                continue;
            }

            XDocument project;
            try
            {
                project = XDocument.Load(path);
            }
            catch (System.Xml.XmlException exception)
            {
                problems.Add($"{relative} is not a readable project file: {exception.Message}");
                continue;
            }

            var references = 0;
            foreach (var reference in project.Descendants().Where(e => e.Name.LocalName == "PackageReference"))
            {
                var include = (string)reference.Attribute("Include") ?? (string)reference.Attribute("Update");
                if (!string.Equals(include, CorePackageId, StringComparison.OrdinalIgnoreCase))
                {
                    continue;
                }

                var version = ((string)reference.Attribute("Version") ?? reference.Elements().FirstOrDefault(e => e.Name.LocalName == "Version")?.Value ?? string.Empty).Trim();
                pinned++;
                references++;
                if (!string.Equals(version, expected, StringComparison.Ordinal))
                {
                    problems.Add($"{relative} references {CorePackageId} as '{version}', but the crates are checked against CodeBrix.WebPlatform {platformVersion}; pin it exactly as Version=\"{expected}\", or move this tool's FrontendBuilder reference to the pinned version and re-resolve the crate set");
                }
            }

            if (references == 0)
            {
                problems.Add($"{relative} does not reference {CorePackageId}; a package that registers a crate bundle pins Core exactly (Version=\"{expected}\")");
            }
        }

        notes.Insert(0, $"{pinned} Core references in the package projects, each to be pinned to {expected}");
        notes.Add("the platform's packages are referenced as NuGet packages, never as projects");
        return new CheckResult(name, problems, notes);
    }

    /// <summary>
    /// Reports which of the platform's RELEASED web-sys features the first-party crate names (a
    /// report, never a failure): the features of the platform's patched web-sys whose binding files
    /// carry declarations that crates.io's web-sys hides behind <c>--cfg=web_sys_unstable_apis</c>,
    /// as the FrontendBuilder this tool references lists them.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    public static CheckResult ReleasedWebSysFeatures(RepositoryLayout layout)
    {
        ArgumentNullException.ThrowIfNull(layout);
        var crate = File.Exists(layout.FirstPartyManifest) ? File.ReadAllText(layout.FirstPartyManifest) : string.Empty;
        return ReleasedWebSysFeatures(crate, layout.Relative(layout.FirstPartyManifest), PlatformRelease.ReleasedWebSysFeatures, PlatformRelease.Version);
    }

    /// <summary>
    /// Reports which of the given released web-sys features a crate's manifest names, in every
    /// dependency table that names web-sys. It never fails: using a released declaration is allowed
    /// (by naming its feature, never by the build switch); the report says which ones a frontend that
    /// uses the crate relies on.
    /// </summary>
    /// <param name="crateManifest">The first-party crate's Cargo.toml.</param>
    /// <param name="crateShown">Its path as the report shows it.</param>
    /// <param name="releasedFeatures">The platform's released web-sys features.</param>
    /// <param name="platformVersion">The platform version, for the report.</param>
    public static CheckResult ReleasedWebSysFeatures(string crateManifest, string crateShown, IReadOnlyList<string> releasedFeatures, string platformVersion)
    {
        ArgumentNullException.ThrowIfNull(crateManifest);
        ArgumentNullException.ThrowIfNull(releasedFeatures);
        var name = $"Platform: which of the platform's released web-sys features the first-party crate uses (a report; CodeBrix.WebPlatform {platformVersion})";
        var released = new HashSet<string>(releasedFeatures, StringComparer.Ordinal);
        var named = CargoManifest.Parse(crateManifest).Dependencies
            .Where(d => d.Name == "web-sys")
            .SelectMany(d => d.Features)
            .Distinct(StringComparer.Ordinal)
            .OrderBy(f => f, StringComparer.Ordinal)
            .ToList();
        var inUse = named.Where(released.Contains).ToList();
        var notes = new List<string>
        {
            $"web-sys features {crateShown} names: {named.Count}; features the platform lists as carrying released declarations: {released.Count}",
            inUse.Count == 0
                ? "none of the features it names carries a released declaration"
                : $"named features that carry released declarations (used through the feature only, never the build switch): {string.Join(", ", inUse)}",
        };
        return new CheckResult(name, Array.Empty<string>(), notes);
    }
}
