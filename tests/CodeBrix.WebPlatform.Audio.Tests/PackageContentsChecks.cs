using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Xml.Linq;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.Tests;

public class PackageContentsChecks
{
    [Theory]
    [InlineData("icon-codebrix-128.png")]
    [InlineData("README.md")]
    [InlineData("AGENT-README.txt")]
    [InlineData("THIRD-PARTY-NOTICES.txt")]
    public void the_library_project_packs_the_root_document_at_the_package_root(string fileName)
    {
        //Arrange
        var projectFile = RepositorySource.LibraryProjectFile();
        Assert.SkipWhen(projectFile == null, "The repository is not beside the test source: the library project cannot be read.");

        //Act
        var packed = XDocument.Load(projectFile).Descendants("None")
            .Where(e => (string)e.Attribute("Pack") == "true" && (string)e.Attribute("PackagePath") == string.Empty)
            .Select(e => Path.GetFileName(((string)e.Attribute("Include")).Replace('\\', '/')))
            .ToList();

        //Assert
        packed.Should().Contain(fileName);
        File.Exists(Path.Combine(RepositorySource.RootFolder(), fileName)).Should().BeTrue();
    }

    [Fact]
    public void the_declared_licence_is_the_licence_in_the_repository()
    {
        //Arrange
        var projectFile = RepositorySource.LibraryProjectFile();
        Assert.SkipWhen(projectFile == null, "The repository is not beside the test source: the library project cannot be read.");

        //Act
        var expression = XDocument.Load(projectFile).Descendants("PackageLicenseExpression").Single().Value.Trim();
        var licence = File.ReadAllText(Path.Combine(RepositorySource.RootFolder(), "LICENSE"));

        //Assert
        expression.Should().Be("Apache-2.0");
        licence.Should().Contain("Apache License");
        licence.Should().Contain("Version 2.0, January 2004");
    }

    [Fact]
    public void the_package_id_carries_the_suffix_of_its_licence()
    {
        //Arrange
        var projectFile = RepositorySource.LibraryProjectFile();
        Assert.SkipWhen(projectFile == null, "The repository is not beside the test source: the library project cannot be read.");

        //Act
        var packageId = XDocument.Load(projectFile).Descendants("PackageId").Single().Value.Trim();

        //Assert
        packageId.Should().EndWith(".ApacheLicenseForever");
    }

    [Theory]
    [InlineData(@"$(_AudioCratesArchive)", "tools/audio-crates")]
    [InlineData(@"Rust\notices\THIRD-PARTY-NOTICES-AudioCrates.txt", "tools/audio-crates")]
    [InlineData(@"buildTransitive\CodeBrix.WebPlatform.Audio.ApacheLicenseForever.targets", "buildTransitive")]
    public void the_library_project_packs_the_crates_their_notices_and_the_copy_targets(string include, string packagePath)
    {
        //Arrange
        var projectFile = RepositorySource.LibraryProjectFile();
        Assert.SkipWhen(projectFile == null, "The repository is not beside the test source: the library project cannot be read.");

        //Act
        var packed = XDocument.Load(projectFile).Descendants("None")
            .Where(e => (string)e.Attribute("Pack") == "true")
            .Select(e => ((string)e.Attribute("Include"), ((string)e.Attribute("PackagePath")).Replace('\\', '/')))
            .ToList();

        //Assert
        packed.Should().Contain((include, packagePath));
    }

    [Fact]
    public void the_buildTransitive_targets_copy_the_packed_crates_beside_the_consuming_program_as_audio_crates()
    {
        //Arrange
        var root = RepositorySource.RootFolder();
        Assert.SkipWhen(root == null, "The repository is not beside the test source: the targets file cannot be read.");

        //Act
        var item = XDocument.Load(Path.Combine(root, "src", "CodeBrix.WebPlatform.Audio", "buildTransitive", "CodeBrix.WebPlatform.Audio.ApacheLicenseForever.targets"))
            .Descendants("None").Single();

        //Assert
        ((string)item.Attribute("Include")).Should().Be(@"$(MSBuildThisFileDirectory)..\tools\audio-crates\**\*");
        ((string)item.Attribute("Link")).Should().StartWith(@"audio-crates\");
        ((string)item.Attribute("CopyToOutputDirectory")).Should().Be("IfDifferent", "a move to an older package must copy its older archive");
    }

    [Fact]
    public void the_library_project_pins_core_exactly_and_references_nothing_else()
    {
        //Arrange
        var projectFile = RepositorySource.LibraryProjectFile();
        Assert.SkipWhen(projectFile == null, "The repository is not beside the test source: the library project cannot be read.");

        //Act
        var document = XDocument.Load(projectFile);
        var packages = document.Descendants("PackageReference").ToList();

        //Assert
        packages.Should().ContainSingle();
        ((string)packages[0].Attribute("Include")).Should().Be("CodeBrix.WebPlatform.Core.ApacheLicenseForever");
        ((string)packages[0].Attribute("Version")).Should().MatchRegex(@"^\[1\.\d+\.\d+\.\d+\]$");
        document.Descendants("ProjectReference").Should().BeEmpty();
    }

    [Fact]
    public void the_built_package_carries_the_crate_archive_its_notices_the_copy_targets_and_the_exact_core_pin()
    {
        //Arrange
        var package = NewestBuiltPackage();
        Assert.SkipWhen(package == null, "No .nupkg of the library has been built in the repository (src/CodeBrix.WebPlatform.Audio/bin/<Configuration>/).");
        using var archive = ZipFile.OpenRead(package);

        //Act
        var entries = archive.Entries.Select(e => e.FullName).ToList();
        string nuspec;
        using (var reader = new StreamReader(archive.Entries.Single(e => e.FullName.EndsWith(".nuspec", StringComparison.Ordinal)).Open()))
        {
            nuspec = reader.ReadToEnd();
        }

        //Assert
        entries.Should().Contain(new[]
        {
            "tools/audio-crates/audio-crates.zip",
            "tools/audio-crates/THIRD-PARTY-NOTICES-AudioCrates.txt",
            "buildTransitive/CodeBrix.WebPlatform.Audio.ApacheLicenseForever.targets",
            "lib/net10.0/CodeBrix.WebPlatform.Audio.dll",
            "lib/net10.0/CodeBrix.WebPlatform.Audio.xml",
            "AGENT-README.txt",
            "README.md",
            "THIRD-PARTY-NOTICES.txt",
            "icon-codebrix-128.png",
        });
        nuspec.Should().MatchRegex(@"<dependency id=""CodeBrix\.WebPlatform\.Core\.ApacheLicenseForever"" version=""\[1\.\d+\.\d+\.\d+\]""");
    }

    /// <summary>The most recently written .nupkg of the library in its bin folders, or null.</summary>
    private static string NewestBuiltPackage()
    {
        var projectFile = RepositorySource.LibraryProjectFile();
        var bin = projectFile == null ? null : Path.Combine(Path.GetDirectoryName(projectFile), "bin");
        return bin == null || !Directory.Exists(bin)
            ? null
            : Directory.GetFiles(bin, "CodeBrix.WebPlatform.Audio.ApacheLicenseForever.*.nupkg", SearchOption.AllDirectories)
                .Where(f => !f.EndsWith(".snupkg", StringComparison.Ordinal))
                .OrderByDescending(File.GetLastWriteTimeUtc)
                .FirstOrDefault();
    }
}
