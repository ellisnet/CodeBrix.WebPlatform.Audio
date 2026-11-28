using System.IO;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Helpers;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests;

public class RepositoryLayoutTests
{
    [Fact]
    public void Find_walks_up_to_the_folder_that_holds_the_solution_and_the_allowlist()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.Write("CodeBrix.WebPlatform.Audio.slnx", "<Solution />");
        folder.Write("tools/licensing/license-allowlist.json", "{}");
        var deep = Directory.CreateDirectory(Path.Combine(folder.Path, "tests", "x", "bin", "Debug")).FullName;

        //Act
        var fromInside = RepositoryLayout.Find(deep);
        var fromRoot = RepositoryLayout.Find(folder.Path);

        //Assert
        fromInside.Root.Should().Be(folder.Path);
        fromRoot.Root.Should().Be(folder.Path);
    }

    [Fact]
    public void Find_returns_null_when_there_is_no_repository_root()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.Write("tools/licensing/license-allowlist.json", "{}");
        folder.Write("CodeBrix.WebPlatform.slnx", "<Solution />");

        //Assert
        RepositoryLayout.Find(folder.Path).Should().BeNull("the platform's solution file does not mark this repository");
        RepositoryLayout.Find(" ").Should().BeNull();
        RepositoryLayout.IsRoot(folder.Path).Should().BeFalse();
    }

    [Fact]
    public void the_paths_hang_off_the_root_and_nothing_is_under_samples()
    {
        //Arrange
        var layout = new RepositoryLayout(Path.Combine(Path.GetTempPath(), "repo"));
        var library = Path.Combine(layout.Root, "src", "CodeBrix.WebPlatform.Audio");
        var rust = Path.Combine(library, "Rust");

        //Assert
        layout.Vendor.Should().Be(Path.Combine(rust, "vendor"));
        layout.VendorRelative.Should().Be("src/CodeBrix.WebPlatform.Audio/Rust/vendor");
        layout.CrateSetManifest.Should().Be(Path.Combine(rust, "audio-crates", "Cargo.toml"));
        layout.CrateSetLock.Should().Be(Path.Combine(rust, "audio-crates", "Cargo.lock"));
        layout.FirstPartyManifest.Should().Be(Path.Combine(rust, "codebrix-audio", "Cargo.toml"));
        layout.NoticesFile.Should().Be(Path.Combine(rust, "notices", "THIRD-PARTY-NOTICES-AudioCrates.txt"));
        layout.NoticesHeaderFile.Should().Be(Path.Combine(rust, "notices", "notices-header-AudioCrates.txt"));
        layout.UpgradeNotes.Should().Be(Path.Combine(rust, "vendoring", "lewton-ogg", "UPGRADE-README.txt"));
        layout.AudioProjectFile.Should().Be(Path.Combine(library, "CodeBrix.WebPlatform.Audio.csproj"));
        layout.AllowlistFile.Should().Be(Path.Combine(layout.Root, "tools", "licensing", "license-allowlist.json"));
        layout.RootNoticesFile.Should().Be(Path.Combine(layout.Root, "THIRD-PARTY-NOTICES.txt"));
        layout.ReadmeIndexFile.Should().Be(Path.Combine(layout.Root, "README-INDEX.txt"));
        foreach (var path in new[] { layout.Vendor, layout.CrateSet, layout.AllowlistFile, layout.NoticesFile, layout.FirstPartyCrate })
        {
            path.Should().NotStartWith(layout.Samples);
        }
    }
}
