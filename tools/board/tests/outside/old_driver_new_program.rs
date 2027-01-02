/// Everything that is connected to the chip. Made from "board.toml".
#[allow(dead_code)]
pub struct Board {
    /// SDA on GPIO21, SCL on GPIO22 (line 5).
    pub i2c0: ::auris::wiring::I2cBus,
    /// For old-sensor, on i2c0 (line 9).
    pub room: self::room::Device,
}

impl Board {
    /// Sets up the pins, with every output switched off, and hands out the board. Only the first
    /// call gets it. The pins of I2C, SPI, 1-Wire and analog inputs are set up at their first use.
    pub fn take() -> ::core::option::Option<Self> {
        static TAKEN: ::core::sync::atomic::AtomicBool =
            ::core::sync::atomic::AtomicBool::new(false);
        if TAKEN.swap(true, ::core::sync::atomic::Ordering::AcqRel) {
            return ::core::option::Option::None;
        }
        let i2c0 = const {
            let (sda, scl) = (::auris::wiring::__pin(21), ::auris::wiring::__pin(22));
            ::auris::wiring::__i2c_bus(0, sda, scl, 100000)
        };
        ::core::option::Option::Some(Self {
            i2c0,
            room: self::room::Device {
                bus: i2c0,
            },
        })
    }
}

/// The pins that the board file names, with their numbers.
#[allow(dead_code)]
pub const PINS: &[(&str, u8)] = &[
    ("i2c0 sda", 21),
    ("i2c0 scl", 22),
];

::auris::__if_shell! {
    /// Shows the pins of the board file, and changes none
    #[allow(dead_code)]
    #[::auris::command]
    pub fn pins(_: &::auris::ThreadCx, out: &mut ::auris::shell::Out) -> ::auris::shell::Result {
        ::auris::shell::__pins(out, PINS)
    }
}

::auris::__if_shell! {
    // Each device with its driver, its class and where it is connected, and then the device of each pin.
    ::auris::__devices! {
        "room": "old-sensor", "sensor.light.v2", "i2c0";
    }
}

/// For old-sensor, on i2c0 (line 9).
#[allow(dead_code)]
pub mod room {
    /// What the driver is connected to.
    #[derive(Debug)]
    pub struct Device {
        pub(super) bus: ::auris::wiring::I2cBus,
    }

    /// The driver itself, in a thread.
    pub type Part<'a> = ::old_sensor::OldSensor<
        ::auris::device::InThread<::auris::wiring::ThreadBus<'a>>,
        ::auris::device::InThread<::auris::wiring::ThreadClock<'a>>,
    >;

    impl Device {
        /// The device for this thread, with what its class has and nothing of its part. Each call
        /// starts with a new driver, so call it once and keep the result.
        pub fn in_thread<'a>(
            &'a mut self,
            cx: &'a ::auris::ThreadCx,
        ) -> impl ::auris::device::light_sensor::v1::LightSensor + ::auris::device::light_sensor::v1::ContinuousLight + ::auris::device::light_sensor::v2::LightSensor + use<'a> {
            ::auris::device::light_sensor::v2::FromV1(self.part_in_thread(cx))
        }

        /// The driver itself, with all that only this part has. A program that uses it depends on the
        /// part.
        pub fn part_in_thread<'a>(&'a mut self, cx: &'a ::auris::ThreadCx) -> Part<'a> {
            ::old_sensor::OldSensor::new(
                ::old_sensor::Bind {
                    bus: ::auris::device::InThread(self.bus.in_thread(cx)),
                },
                ::auris::device::InThread(::auris::wiring::ThreadClock::new(cx)),
                ::old_sensor::Options {
                    address: 0x23,
                },
            )
        }

        ::auris::__if_async! {
            /// As `in_thread`, for an async task.
            pub fn in_task<'a>(&'a mut self) -> impl ::auris::device::light_sensor::v1::LightSensor + ::auris::device::light_sensor::v1::ContinuousLight + ::auris::device::light_sensor::v2::LightSensor + use<'a> {
                let driver: ::old_sensor::OldSensor<
                    ::auris::wiring::TaskBus,
                    ::auris::wiring::TaskClock,
                > = ::old_sensor::OldSensor::new(
                    ::old_sensor::Bind {
                        bus: ::auris::wiring::TaskBus::__new(self.bus),
                    },
                    ::auris::wiring::TaskClock::__new(),
                    ::old_sensor::Options {
                        address: 0x23,
                    },
                );
                ::auris::device::light_sensor::v2::FromV1(driver)
            }
        }
    }
}
