/// Everything that is connected to the chip. Made from "board.toml".
#[allow(dead_code)]
pub struct Board {
    /// SDA on GPIO21, SCL on GPIO22 (line 5).
    pub i2c0: ::auris::wiring::I2cBus,
    /// For auris-pwm-led, on GPIO25 (line 9).
    pub lamp: self::lamp::Device,
    /// For acme-strip, on GPIO26, GPIO34 (line 15).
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
                data: ::auris::wiring::__LowOutput(::auris::wiring::Output::new(const { ::auris::wiring::__pin(26) }, true)),
                ready: ::auris::wiring::Input::new(const { ::auris::wiring::__pin(34) }, ::auris::wiring::Pull::None),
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
    ("row data", 26),
    ("row ready", 34),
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
        "row": "acme-strip", "light.color.v1", "data GPIO26, ready GPIO34";
        gpio 25 => "lamp";
        gpio 26 => "row";
        gpio 34 => "row";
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

/// For acme-strip, on GPIO26, GPIO34 (line 15).
#[allow(dead_code)]
pub mod row {
    /// What the driver is connected to.
    #[derive(Debug)]
    pub struct Device {
        pub(super) data: ::auris::wiring::__LowOutput,
        pub(super) ready: ::auris::wiring::Input,
    }

    /// The driver itself, in a thread.
    pub type Part<'a> = ::acme_strip::Strip<
        &'a mut ::auris::wiring::__LowOutput,
        &'a mut ::auris::wiring::Input,
        ::auris::device::InThread<::auris::wiring::ThreadClock<'a>>,
        60,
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
            ::acme_strip::Strip::new(
                ::acme_strip::Bind {
                    data: &mut self.data,
                    ready: &mut self.ready,
                },
                ::auris::device::InThread(::auris::wiring::ThreadClock::new(cx)),
                ::acme_strip::Options {
                    order: ::acme_strip::Order::GreenFirst,
                    turned: true,
                    pause_us: 80,
                },
            )
        }

        ::auris::__if_async! {
            /// As `in_thread`, for an async task.
            pub fn in_task<'a>(&'a mut self) -> impl ::auris::device::light::v1::Light + ::auris::device::light::v1::Dim + ::auris::device::light::v1::Color + use<'a> {
                let driver: ::acme_strip::Strip<
                    &'a mut ::auris::wiring::__LowOutput,
                    &'a mut ::auris::wiring::Input,
                    ::auris::wiring::TaskClock,
                    60,
                    2,
                > = ::acme_strip::Strip::new(
                    ::acme_strip::Bind {
                        data: &mut self.data,
                        ready: &mut self.ready,
                    },
                    ::auris::wiring::TaskClock::__new(),
                    ::acme_strip::Options {
                        order: ::acme_strip::Order::GreenFirst,
                        turned: true,
                        pause_us: 80,
                    },
                );
                ::auris::device::light::v1::AsOne::new(driver)
            }
        }
    }
}
