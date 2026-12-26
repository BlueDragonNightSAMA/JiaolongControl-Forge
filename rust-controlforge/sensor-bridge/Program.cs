using System.Diagnostics;
using System.Text.Json;
using System.Text.Json.Serialization;
using LibreHardwareMonitor.Hardware;

var json = new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };
var computer = new Computer { IsCpuEnabled = true };
var opened = false;

while (true)
{
    var cycle = Stopwatch.StartNew();
    var sample = new CpuSample();
    try
    {
        if (!opened)
        {
            computer.Open();
            opened = true;
        }
        foreach (var hardware in computer.Hardware.Where(item => item.HardwareType == HardwareType.Cpu))
        {
            hardware.Update();
            Collect(hardware, sample);
            break;
        }
    }
    catch
    {
        // Individual sensor providers can be unavailable on a device.
    }

    Console.WriteLine(JsonSerializer.Serialize(sample, json));
    Console.Out.Flush();
    var remaining = 500 - (int)cycle.ElapsedMilliseconds;
    Thread.Sleep(Math.Max(50, remaining));
}

static void Collect(IHardware hardware, CpuSample sample)
{
    var coreVids = new List<double>();
    double? vcore = null;
    double? tctl = null;
    double? tdie = null;
    double maxTemperature = 0;
    double averageClock = 0;
    double coreClockSum = 0;
    var coreClockCount = 0;

    foreach (var sensor in hardware.Sensors)
    {
        if (sensor.Value is not { } value)
            continue;

        switch (sensor.SensorType)
        {
            case SensorType.Load when sensor.Name == "CPU Total":
                sample.CpuUsagePercent = value;
                break;
            case SensorType.Clock:
                if (sensor.Name == "Cores (Average)")
                    averageClock = value;
                else if (!sensor.Name.Contains("Effective") && sensor.Name.StartsWith("Core #"))
                {
                    coreClockSum += value;
                    coreClockCount++;
                }
                break;
            case SensorType.Voltage:
                if (sensor.Name.Contains("Vcore"))
                    vcore ??= value;
                else if (sensor.Name.Contains("VID"))
                    coreVids.Add(value);
                break;
            case SensorType.Temperature when value > 0:
                if (sensor.Name.Contains("Tctl/Tdie"))
                    tctl ??= value;
                else if (sensor.Name.Contains("Tdie"))
                    tdie ??= value;
                maxTemperature = Math.Max(maxTemperature, value);
                break;
            case SensorType.Power when sensor.Name == "Package":
                sample.CpuPackagePowerWatts = value;
                break;
        }
    }

    sample.CpuVoltageV = vcore ?? (coreVids.Count > 0 ? coreVids.Average() : null);
    sample.CpuTemperatureC = tctl ?? tdie ?? (maxTemperature > 0 ? maxTemperature : null);
    var clock = averageClock > 0 ? averageClock : (coreClockCount > 0 ? coreClockSum / coreClockCount : 0);
    sample.CpuFrequencyMhz = clock > 0 ? clock : null;
}

sealed class CpuSample
{
    [JsonPropertyName("cpu_usage_percent")] public double? CpuUsagePercent { get; set; }
    [JsonPropertyName("cpu_frequency_mhz")] public double? CpuFrequencyMhz { get; set; }
    [JsonPropertyName("cpu_temperature_c")] public double? CpuTemperatureC { get; set; }
    [JsonPropertyName("cpu_voltage_v")] public double? CpuVoltageV { get; set; }
    [JsonPropertyName("cpu_package_power_watts")] public double? CpuPackagePowerWatts { get; set; }
}
