using System.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Checks;

public class DocumentsCheckTests
{
    private const string Index = """
        README-INDEX
        ------------
          AGENT-README.txt
              The consumer guide.
          src/Lib/Rust/vendoring/lewton-ogg/UPGRADE-README.txt
              Upgrading lewton and ogg.
          README.md
        """;

    [Fact]
    public void Index_passes_when_every_listed_path_exists()
    {
        //Act
        var result = DocumentsCheck.Index(Index, _ => true);

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Notes.Single().Should().Be("3 paths listed");
    }

    [Fact]
    public void Index_fails_for_a_listed_path_that_does_not_exist()
    {
        //Act
        var result = DocumentsCheck.Index(Index, path => path != "src/Lib/Rust/vendoring/lewton-ogg/UPGRADE-README.txt");

        //Assert
        result.Problems.Single().Should().StartWith("README-INDEX.txt lists src/Lib/Rust/vendoring/lewton-ogg/UPGRADE-README.txt, which does not exist");
    }

    [Fact]
    public void Index_fails_when_there_is_no_index()
        => DocumentsCheck.Index(null, _ => true).Passed.Should().BeFalse();

    [Fact]
    public void RootNotices_passes_when_the_generated_notices_and_every_chosen_crate_are_named()
    {
        //Act
        var result = DocumentsCheck.RootNotices("lewton and ogg and web-sys; see\nsrc/Lib/Rust/notices/\nTHIRD-PARTY-NOTICES-AudioCrates.txt", "src/Lib/Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt", new[] { "lewton", "ogg", "web-sys" });

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
    }

    [Fact]
    public void RootNotices_fails_without_the_pointer_or_a_chosen_crate()
    {
        //Act
        var result = DocumentsCheck.RootNotices("lewton and ogg", "src/Lib/Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt", new[] { "lewton", "ogg", "js-sys" });

        //Assert
        result.Problems.Should().HaveCount(2);
        result.Problems[0].Should().Contain("does not point at src/Lib/Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt");
        result.Problems[1].Should().Contain("does not name js-sys");
    }
}
