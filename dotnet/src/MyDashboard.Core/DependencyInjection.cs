using Microsoft.Extensions.DependencyInjection;
using MyDashboard.Core.Weather;

namespace MyDashboard.Core;

public static class DependencyInjection
{
    public static IServiceCollection AddDashboardCore(this IServiceCollection services)
    {
        services.AddSingleton(TimeProvider.System);
        services.AddSingleton<IWeatherService, SampleWeatherService>();
        return services;
    }
}
