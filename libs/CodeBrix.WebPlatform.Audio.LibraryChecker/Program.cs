using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using CodeBrix.WebPlatform.Audio.LibraryChecker.Maintenance;

namespace CodeBrix.WebPlatform.Audio.LibraryChecker;

/// <summary>
/// The LibraryChecker command line: the maintainer tool of the CodeBrix.WebPlatform.Audio repository.
/// </summary>
public static class Program
{
    private const string Usage = """
        LibraryChecker - the maintainer gate of the CodeBrix.WebPlatform.Audio repository. It checks what
        the repository holds outside samples/; it is not published and is no part of any package.

        Usage:  LibraryChecker [<check>] [--write] [--root <repository root>]
                LibraryChecker revendor [--plan] [--update]

        Checks:
          all          every check below (the default)
          no-node      no package.json, node_modules or JavaScript of ours outside samples/
          vendor       the vendored crates are untouched and are exactly the crate set's derived set;
                       git hides no vendored file; no GitHub workflow files
          platform     every vendored crate the platform also carries is at the platform's version with
                       the same content (the strict rule); the browser binding crates are named by the
                       first-party crate and the crate set at the platform's versions and vendored; the
                       package pins Core to that platform version; and a report (never a failure) of
                       which of the platform's released web-sys features the first-party crate names
          first-party  the first-party crate codebrix-audio: ours (Apache-2.0, not published), every
                       dependency at an exact version the vendored or the platform's crates carry, the
                       platform's types crate at the version the referenced FrontendBuilder carries
          family       the package and its crate name no other member of the CodeBrix.WebPlatform
                       family, only the platform
          licenses     every crate's license is on the allowlist for its tier
          notices      the generated notices are up to date (--write regenerates them); the header
                       states the crate is ours and names the crates chosen by name; they are packed
          documents    every path README-INDEX.txt lists exists; THIRD-PARTY-NOTICES.txt points at the
                       generated notices and names the crates chosen by name

        Maintenance (not a check):
          revendor     re-take the vendored crates under the master-copy rule: every crate the platform
                       provides is copied from the platform's crate archive (its master); only crates
                       no upstream package provides are fetched from crates.io (needs the network for
                       those). Crates no master provides keep their locked versions unless --update
          revendor --plan
                       show what a re-vendoring would take from where (from the current lock; runs
                       nothing, changes nothing)

        Exit code 0 when every check passes, 1 when one fails, 2 for a usage error.
        """;

    /// <summary>
    /// Runs the tool.
    /// </summary>
    /// <param name="args">The command-line arguments.</param>
    /// <returns>0 when every check passed, 1 when one failed, 2 for a usage error.</returns>
    public static async Task<int> Main(string[] args)
    {
        var group = "all";
        var write = false;
        var plan = false;
        var update = false;
        string root = null;
        for (var i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "-h" or "--help":
                    Console.WriteLine(Usage);
                    return 0;
                case "--write":
                    write = true;
                    break;
                case "--plan":
                    plan = true;
                    break;
                case "--update":
                    update = true;
                    break;
                case "--root" when i + 1 < args.Length:
                    root = args[++i];
                    break;
                default:
                    if (args[i].StartsWith('-') || group != "all")
                    {
                        Console.Error.WriteLine($"Unexpected argument '{args[i]}'.{Environment.NewLine}{Environment.NewLine}{Usage}");
                        return 2;
                    }

                    group = args[i];
                    break;
            }
        }

        var layout = root != null
            ? (RepositoryLayout.IsRoot(root) ? new RepositoryLayout(root) : null)
            : RepositoryLayout.Find(Directory.GetCurrentDirectory()) ?? RepositoryLayout.Find(AppContext.BaseDirectory);
        if (layout == null)
        {
            Console.Error.WriteLine($"The CodeBrix.WebPlatform.Audio repository root (the folder with {RepositoryLayout.SolutionFile} and {RepositoryLayout.MarkerFile}) was not found. Run from inside it or pass --root.");
            return 2;
        }

        using var cancellation = new CancellationTokenSource();
        Console.CancelKeyPress += (_, e) =>
        {
            e.Cancel = true;
            cancellation.Cancel();
        };

        try
        {
            if (string.Equals(group, "revendor", StringComparison.OrdinalIgnoreCase))
            {
                var command = new VendorCommand(layout, Console.Out);
                if (plan)
                {
                    command.Plan();
                }
                else
                {
                    await command.VendorAsync(update, cancellation.Token).ConfigureAwait(false);
                }

                return 0;
            }

            if (plan || update)
            {
                Console.Error.WriteLine($"--plan and --update go with revendor only.{Environment.NewLine}{Environment.NewLine}{Usage}");
                return 2;
            }

            var results = await CheckRunner.RunAsync(layout, group, write, cancellation.Token).ConfigureAwait(false);
            foreach (var result in results)
            {
                Console.WriteLine(result.ToText());
            }

            var failed = results.Count(r => !r.Passed);
            Console.WriteLine();
            Console.WriteLine(failed == 0 ? $"All {results.Count} checks passed." : $"{failed} of {results.Count} checks FAILED.");
            return failed == 0 ? 0 : 1;
        }
        catch (ArgumentException exception)
        {
            Console.Error.WriteLine(exception.Message);
            return 2;
        }
        catch (MaintenanceException exception)
        {
            Console.Error.WriteLine("FAILED: " + exception.Message);
            return 1;
        }
        catch (OperationCanceledException)
        {
            Console.Error.WriteLine("Cancelled.");
            return 1;
        }
        catch (Exception exception) when (exception is IOException or InvalidDataException or CodeBrix.RustTools.RustToolsException)
        {
            Console.Error.WriteLine("LibraryChecker could not run: " + exception.Message);
            return 1;
        }
    }
}
