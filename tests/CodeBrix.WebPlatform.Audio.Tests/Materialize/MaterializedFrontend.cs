using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using CodeBrix.WebPlatform.FrontendBuilder;
using CodeBrix.WebPlatform.FrontendBuilder.Crates;
using CodeBrix.WebPlatform.FrontendBuilder.SharedCrate;
using Xunit;

namespace CodeBrix.WebPlatform.Audio.Tests.Materialize;

/// <summary>
/// ONE frontend, materialized for real by the platform's <see cref="PlatformFrontend.MaterializeAsync"/>
/// with this package's bundle registered (<see cref="AudioCrates.Register"/>), in a temporary
/// folder: a Cargo.toml that names the platform's shared crate and the first-party crate
/// <c>codebrix-audio</c> at its version, and a main.rs (Materialize/frontend-main.rs) that uses the
/// crate's public API; the client is read from the fixture backend. The platform's crates archive
/// comes from the FrontendBuilder package (beside the test assembly, as beside a build program);
/// this package's archive from the Audio project's output. Created once for the collection
/// <see cref="MaterializeCollection"/>.
/// </summary>
public sealed class MaterializedFrontend : IAsyncLifetime
{
    /// <summary>The temporary folder that holds the frontend; deleted afterwards.</summary>
    public string Folder { get; } = Path.Combine(Path.GetTempPath(), "audio-materialize-tests-" + Guid.NewGuid().ToString("N"));

    /// <summary>The frontend folder.</summary>
    public string FrontendDirectory => Path.Combine(Folder, "frontend");

    /// <summary>The version of the first-party crate codebrix-audio (from its Cargo.toml).</summary>
    public string FirstPartyCrateVersion { get; private set; }

    /// <summary>
    /// True when codebrix-audio names the platform's browser-free types crate
    /// (<c>codebrix-webplatform-types</c>) among its dependencies.
    /// </summary>
    public bool NamesTypesCrate { get; private set; }

    /// <summary>The options the frontend was materialized with.</summary>
    public PlatformFrontendOptions Options { get; private set; }

    /// <summary>The builder; a test may materialize again with it.</summary>
    public PlatformFrontend Frontend { get; private set; }

    /// <summary>The result of the first Materialize.</summary>
    public MaterializeResult First { get; private set; }

    /// <summary>How long the first Materialize took.</summary>
    public TimeSpan FirstDuration { get; private set; }

    /// <summary>
    /// Why nothing was materialized: the Audio archive holds no vendored crate (a build without
    /// Rust/vendor), so a frontend could not resolve. <c>null</c> when the frontend was
    /// materialized.
    /// </summary>
    public string NoCratesReason { get; private set; }

    /// <summary>What the frontend build wrote to its output.</summary>
    public StringWriter Log { get; } = new StringWriter();

    /// <summary>The fixture backend, built beside the test assembly.</summary>
    public static string SampleBackendAssembly => Path.Combine(AppContext.BaseDirectory, "CodeBrix.WebPlatform.Audio.Tests.SampleBackend.dll");

    /// <summary>The first-party crate's Cargo.toml, copied beside the test assembly by the project file.</summary>
    public static string FirstPartyManifest => Path.Combine(AppContext.BaseDirectory, "codebrix-audio", "Cargo.toml");

    /// <summary>The test frontend's main.rs, copied beside the test assembly by the project file.</summary>
    public static string FrontendMain => Path.Combine(AppContext.BaseDirectory, "Materialize", "frontend-main.rs");

    /// <inheritdoc />
    public async ValueTask InitializeAsync()
    {
        var firstParty = File.ReadAllText(FirstPartyManifest);
        FirstPartyCrateVersion = Regex.Match(firstParty, @"(?m)^version\s*=\s*""([^""]+)""").Groups[1].Value;
        if (FirstPartyCrateVersion.Length == 0)
        {
            throw new InvalidOperationException($"The Cargo.toml of codebrix-audio ({FirstPartyManifest}) names no version on a line of its own; write it so.");
        }

        NamesTypesCrate = Regex.IsMatch(firstParty, @"(?m)^" + Regex.Escape(SharedRustCrate.TypesCrateName) + @"\s*=");
        Directory.CreateDirectory(Path.Combine(FrontendDirectory, "src"));
        File.WriteAllText(Path.Combine(FrontendDirectory, "Cargo.toml"),
            "[package]\nname = \"audio-test-frontend\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n"
            + "[dependencies]\ncodebrix-webplatform = { path = \"platform/codebrix-webplatform\" }\n"
            + "codebrix-audio = \"" + FirstPartyCrateVersion + "\"\n");
        File.Copy(FrontendMain, Path.Combine(FrontendDirectory, "src", "main.rs"));

        using (var archive = ZipFile.OpenRead(AudioCrates.GetArchivePath()))
        {
            if (!archive.Entries.Any(e => e.FullName.StartsWith("lewton-", StringComparison.Ordinal)))
            {
                NoCratesReason = "The Audio archive holds no vendored crate: src/CodeBrix.WebPlatform.Audio/Rust/vendor is empty or missing, so a frontend cannot resolve.";
                return;
            }
        }

        AudioCrates.Register();
        Options = new PlatformFrontendOptions
        {
            FrontendDirectory = FrontendDirectory,
            BackendAssemblyPath = SampleBackendAssembly,
            CrateMode = CrateMode.PlatformCratesOnly,
            Output = Log,
        };
        Frontend = new PlatformFrontend(Options);
        var watch = Stopwatch.StartNew();
        First = await Frontend.MaterializeAsync(TestContext.Current.CancellationToken);
        FirstDuration = watch.Elapsed;
    }

    /// <inheritdoc />
    public ValueTask DisposeAsync()
    {
        if (Directory.Exists(Folder))
        {
            Directory.Delete(Folder, recursive: true);
        }

        return ValueTask.CompletedTask;
    }
}
