using System;
using System.Linq;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Checks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Helpers;
using SilverAssertions;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Tests.Checks;

public class FamilyCheckTests
{
    private const string Library = "src/CodeBrix.WebPlatform.Audio/CodeBrix.WebPlatform.Audio.csproj";

    private const string Tests = "tests/CodeBrix.WebPlatform.Audio.Tests/CodeBrix.WebPlatform.Audio.Tests.csproj";

    private static string Project(string references) => $"<Project Sdk=\"Microsoft.NET.Sdk\"><ItemGroup>{references}</ItemGroup></Project>";

    private static TempFolder Repository()
    {
        var folder = new TempFolder();
        folder.Write(Library, Project("<PackageReference Include=\"CodeBrix.WebPlatform.Core.ApacheLicenseForever\" Version=\"[1.0.0.1]\" />"));
        folder.Write(Tests, Project(
            "<ProjectReference Include=\"..\\..\\src\\CodeBrix.WebPlatform.Audio\\CodeBrix.WebPlatform.Audio.csproj\" />"
            + "<PackageReference Include=\"CodeBrix.WebPlatform.FrontendBuilder.ApacheLicenseForever\" Version=\"1.0.0.1\" />"
            + "<PackageReference Include=\"SilverAssertions.ApacheLicenseForever\" Version=\"1.0.0.1\" />"));
        folder.Write("src/CodeBrix.WebPlatform.Audio/Rust/codebrix-audio/Cargo.toml", "[package]\nname = \"codebrix-audio\"\n\n[dependencies]\ncodebrix-webplatform-types = \"=1.1.0\"\nogg = \"=0.8.0\"\n");
        folder.Write("src/CodeBrix.WebPlatform.Audio/Rust/audio-crates/Cargo.toml", "[package]\nname = \"codebrix-webplatform-audio-crates\"\n\n[dependencies]\nogg = \"=0.8.0\"\n");
        folder.WriteCrate("src/CodeBrix.WebPlatform.Audio/Rust/vendor", "ogg", "0.8.0");
        return folder;
    }

    [Fact]
    public void Run_passes_for_projects_that_reference_the_platform_only_and_a_crate_that_names_its_types_crate_only()
    {
        //Arrange
        using var folder = Repository();

        //Act
        var result = FamilyCheck.Run(new RepositoryLayout(folder.Path));

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
        result.Notes.Single().Should().StartWith("2 project files");
    }

    [Fact]
    public void Run_fails_for_a_package_of_another_family_member_in_any_project()
    {
        //Arrange
        using var folder = Repository();
        folder.Write("libs/Tool/CodeBrix.WebPlatform.Audio.Tool.csproj", Project("<PackageReference Include=\"CodeBrix.WebPlatform.Other.ApacheLicenseForever\" Version=\"1.0.0.1\" />"));

        //Act
        var result = FamilyCheck.Run(new RepositoryLayout(folder.Path));

        //Assert
        result.Problems.Single().Should().Contain("references the package CodeBrix.WebPlatform.Other.ApacheLicenseForever, another member");
    }

    [Fact]
    public void Run_fails_for_a_library_that_references_another_platform_package_than_core()
    {
        //Arrange
        using var folder = Repository();
        folder.Write(Library, Project("<PackageReference Include=\"CodeBrix.WebPlatform.Core.ApacheLicenseForever\" Version=\"[1.0.0.1]\" /><PackageReference Include=\"CodeBrix.WebPlatform.FrontendBuilder.ApacheLicenseForever\" Version=\"1.0.0.1\" />"));

        //Act
        var result = FamilyCheck.Run(new RepositoryLayout(folder.Path));

        //Assert
        result.Problems.Single().Should().Contain("the library references the platform's Core only");
    }

    [Fact]
    public void Run_fails_for_a_project_reference_outside_the_repository()
    {
        //Arrange
        using var folder = Repository();
        folder.Write(Tests, Project("<ProjectReference Include=\"..\\..\\..\\Elsewhere\\src\\Other\\Other.csproj\" />"));

        //Act
        var result = FamilyCheck.Run(new RepositoryLayout(folder.Path));

        //Assert
        result.Problems.Single().Should().Contain("outside this repository's own projects");
    }

    [Fact]
    public void Run_fails_for_another_family_crate_in_the_crate_the_set_or_the_vendor_folder()
    {
        //Arrange
        using var folder = Repository();
        folder.Write("src/CodeBrix.WebPlatform.Audio/Rust/codebrix-audio/Cargo.toml", "[package]\nname = \"codebrix-audio\"\n\n[dependencies]\ncodebrix-webplatform = \"=1.0.0\"\ncodebrix-other = \"=1.0.0\"\n");
        folder.Write("src/CodeBrix.WebPlatform.Audio/Rust/audio-crates/Cargo.toml", "[dependencies]\ncodebrix-webplatform-types = \"=1.1.0\"\n");
        folder.WriteCrate("src/CodeBrix.WebPlatform.Audio/Rust/vendor", "codebrix-other", "1.0.0");

        //Act
        var result = FamilyCheck.Run(new RepositoryLayout(folder.Path));

        //Assert
        result.Problems.Should().HaveCount(4);
        result.Problems.Should().Contain(p => p.Contains("] codebrix-webplatform - of the CodeBrix.WebPlatform family's crates the first-party crate names only codebrix-webplatform-types", StringComparison.Ordinal));
        result.Problems.Should().Contain(p => p.Contains("] codebrix-other - of the", StringComparison.Ordinal));
        result.Problems.Should().Contain(p => p.Contains("the crate set names no crate of the CodeBrix.WebPlatform family", StringComparison.Ordinal));
        result.Problems.Should().Contain(p => p.Contains("codebrix-other-1.0.0: a crate of the CodeBrix.WebPlatform family is vendored", StringComparison.Ordinal));
    }

    [Fact]
    public void Run_does_not_read_the_samples()
    {
        //Arrange
        using var folder = Repository();
        folder.Write("samples/Demo/Demo.csproj", Project("<PackageReference Include=\"CodeBrix.WebPlatform.Other.ApacheLicenseForever\" Version=\"1.0.0.1\" />"));

        //Act
        var result = FamilyCheck.Run(new RepositoryLayout(folder.Path));

        //Assert
        result.Passed.Should().BeTrue(result.ToText());
    }
}
