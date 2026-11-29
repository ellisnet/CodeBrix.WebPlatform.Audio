using System.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Platform;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Helpers;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Checks;

public class PlatformCheckTests
{
    private const string PlatformVersion = "1.0.300.100";

    private const string ProjectPath = "src/CodeBrix.WebPlatform.Audio/CodeBrix.WebPlatform.Audio.csproj";

    private const string Crate = """
        [package]
        name = "codebrix-audio"
        version = "0.1.0"

        [dependencies]
        lewton = { version = "=0.10.2", default-features = false }

        [target.'cfg(target_arch = "wasm32")'.dependencies]
        web-sys = { version = "=0.3.107", features = [
            "AudioContext",
        ] }
        wasm-bindgen = "=0.2.130"
        """;

    private const string Set = """
        [package]
        name = "codebrix-webplatform-audio-crates"
        version = "1.0.0"

        [dependencies]
        lewton = { version = "=0.10.2", default-features = false }

        [target.'cfg(target_arch = "wasm32")'.dependencies]
        wasm-bindgen = "=0.2.130"
        web-sys = "=0.3.107"
        """;

    private static (CrateSnapshot Ours, CrateSnapshot Platform) Snapshots(TempFolder folder)
        => (CrateSnapshot.FromDirectory(folder.Full("ours")), CrateSnapshot.FromDirectory(folder.Full("platform")));

    private static (CrateSnapshot Ours, CrateSnapshot Platform) BindingSnapshots(TempFolder folder)
    {
        folder.WriteCrate("platform", "web-sys", "0.3.107");
        folder.WriteCrate("platform", "wasm-bindgen", "0.2.130");
        folder.WriteCrate("ours", "web-sys", "0.3.107");
        folder.WriteCrate("ours", "wasm-bindgen", "0.2.130");
        folder.WriteCrate("ours", "lewton", "0.10.2");
        return Snapshots(folder);
    }

    [Fact]
    public void StrictRule_passes_when_every_shared_crate_is_identical_and_the_rest_are_new()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.WriteCrate("platform", "js-sys", "0.3.107");
        folder.WriteCrate("platform", "windows-sys", "0.52.0");
        folder.WriteCrate("platform", "windows-sys", "0.61.2");
        folder.WriteCrate("ours", "js-sys", "0.3.107");
        folder.WriteCrate("ours", "windows-sys", "0.61.2");
        folder.WriteCrate("ours", "lewton", "0.10.2");
        var (ours, platform) = Snapshots(folder);

