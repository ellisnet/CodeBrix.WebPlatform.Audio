using System;
using System.Linq;
using System.Threading.Tasks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Helpers;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests;

/// <summary>
/// Runs every LibraryChecker check against the real repository this test project lives in: the
/// vendored crates, the comparison with the platform's crates, the first-party crate, the family
/// rule, the license gate, the notices, the documents, the no-Node rule and the no-workflow rule.
/// These tests need cargo (they run it offline against the vendor folder).
/// </summary>
public class CheckRunnerTests
{
    private static RepositoryLayout Layout()
    {
        var layout = RepositoryUnderTest.Find();
        layout.Should().NotBeNull("the test project sits under the repository's tests folder");
        return layout;
    }

    [Theory]
    [InlineData("no-node")]
    [InlineData("vendor")]
    [InlineData("platform")]
    [InlineData("first-party")]
    [InlineData("family")]
    [InlineData("licenses")]
    [InlineData("notices")]
    [InlineData("documents")]
    public async Task the_repository_passes(string group)
    {
        //Act
        var results = await CheckRunner.RunAsync(Layout(), group, cancellationToken: TestContext.Current.CancellationToken);

        //Assert
        results.Should().NotBeEmpty();
        results.Where(r => !r.Passed).Select(r => r.ToText()).Should().BeEmpty();
    }

    [Fact]
    public void Groups_are_the_check_groups_in_run_order()
        => CheckRunner.Groups.Should().Equal("no-node", "vendor", "platform", "first-party", "family", "licenses", "notices", "documents");

    [Fact]
    public async Task the_first_party_group_checks_codebrix_audio()
    {
        //Act
        var results = await CheckRunner.RunAsync(Layout(), "first-party", cancellationToken: TestContext.Current.CancellationToken);

        //Assert
        results.Should().ContainSingle().Which.Name.Should().Contain("codebrix-audio is ours");
    }

    [Fact]
    public async Task the_platform_group_checks_the_strict_rule_the_binding_crates_and_the_core_pin_and_reports_the_released_web_sys_features()
    {
        //Act
        var results = await CheckRunner.RunAsync(Layout(), "platform", cancellationToken: TestContext.Current.CancellationToken);

        //Assert
        results.Select(r => r.Name).Should().HaveCount(4);
        results[0].Name.Should().StartWith("Platform: every crate the platform also carries");
        results[1].Name.Should().StartWith("Platform: the browser binding crates");
        results[2].Name.Should().StartWith("Platform: the package pins Core");
        results[3].Name.Should().StartWith("Platform: which of the platform's released web-sys features");
        results[3].Passed.Should().BeTrue(results[3].ToText());
    }

    [Fact]
    public async Task the_notices_and_documents_groups_check_the_header_and_the_root_notices()
    {
        //Act
        var notices = await CheckRunner.RunAsync(Layout(), "notices", cancellationToken: TestContext.Current.CancellationToken);
        var documents = await CheckRunner.RunAsync(Layout(), "documents", cancellationToken: TestContext.Current.CancellationToken);

        //Assert
        notices.Select(r => r.Name).Should().Equal(NoticesCheck.Name, AudioNoticesCheck.Name);
        documents.Select(r => r.Name).Should().Equal(DocumentsCheck.IndexName, DocumentsCheck.RootNoticesName);
    }

    [Fact]
    public async Task RunAsync_rejects_an_unknown_check()
    {
        //Arrange
        Func<Task> act = () => CheckRunner.RunAsync(Layout(), "patches", cancellationToken: TestContext.Current.CancellationToken);

        //Assert
        await act.Should().ThrowAsync<ArgumentException>();
    }
}
