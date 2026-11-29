using System.IO;
using System.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Maintenance;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Platform;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Helpers;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Maintenance;

public class VendorCommandTests
{
    [Fact]
    public void Target_is_the_audio_crate_set_with_private_copies_of_the_platform_s_crates_as_masters()
    {
        //Arrange
        var layout = RepositoryUnderTest.Find();

        //Act
        var target = new VendorCommand(layout, null).Target();

        //Assert
        target.CrateSet.Should().Be(layout.CrateSet);
        target.Vendor.Should().Be(layout.Vendor);
        target.KeepsPrivateCopies.Should().BeTrue("the repository is self-contained");
        target.Masters.Sources.Should().ContainSingle().Which.Label.Should().Be(PlatformRelease.MasterLabel);
        target.Masters.Sources[0].Location.Should().Be(Path.GetFullPath(PlatformRelease.ArchivePath));
    }

    [Fact]
    public void Plan_of_the_repository_takes_every_platform_crate_from_the_platform_and_only_the_others_from_crates_io()
    {
        //Arrange
        var layout = RepositoryUnderTest.Find();
        var target = new VendorCommand(layout, null).Target();

        //Act
        var plan = new MasterRevendor(target, null).Plan();

        //Assert
        plan.Moving.Should().BeEmpty("the lock is resolved against the platform release the tool references");
        plan.FromCratesIo.Select(p => p.Name).Should().Contain(new[] { "lewton", "ogg" });
        plan.FromCratesIo.Should().OnlyContain(p => !target.Masters.Provides(p.Name));
        plan.FromMasters.Select(p => p.Name).Should().Contain(new[] { "web-sys", "wasm-bindgen", "js-sys", "byteorder", "tinyvec" });
    }
}
