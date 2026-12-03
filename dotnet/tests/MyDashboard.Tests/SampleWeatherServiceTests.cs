using MyDashboard.Core.Weather;

namespace MyDashboard.Tests;

public class SampleWeatherServiceTests
{
    private readonly SampleWeatherService _service = new(TimeProvider.System);

    [Fact]
    public async Task Returns_requested_number_of_consecutive_days()
    {
        var forecasts = await _service.GetForecastAsync(5);

        Assert.Equal(5, forecasts.Count);
        var today = DateOnly.FromDateTime(DateTime.Now);
        Assert.Equal(Enumerable.Range(1, 5).Select(today.AddDays), forecasts.Select(f => f.Date));
    }

    [Fact]
    public async Task Rejects_negative_days()
    {
        await Assert.ThrowsAsync<ArgumentOutOfRangeException>(() => _service.GetForecastAsync(-1));
    }

    [Theory]
    [InlineData(0, 32)]
    [InlineData(100, 211)]
    public void Converts_celsius_to_fahrenheit(int c, int f)
    {
        Assert.Equal(f, new WeatherForecast(default, c, null).TemperatureF);
    }
}
