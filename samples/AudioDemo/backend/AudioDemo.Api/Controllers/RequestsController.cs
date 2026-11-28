using System.Collections.Generic;
using AudioDemo.Api.Contracts;
using Microsoft.AspNetCore.Authorization;
using Microsoft.AspNetCore.Mvc;

namespace AudioDemo.Api.Controllers;

/// <summary>The log of the track requests (RequestLog), for the frontend's self-test.</summary>
[ApiController]
[AllowAnonymous]
[Route("api/requests")]
public sealed class RequestsController : ControllerBase
{
    private readonly RequestLog log;

    /// <summary>Creates the controller.</summary>
    /// <param name="log">The request log (one for the backend).</param>
    public RequestsController(RequestLog log)
    {
        this.log = log;
    }

    /// <summary>The track requests from number <paramref name="since"/> on, in order.</summary>
    /// <param name="since">The number of the first request wanted (0 for all).</param>
    /// <returns>The requests.</returns>
    [HttpGet]
    public List<SeenRequest> Requests([FromQuery] int since) => log.Since(since);
}
