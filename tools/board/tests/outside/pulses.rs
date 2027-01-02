/// Everything that is connected to the chip. Made from "board.toml".
#[allow(dead_code)]
pub struct Board {
    /// SDA on GPIO21, SCL on GPIO22 (line 5).
    pub i2c0: ::auris::wiring::I2cBus,
    /// For auris-pwm-led, on GPIO25 (line 9).
    pub lamp: self::lamp::Device,
    /// For auris-ws2812, on GPIO27 (line 15).
    pub row: self::row::Device,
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
            lamp: self::lamp::Device {
                output: ::auris::wiring::PwmOutput::new(const { ::auris::wiring::__pin(25) }, 0, 0, 1000, true),
            },
            row: self::row::Device {
                data: ::auris::wiring::BitPulses::new(const { ::auris::wiring::__pin(27) }),
            },
        })
    }
}

/// The pins that the board file names, with their numbers.
#[allow(dead_code)]
pub const PINS: &[(&str, u8)] = &[
    ("i2c0 sda", 21),
    ("i2c0 scl", 22),
    ("lamp", 25),
    ("row", 27),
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
        "lamp": "auris-pwm-led", "light.v1", "GPIO25";
        "row": "auris-ws2812", "light.color.v1", "GPIO27";
        gpio 25 => "lamp";
        gpio 27 => "row";
    }
}

/// For auris-pwm-led, on GPIO25 (line 9).
#[allow(dead_code)]
pub mod lamp {
    /// What the driver is connected to.
    #[derive(Debug)]
    pub struct Device {
        pub(super) output: ::auris::wiring::PwmOutput,
    }

    /// The driver itself, in a thread.
    pub type Part<'a> = ::auris_pwm_led::PwmLed<
        &'a mut ::auris::wiring::PwmOutput,
        ::auris::device::InThread<::auris::wiring::ThreadClock<'a>>,
    >;

    impl Device {
        /// The device for this thread, with what its class has and nothing of its part. Each call
        /// starts with a new driver, so call it once and keep the result.
        pub fn in_thread<'a>(
            &'a mut self,
            cx: &'a ::auris::ThreadCx,
        ) -> impl ::auris::device::light::v1::Light + ::auris::device::light::v1::Dim + use<'a> {
            self.part_in_thread(cx)
        }

        /// The driver itself, with all that only this part has. A program that uses it depends on the
        /// part.
        pub fn part_in_thread<'a>(&'a mut self, cx: &'a ::auris::ThreadCx) -> Part<'a> {
            ::auris_pwm_led::PwmLed::new(
                ::auris_pwm_led::Bind {
                    output: &mut self.output,
                },
                ::auris::device::InThread(::auris::wiring::ThreadClock::new(cx)),
                ::auris_pwm_led::Options {},
            )
        }

        ::auris::__if_async! {
            /// As `in_thread`, for an async task.
            pub fn in_task<'a>(&'a mut self) -> impl ::auris::device::light::v1::Light + ::auris::device::light::v1::Dim + use<'a> {
                let driver: ::auris_pwm_led::PwmLed<
                    &'a mut ::auris::wiring::PwmOutput,
                    ::auris::wiring::TaskClock,
                > = ::auris_pwm_led::PwmLed::new(
                    ::auris_pwm_led::Bind {
                        output: &mut self.output,
                    },
                    ::auris::wiring::TaskClock::__new(),
                    ::auris_pwm_led::Options {},
                );
                driver
            }
        }
    }
}

/// For auris-ws2812, on GPIO27 (line 15).
#[allow(dead_code)]
pub mod row {
    /// What the driver is connected to.
    #[derive(Debug)]
    pub struct Device {
        pub(super) data: ::auris::wiring::BitPulses,
    }

    /// The driver itself, in a thread.
    pub type Part<'a> = ::auris_ws2812::Ws2812<
        ::auris::wiring::ThreadBits<'a>,
        ::auris::device::InThread<::auris::wiring::ThreadClock<'a>>,
        2,
    >;

    impl Device {
        /// The device for this thread, with what its class has and nothing of its part. Each call
        /// starts with a new driver, so call it once and keep the result.
        pub fn in_thread<'a>(
            &'a mut self,
            cx: &'a ::auris::ThreadCx,
        ) -> impl ::auris::device::light::v1::Light + ::auris::device::light::v1::Dim + ::auris::device::light::v1::Color + use<'a> {
            ::auris::device::light::v1::AsOne::new(self.part_in_thread(cx))
        }

        /// The driver itself, with all that only this part has. A program that uses it depends on the
        /// part.
        pub fn part_in_thread<'a>(&'a mut self, cx: &'a ::auris::ThreadCx) -> Part<'a> {
            ::auris_ws2812::Ws2812::new(
                ::auris_ws2812::Bind {
                    data: self.data.in_thread(cx),
                },
                ::auris::device::InThread(::auris::wiring::ThreadClock::new(cx)),
                ::auris_ws2812::Options {
                    timing: ::auris_ws2812::Timing::Early,
                },
            )
        }

        ::auris::__if_async! {
            /// As `in_thread`, for an async task.
            pub fn in_task<'a>(&'a mut self) -> impl ::auris::device::light::v1::Light + ::auris::device::light::v1::Dim + ::auris::device::light::v1::Color + use<'a> {
                let driver: ::auris_ws2812::Ws2812<
                    ::auris::wiring::TaskBits<'a>,
                    ::auris::wiring::TaskClock,
                    2,
                > = ::auris_ws2812::Ws2812::new(
                    ::auris_ws2812::Bind {
                        data: ::auris::wiring::TaskBits::__new(&mut self.data),
                    },
                    ::auris::wiring::TaskClock::__new(),
                    ::auris_ws2812::Options {
                        timing: ::auris_ws2812::Timing::Early,
                    },
                );
                ::auris::device::light::v1::AsOne::new(driver)
            }
        }
    }
}
