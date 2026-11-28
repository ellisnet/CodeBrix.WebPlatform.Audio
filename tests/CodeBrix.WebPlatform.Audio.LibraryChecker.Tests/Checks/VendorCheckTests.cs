using System.IO;
using System.Linq;
using CodeBrix.RustTools.Projects;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Helpers;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Checks;

public class VendorCheckTests
{
    private const string Vendor = "src/CodeBrix.WebPlatform.Audio/Rust/vendor";

    private static string LockEntry(string name, string version, bool registry = true)
        => $"[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"
            + (registry ? $"source = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"{TempFolder.Sha256(name + version)}\"\n" : string.Empty)
            + "\n";

    private static CargoLockFile Lock(params string[] entries) => CargoLockFile.Parse("version = 4\n\n" + string.Concat(entries));

    [Fact]
    public void Crates_passes_for_an_untouched_folder_that_holds_exactly_the_set()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.WriteCrate(Vendor, "lewton", "0.10.2");
        folder.WriteCrate(Vendor, "ogg", "0.8.0");
        var set = VendoredSet.FromLock(Lock(LockEntry("codebrix-webplatform-audio-crates", "0.0.0", registry: false), LockEntry("lewton", "0.10.2"), LockEntry("ogg", "0.8.0")));

        //Act
        var result = VendorCheck.Crates(new RepositoryLayout(folder.Path), set);

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Notes.Single().Should().StartWith("2 crates, 4 files hashed");
        set.Packages.Should().HaveCount(2, "the crate set itself is not vendored");
    }

    [Fact]
    public void Crates_fails_for_a_missing_an_unexpected_and_an_edited_crate()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.WriteCrate(Vendor, "lewton", "0.10.2");
        folder.WriteCrate(Vendor, "extra", "1.0.0");
        var lewton = folder.Full(Vendor + "/lewton-0.10.2");
        File.AppendAllText(Path.Combine(lewton, "src", "lib.rs"), "// edited");
        File.WriteAllText(Path.Combine(lewton, "NOTES.txt"), "a note");
        var set = VendoredSet.FromLock(Lock(LockEntry("lewton", "0.10.2"), LockEntry("ogg", "0.8.0")));

        //Act
        var result = VendorCheck.Crates(new RepositoryLayout(folder.Path), set);

        //Assert
        result.Problems.Should().HaveCount(4);
        result.Problems.Should().Contain(p => p.StartsWith("ogg v0.8.0 is in Cargo.lock but not in the vendor folder") && p.EndsWith("run `LibraryChecker revendor`"));
        result.Problems.Should().Contain(p => p.StartsWith("extra v1.0.0 (extra-1.0.0) is in the vendor folder but not in Cargo.lock"));
        result.Problems.Should().Contain(p => p.StartsWith("lewton v0.10.2: src/lib.rs does not match its recorded checksum") && p.Contains("never edited"));
        result.Problems.Should().Contain(p => p.StartsWith("lewton v0.10.2: NOTES.txt is not recorded"));
    }
}
