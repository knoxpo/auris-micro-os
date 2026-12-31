//! The long version of each check, for `auris explain`. The checks themselves are in check.rs.

pub struct Rule {
    /// Such as HW-001. From HW-101 on, they only warn.
    pub code: &'static str,
    /// What it refuses or warns about, in one line.
    pub about: &'static str,
    /// Why, and what to do.
    pub details: &'static str,
}

const fn rule(code: &'static str, about: &'static str, details: &'static str) -> Rule {
    Rule {
        code,
        about,
        details,
    }
}

pub const RULES: &[Rule] = &[
    rule(
        "HW-001",
        "An output, a bus or a pull on a pin that is only an input",
        "\
Some pins of a chip have no driver and no resistors inside. On the ESP32 these are GPIO34 to 39.
A light there would never light up, and a button would read random values without a resistor.
Move an output or a bus to another pin. For an input, write pull = \"none\" and put a resistor
on the board, or move it too.",
    ),
    rule(
        "HW-002",
        "A pin that belongs to the flash",
        "\
The module uses these pins to read the program from its flash. On the ESP32-WROOM-32 they are
GPIO6 to 11. Anything else that is connected there stops the program. Move the device.",
    ),
    rule(
        "HW-003",
        "A pin that is used twice, or by the serial console",
        "\
A pin can belong to one device or one bus line only. The serial console has two pins of its own,
because Auris prints and reads there. Devices on one I2C bus do share its pins, but they name the
bus and not the pins.",
    ),
    rule(
        "HW-004",
        "Two devices with the same address on one bus",
        "\
Both would answer at once, and the result would be neither of them. Put one on another bus, or
give it another address if its datasheet allows that.",
    ),
    rule(
        "HW-005",
        "An analog input on ADC2",
        "\
The ESP32 has two analog converters, and its radio needs the second one. No driver of Auris uses
it, so this is refused in a program without the radio too. Use a pin of ADC1: GPIO32 to 36, or 39.",
    ),
    rule(
        "HW-006",
        "Two edge interrupts in one group of pins",
        "\
This is fault 3.14 of the ESP32: edge interrupts of two pins in one group can disturb each other,
and one gets lost. The groups are GPIO0 to 31 and GPIO32 to 39. Leave out edge_interrupt for one
of the two devices, or move it to the other group.",
    ),
    rule(
        "HW-007",
        "A binding that is missing or of the wrong kind, or a pin that does not exist",
        "\
`bind` says what a device or a bus is connected to. Each driver needs its own names there, such as
input, output or bus, with a GPIO number or the name of a bus. The message says which one.",
    ),
    rule(
        "HW-008",
        "A driver, bus, address or profile that does not fit the target or the device",
        "\
The driver does not exist or does not know this chip, the chip has no such bus, the device cannot
have this address, or the profile needs more flash than the module has. The message names what
would fit.",
    ),
    rule(
        "HW-009",
        "Pull-up resistors that are too low or too high for the bus",
        "\
The lines of an I2C bus are pulled up by resistors and pulled down by the devices. If a resistor
is too low, a device may not be able to pull the line down. If it is too high, the line rises too
slowly for the speed. 4700 ohm fits a short bus. Resistors on several modules count together, and
give less than each alone. The one line of a 1-Wire bus needs 1000 to 5100 ohm.",
    ),
    rule(
        "HW-010",
        "More PWM outputs, PWM frequencies or pulse inputs than the chip has",
        "\
The ESP32 has one PWM block with eight outputs. Auris can give them four different frequencies,
and any number of outputs can share one. It can measure pulses on two pins at once. Leave out a
device, or give two outputs the same frequency_hz.",
    ),
    rule(
        "HW-101",
        "Only warns: a pin that decides how the chip starts",
        "\
The chip reads these pins when it resets, before any program runs. On the ESP32 they are GPIO0, 2,
5, 12 and 15. If a device pulls one the wrong way at that moment, the chip may wait for a download
or not start. Use another pin, or make sure that the device leaves the pin alone during a reset.",
    ),
    rule(
        "HW-102",
        "Only warns: an input that the ADC disturbs",
        "\
This is fault 3.11 of the ESP32: GPIO36 and 39 see a short false pulse when the ADC powers up. A
button there could seem to be pressed, and a bus could read a wrong bit. The warning comes only if
the board also has an analog input, or if auris.toml gives a release a signed shell, which takes
random numbers from the ADC while the radio is off. Move the input.",
    ),
    rule(
        "HW-103",
        "Only warns: a bus without pull_up_ohms",
        "\
An I2C or 1-Wire bus works only with a resistor from each line to 3.3 V. Those inside the chip are
about 45 kOhm, which is too weak. Many modules bring some. Find out, and write the value in the
board file as pull_up_ohms, so that it can be checked. See HW-009.",
    ),
];
