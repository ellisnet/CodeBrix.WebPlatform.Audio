using System;
using System.Collections.Generic;
using System.Linq;
using AudioDemo.Api.Contracts;
using Microsoft.AspNetCore.Http;

namespace AudioDemo.Api.Controllers;

/// <summary>
/// The requests for tracks (every path below /api/tracks) since the backend started, with their Range headers: the
/// frontend's self-test reads them (api/requests) to count the ranged reads a seek or a loop takes. Safe to use from
/// several threads at once. Kept in memory; the sample's backend runs for one sitting.
/// </summary>
public sealed class RequestLog
{
    private readonly List<SeenRequest> seen = new List<SeenRequest>();

    /// <summary>Notes a request when it is one for a track.</summary>
    /// <param name="request">The request.</param>
    /// <exception cref="ArgumentNullException"><paramref name="request"/> is null.</exception>
    public void Note(HttpRequest request)
    {
        ArgumentNullException.ThrowIfNull(request);
        string path = request.Path.Value ?? string.Empty;
        if (!path.StartsWith("/api/tracks/", StringComparison.Ordinal)) return;
        lock (seen)
        {
            seen.Add(new SeenRequest { Index = seen.Count, Path = path, Range = request.Headers.Range.ToString() });
        }
    }

    /// <summary>The requests from number <paramref name="since"/> on, in order.</summary>
    /// <param name="since">The number of the first request wanted.</param>
    /// <returns>The requests.</returns>
    public List<SeenRequest> Since(int since)
    {
        lock (seen)
        {
            return seen.Skip(Math.Max(0, since)).ToList();
        }
    }
}
