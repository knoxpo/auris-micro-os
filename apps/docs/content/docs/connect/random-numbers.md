---
description: Random numbers that are refused when no noise source is on.
branch: main
code: [ports/esp32/chip/src/random.rs]
---

# Random numbers

The ESP32 always gives numbers that look random. They only are while a noise source feeds the generator: the radio, or the ADC. Without one, somebody else could work them out. For a key, that would be fatal.

So `auris_chip_esp32::random` refuses to give numbers then.

| Function | What it does |
|---|---|
| `noise()` | Says what feeds the generator: `Off`, `Adc` or `Radio` |
| `word()` | A random number of 32 bits, or `NoNoise` |
| `fill(bytes)` | Fills a buffer. If it fails, the buffer is all zeros |
| `weak_word()` | A number that may be guessable. Good for a random delay, never for a key |

```states What feeds the generator
# * Off @ 1,0 | word and fill refuse
- Adc: AdcNoise starts
- Radio: The radio driver reports that the radio is on
# Adc @ 0,1 | A number takes about 64 µs
- Off: AdcNoise is dropped, or somebody else takes the ADC
# Radio @ 2,1 | A number takes less than 1 µs
- Off: Only a reset. The radio driver cannot switch the radio off
```

## Without the radio

```rust
// SAFETY: nothing else uses the ADCs or I2S0 while this exists, and the processor runs
// from the PLL.
let source = unsafe { AdcNoise::start() }.expect("no source is on yet");
let mut key = [0; 16];
random::fill(&mut key)?;
drop(source);
```

`AdcNoise` lets ADC2 measure the chip's own reference again and again. When it is dropped, the settings of the ADC from before come back, and I2S0 is off. Pins 36 and 39 can see a short pulse when it starts. A number takes about 64 µs this way.

`start` gives `None` if a source is already on, or if the ADC measures a voltage for the program. `AdcNoise` has to be dropped before the radio starts, because the radio needs the ADC too.

## What it can and cannot know

A source counts only if its owner has started it **and** the registers of the chip agree. So if somebody else takes the ADC, the numbers are refused from then on. The test on the ESP32 shows that.

Nothing here can measure how good the noise is, or tell real noise from numbers that only look random. No board test asks yet whether `noise()` answers `Radio` while the radio is on. The [`bluetooth` example](first-connection.md) takes the numbers for its keys from `fill` with the radio on, and an iPhone paired with it.