        //Act
        var result = PlatformCheck.StrictRule(ours, platform, PlatformVersion);

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Name.Should().Contain(PlatformVersion);
        result.Notes.Single().Should().Be("3 vendored crates: 2 shared with the platform's 3 at identical content, 1 that the platform does not carry");
    }

    [Fact]
    public void StrictRule_fails_for_a_crate_at_a_version_the_platform_does_not_carry_and_names_both_versions()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.WriteCrate("platform", "tinyvec", "1.13.3");
        folder.WriteCrate("ours", "tinyvec", "1.14.0");
        var (ours, platform) = Snapshots(folder);

        //Act
        var result = PlatformCheck.StrictRule(ours, platform, PlatformVersion, "src/X/Rust/audio-crates");

        //Assert
        result.Passed.Should().BeFalse();
        result.Problems[0].Should().Be("tinyvec: this repository vendors version 1.14.0, but the platform's crates carry version 1.13.3");
        result.Problems.Last().Should().Contain("Re-resolve the crate set (src/X/Rust/audio-crates) against the platform's Cargo.lock")
            .And.Contain("Core pin").And.Contain(PlatformVersion);
    }

    [Fact]
    public void StrictRule_fails_for_the_same_version_with_different_content()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.WriteCrate("platform", "byteorder", "1.5.0");
        folder.WriteCrate("ours", "byteorder", "1.5.0", source: "pub fn changed() {}");
        var (ours, platform) = Snapshots(folder);

        //Act
        var result = PlatformCheck.StrictRule(ours, platform, PlatformVersion);

        //Assert
        result.Problems.Should().HaveCount(2);
        result.Problems[0].Should().Be("byteorder 1.5.0: this repository and the platform's crates both carry it, with different content (.cargo-checksum.json differs)");
    }

    [Fact]
    public void BindingCrates_passes_when_the_crate_and_the_set_name_the_platforms_versions_and_they_are_vendored()
    {
        //Arrange
        using var folder = new TempFolder();
        var (ours, platform) = BindingSnapshots(folder);

        //Act
        var result = PlatformCheck.BindingCrates(Crate, "crate", Set, "set", ours, platform, PlatformVersion);

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Notes[0].Should().Be("named at the platform's versions and vendored: wasm-bindgen 0.2.130, web-sys 0.3.107");
    }

    [Fact]
    public void BindingCrates_fails_for_a_version_the_platform_does_not_carry_and_names_the_platforms()
    {
        //Arrange
        using var folder = new TempFolder();
        var (ours, platform) = BindingSnapshots(folder);

        //Act
        var result = PlatformCheck.BindingCrates(Crate.Replace("wasm-bindgen = \"=0.2.130\"", "wasm-bindgen = \"=0.2.131\""), "crate", Set, "set", ours, platform, PlatformVersion);

        //Assert
        result.Problems.Single().Should().Contain("wasm-bindgen = \"=0.2.131\"").And.Contain("\"=0.2.130\"");
    }

    [Fact]
    public void BindingCrates_fails_when_the_set_does_not_name_the_crate_or_names_another_version()
    {
        //Arrange
        using var folder = new TempFolder();
        var (ours, platform) = BindingSnapshots(folder);

        //Act
        var result = PlatformCheck.BindingCrates(Crate, "crate", Set.Replace("wasm-bindgen = \"=0.2.130\"\n", string.Empty).Replace("web-sys = \"=0.3.107\"", "web-sys = \"0.3\""), "set", ours, platform, PlatformVersion);

        //Assert
        result.Problems.Should().HaveCount(2);
        result.Problems.Should().Contain(p => p.StartsWith("set: names no wasm-bindgen"));
        result.Problems.Should().Contain(p => p.StartsWith("set: web-sys is named as \"0.3\""));
    }

    [Fact]
    public void BindingCrates_fails_when_a_named_binding_crate_is_not_vendored()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.WriteCrate("platform", "web-sys", "0.3.107");
        folder.WriteCrate("platform", "wasm-bindgen", "0.2.130");
        folder.WriteCrate("ours", "web-sys", "0.3.107");
        var (ours, platform) = Snapshots(folder);

        //Act
        var result = PlatformCheck.BindingCrates(Crate, "crate", Set, "set", ours, platform, PlatformVersion);

        //Assert
        result.Problems.Single().Should().StartWith("wasm-bindgen 0.2.130 is not in the vendor folder");
    }

    [Fact]
    public void BindingCrates_notes_when_the_crate_names_none()
    {
        //Arrange
        using var folder = new TempFolder();
        var (ours, platform) = BindingSnapshots(folder);

        //Act
        var result = PlatformCheck.BindingCrates("[package]\nname = \"codebrix-audio\"\n", "crate", Set, "set", ours, platform, PlatformVersion);

        //Assert
        result.Passed.Should().BeTrue();
        result.Notes[0].Should().Be("the first-party crate names no browser binding crate");
        result.Notes.Should().Contain("web-sys is vendored but crate does not name it");
    }

    [Fact]
    public void CorePin_passes_for_an_exact_pin()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.Write(ProjectPath, $"<Project><ItemGroup><PackageReference Include=\"CodeBrix.WebPlatform.Core.ApacheLicenseForever\" Version=\"[{PlatformVersion}]\" /></ItemGroup></Project>");

        //Act
        var result = PlatformCheck.CorePin(new RepositoryLayout(folder.Path), PlatformVersion);

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Notes[0].Should().Be($"1 Core references in the package projects, each to be pinned to [{PlatformVersion}]");
    }

    [Fact]
    public void CorePin_fails_for_a_loose_or_different_pin()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.Write(ProjectPath, "<Project><ItemGroup><PackageReference Include=\"CodeBrix.WebPlatform.Core.ApacheLicenseForever\" Version=\"1.0.300.100\" /><PackageReference Include=\"CodeBrix.WebPlatform.Core.ApacheLicenseForever\" Version=\"[1.0.299.1]\" /></ItemGroup></Project>");

        //Act
        var result = PlatformCheck.CorePin(new RepositoryLayout(folder.Path), PlatformVersion);

        //Assert
        result.Problems.Should().HaveCount(2);
        result.Problems[0].Should().StartWith(ProjectPath + " references CodeBrix.WebPlatform.Core.ApacheLicenseForever as '1.0.300.100'");
        result.Problems[1].Should().Contain("'[1.0.299.1]'");
    }

    [Fact]
    public void CorePin_fails_when_the_package_does_not_reference_core()
    {
        //Arrange
        using var folder = new TempFolder();
        folder.Write(ProjectPath, "<Project />");

        //Act
        var result = PlatformCheck.CorePin(new RepositoryLayout(folder.Path), PlatformVersion);

        //Assert
        result.Problems.Single().Should().Contain("does not reference CodeBrix.WebPlatform.Core.ApacheLicenseForever");
    }

    [Fact]
    public void ReleasedWebSysFeatures_lists_the_named_features_that_carry_released_declarations_and_never_fails()
    {
        //Arrange
        var released = new[] { "AudioContext", "GamepadHapticActuator", "WakeLock" };

        //Act
        var result = PlatformCheck.ReleasedWebSysFeatures(Crate, "crate", released, PlatformVersion);

        //Assert
        result.Passed.Should().BeTrue();
        result.Notes.Should().Equal(
            "web-sys features crate names: 1; features the platform lists as carrying released declarations: 3",
            "named features that carry released declarations (used through the feature only, never the build switch): AudioContext");
    }

    [Fact]
    public void ReleasedWebSysFeatures_reports_none_when_no_named_feature_is_released()
    {
        //Act
        var result = PlatformCheck.ReleasedWebSysFeatures(Crate, "crate", new[] { "WakeLock" }, PlatformVersion);

        //Assert
        result.Passed.Should().BeTrue();
        result.Notes[1].Should().Be("none of the features it names carries a released declaration");
    }

    [Fact]
    public void ReleasedWebSysFeatures_of_the_referenced_platform_lists_the_gamepad_rumble_and_wake_lock_features()
    {
        //Act
        var released = PlatformRelease.ReleasedWebSysFeatures;

        //Assert
        released.Should().Contain("GamepadHapticActuator");
        released.Should().Contain("WakeLock");
    }
}
