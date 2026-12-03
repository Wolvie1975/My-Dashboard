namespace MyDashboard.Core.Weather;

public interface IWeatherService
{
    Task<IReadOnlyList<WeatherForecast>> GetForecastAsync(int days, CancellationToken cancellationToken = default);
}
