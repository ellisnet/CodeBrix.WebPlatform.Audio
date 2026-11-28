using System.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Checks;

public class AudioNoticesCheckTests
{
    private const string Header = "The crate codebrix-audio is this repository's own code (Apache-2.0). lewton (credits stb_vorbis) and ogg decode; web-sys plays.";

    private const string Project = """
        <Project>
          <ItemGroup>
            <None Include="Rust\notices\THIRD-PARTY-NOTICES-AudioCrates.txt" Pack="true" PackagePath="tools\audio-crates" />
          </ItemGroup>
        </Project>
        """;

    private static readonly string[] Chosen = { "lewton", "ogg", "web-sys" };

    private static CheckResult Check(string header, string notices, string project, bool lewtonVendored = true)
        => AudioNoticesCheck.Check(header, "header", notices, "notices", project, "project", "Rust/notices/THIRD-PARTY-NOTICES-AudioCrates.txt", Chosen, lewtonVendored);

    [Fact]
    public void Check_passes_for_a_complete_header_and_notices_that_are_packed()
    {
        //Act
        var result = Check(Header, Header + "\nPART 1\n", Project);

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Notes.Single().Should().Be("the crates chosen by name: lewton, ogg, web-sys");
    }

    [Fact]
    public void Check_fails_for_a_crate_chosen_by_name_that_the_header_does_not_name()
    {
        //Act
        var result = Check(Header.Replace("web-sys plays.", "web-sys-x plays."), Header, Project);

        //Assert
        result.Problems.Single().Should().Be("header does not name web-sys, which the crate set chooses by name; the header says what each crate chosen by name is for");
    }

    [Fact]
    public void Check_fails_without_the_own_code_statement_or_the_stb_vorbis_credit()
    {
        //Act
        var result = Check("lewton ogg web-sys", Header, Project);

        //Assert
        result.Problems.Should().HaveCount(3);
        result.Problems.Should().Contain(p => p.StartsWith("header does not say \"codebrix-audio\""));
        result.Problems.Should().Contain(p => p.StartsWith("header does not say \"Apache-2.0\""));
        result.Problems.Should().Contain(p => p.StartsWith("header does not credit stb_vorbis"));
    }

    [Fact]
    public void Check_asks_for_the_stb_vorbis_credit_only_while_lewton_is_vendored()
        => Check(Header.Replace("(credits stb_vorbis)", string.Empty), Header.Replace("(credits stb_vorbis)", string.Empty), Project, lewtonVendored: false).Passed.Should().BeTrue();

    [Fact]
    public void Check_fails_for_missing_files_and_notices_that_are_not_packed()
    {
        //Act
        var result = Check(null, null, "<Project />");

        //Assert
        result.Problems.Should().HaveCount(3);
        result.Problems[0].Should().StartWith("header does not exist");
        result.Problems[1].Should().StartWith("notices does not exist").And.Contain("notices --write");
        result.Problems[2].Should().StartWith("project does not pack");
    }
}
