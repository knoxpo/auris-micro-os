/* The border between the C code of this driver and its Rust adapter in lib.rs, which has the same
   types. Only numbers of a fixed width, opaque handles, sizes and status codes cross it. */
#ifndef AURIS_SHT3X_H
#define AURIS_SHT3X_H

#include <stdint.h>

enum {
    SHT3X_OK = 0,
    /* A function of the port has failed. The adapter knows why. */
    SHT3X_BUS = 1,
    /* The sensor's answer was damaged on the way. */
    SHT3X_CHECKSUM = 2,
    /* The sensor cannot have this address. */
    SHT3X_ADDRESS = 3,
    /* A pointer is missing, or a size is another one than here. A mistake in the adapter. */
    SHT3X_ARGUMENT = 4,
};

/* What the adapter gives. `handle` belongs to it, and only goes back to it. */
struct sht3x_port {
    void *handle;
    /* Both move exactly `length` bytes, and return 0 if that worked. */
    int32_t (*write)(void *handle, uint8_t address, const uint8_t *bytes, uint32_t length);
    int32_t (*read)(void *handle, uint8_t address, uint8_t *bytes, uint32_t length);
    /* At least so long. */
    void (*wait_ms)(void *handle, uint32_t ms);
};

struct sht3x_reading {
    /* Thousandths of a degree Celsius. */
    int32_t temperature;
    /* Thousandths of a percent of relative humidity. */
    uint32_t humidity;
};

/* Measures once, in about 16 ms. Writes `reading` only if it returns SHT3X_OK. Keeps no pointer and
   has no variables of its own, so threads can use different sensors at the same time. */
int32_t sht3x_measure(const struct sht3x_port *port, uint32_t port_size, uint8_t address,
                      struct sht3x_reading *reading, uint32_t reading_size);

#endif
