use auris::device::{
    Error, Reading,
    climate::v1::ClimateSensor,
    distance::v1::DistanceSensor,
    humidity::v1::HumiditySensor,
    light::v1::{Color, Dim, Light, Lights},
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
    temperature::v1::TemperatureSensor,
};

struct Lamp;
impl Light for Lamp {
    async fn turn(&mut self, _: bool) -> Result<(), Error> { Ok(()) }
    fn is_on(&self) -> Option<bool> { None }
}

struct Eye;
impl LightSensor for Eye {
    fn light_limits(&self) -> LightLimits { todo!() }
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> { todo!() }
}

fn light(_: impl Light) {}
fn dim(_: impl Light + Dim) {}
fn color(_: impl Light + Color) {}
fn row(_: impl Lights) {}
fn sensor(_: impl LightSensor) {}
fn continuous(_: impl LightSensor + ContinuousLight) {}
fn temperature(_: impl TemperatureSensor) {}
fn humidity(_: impl HumiditySensor) {}
fn climate(_: impl ClimateSensor) {}
fn distance(_: impl DistanceSensor) {}

fn main() {
    light(Lamp);
    sensor(Eye);
    light(Eye);
    //~ error at `Eye`: `Eye` is no light
    //~ also: this program needs a light
    //~ also: choose a driver that provides `light.v1`
    dim(Lamp);
    //~ error at `Lamp`: `Lamp` cannot be dimmed
    //~ also: this program needs a brightness
    //~ also: choose a driver that provides `light.dim.v1`
    color(Lamp);
    //~ error at `Lamp`: `Lamp` has no colour
    //~ also: this program needs a colour
    //~ also: choose a driver that provides `light.color.v1`
    row(Lamp);
    //~ error at `Lamp`: `Lamp` is not a row of lights
    //~ also: this program needs a strip or a bank of lights
    //~ also: choose a driver that provides `light.strip.v1` or `light.bank.v1`
    sensor(Lamp);
    //~ error at `Lamp`: `Lamp` is no light sensor
    //~ also: this program needs a light sensor
    //~ also: choose a driver that provides `sensor.light.v1`
    continuous(Eye);
    //~ error at `Eye`: `Eye` cannot measure light continuously
    //~ also: this program needs a continuous measurement
    //~ also: choose a driver that provides `sensor.light.continuous.v1`
    temperature(Eye);
    //~ error at `Eye`: `Eye` is no temperature sensor
    //~ also: this program needs a temperature sensor
    //~ also: choose a driver that provides `sensor.temperature.v1`
    humidity(Eye);
    //~ error at `Eye`: `Eye` is no humidity sensor
    //~ also: this program needs a humidity sensor
    //~ also: choose a driver that provides `sensor.humidity.v1`
    climate(Eye);
    //~ error at `Eye`: `Eye` does not measure temperature and humidity at once
    //~ also: this program needs both values of one moment
    //~ also: choose a driver that provides `sensor.climate.v1`
    distance(Eye);
    //~ error at `Eye`: `Eye` is no distance sensor
    //~ also: this program needs a distance sensor
    //~ also: choose a driver that provides `sensor.distance.v1`
}
