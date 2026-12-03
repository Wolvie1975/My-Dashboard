# MyDashboard (.NET 10 / Blazor)

A .NET 10 Blazor Web App scaffold, kept alongside the Rust dashboard in this repo.

```
dotnet/
├── MyDashboard.slnx
├── src/
│   ├── MyDashboard.Core/        # Domain models + services (no UI)
│   ├── MyDashboard.Web/         # Blazor host: server-rendered + Interactive Server components
│   └── MyDashboard.Web.Client/  # WebAssembly components (Interactive Auto render mode)
└── tests/
    └── MyDashboard.Tests/       # xUnit tests for Core
```

Render mode is per-page **Interactive Auto**: components start on the server, then
switch to WebAssembly once the runtime has downloaded. Put a component in `Web.Client`
if it needs to run in the browser; otherwise keep it in `Web`.

## Commands

```sh
dotnet build
dotnet test
dotnet watch --project src/MyDashboard.Web   # run with hot reload
```

## Adding a service

1. Add the interface and implementation under `src/MyDashboard.Core/<Feature>/`.
2. Register it in `MyDashboard.Core/DependencyInjection.cs` (`AddDashboardCore`).
3. `@inject` it in a page. See `Weather.razor` + `SampleWeatherService` for the pattern.
