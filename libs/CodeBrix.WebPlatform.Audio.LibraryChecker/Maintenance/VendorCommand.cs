using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Platform;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker.Maintenance;

/// <summary>
/// <c>LibraryChecker revendor</c>: re-takes the Audio crate set's vendored crates under THE
/// MASTER-COPY RULE (<see cref="CrateMasters"/>). The Audio package depends on the platform only, so
/// its masters are the platform's crates - the archive of the FrontendBuilder package this tool
/// references (the release the package's Core pin names). Every crate the platform provides is
/// copied from that archive, byte for byte (the vendor folder keeps these private copies so that
/// the repository is self-contained); only lewton, ogg and any other crate the platform does not
/// provide come from crates.io (<see cref="MasterRevendor"/> says how). It needs the network only
/// for those; it is run by hand when the crate set or the platform release changes, never as part
/// of a build. <c>revendor --plan</c> shows what it would take from where, without running cargo.
/// </summary>
public sealed class VendorCommand
{
    private readonly RepositoryLayout _layout;
    private readonly TextWriter _output;
    private readonly CrateMasters _masters;

    /// <summary>
    /// Creates the command, with the platform release this tool references as the masters.
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="output">Where progress lines go.</param>
    public VendorCommand(RepositoryLayout layout, TextWriter output)
        : this(layout, output, null)
    {
    }

    /// <summary>
    /// Creates the command with given masters (for tests).
    /// </summary>
    /// <param name="layout">The repository's folders.</param>
    /// <param name="output">Where progress lines go.</param>
    /// <param name="masters">The masters; <c>null</c> reads the platform's archive beside the tool.</param>
    internal VendorCommand(RepositoryLayout layout, TextWriter output, CrateMasters masters)
    {
        ArgumentNullException.ThrowIfNull(layout);
        _layout = layout;
        _output = output ?? TextWriter.Null;
        _masters = masters;
    }

    /// <summary>
    /// The Audio crate set as a re-vendoring target: Rust/audio-crates filling Rust/vendor, every
    /// crate of its lock vendored, the platform's as private copies of the masters.
    /// </summary>
    public RevendorTarget Target()
        => new RevendorTarget("Audio", _layout.CrateSet, _layout.Vendor, _masters ?? Masters(), keepsPrivateCopies: true);

    /// <summary>The Audio package's masters: the platform's crates (the package depends on the platform only).</summary>
    public static CrateMasters Masters() => new CrateMasters(new[] { PlatformRelease.LoadMaster() });

    /// <summary>
    /// Writes what a re-vendoring would take from where (from the current lock; nothing is run).
    /// </summary>
    public void Plan()
    {
        foreach (var line in new MasterRevendor(Target(), _output).Plan().ToLines())
        {
            _output.WriteLine(line);
        }
    }

    /// <summary>
    /// Re-vendors the crate set and replaces Rust/vendor (only the crate folders that differ) and
    /// the set's Cargo.lock (only when it differs).
    /// </summary>
    /// <param name="update">True to let the crates no master provides move to their newest
    /// compatible versions; false (the default) keeps them at the lock's versions while they still
    /// meet the requirements.</param>
    /// <param name="cancellationToken">Stops cargo.</param>
    /// <exception cref="MaintenanceException">cargo failed, or the set needs a version of a platform
    /// crate the platform does not carry.</exception>
    public async Task VendorAsync(bool update = false, CancellationToken cancellationToken = default)
    {
        var target = Target();
        _output.WriteLine($"Re-vendoring the Audio crate set: the masters are {target.Masters.Describe()}; only crates no upstream package provides come from crates.io ...");
        var report = await new MasterRevendor(target, _output).RunAsync(update, cancellationToken).ConfigureAwait(false);
        foreach (var line in report.ToLines())
        {
            _output.WriteLine(line);
        }

        _output.WriteLine("Now run `LibraryChecker` (every check), read the licence files of every crate new to the set,");
        _output.WriteLine("regenerate the notices (`LibraryChecker notices --write`) and rebuild the solution.");
    }
}
