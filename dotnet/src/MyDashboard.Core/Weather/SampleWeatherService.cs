namespace MyDashboard.Core.Weather;

/// <summary>Generates random forecasts. Swap for a real provider later.</summary>
public sealed class SampleWeatherService(TimeProvider timeProvider) : IWeatherService
{
    private static readonly string[] Summaries =
        ["Freezing", "Bracing", "Chilly", "Cool", "Mild", "Warm", "Balmy", "Hot", "Sweltering", "Scorching"];

    public Task<IReadOnlyList<WeatherForecast>> GetForecastAsync(int days, CancellationToken cancellationToken = default)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(days);

        var today = DateOnly.FromDateTime(timeProvider.GetLocalNow().DateTime);
        IReadOnlyList<WeatherForecast> forecasts = Enumerable.Range(1, days)
            .Select(i => new WeatherForecast(
                today.AddDays(i),
                Random.Shared.Next(-20, 55),
                Summaries[Random.Shared.Next(Summaries.Length)]))
            .ToArray();

        return Task.FromResult(forecasts);
    }
}
