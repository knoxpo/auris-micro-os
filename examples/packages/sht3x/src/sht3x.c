/* Written for Auris. The numbers come from Sensirion's datasheet of the SHT3x-DIS: the addresses, the
   command, the longest time for it, the checksum and the two formulas. */
#include "sht3x.h"

#include <stddef.h>

/* One measurement, as exact as it can, and the sensor does not hold the clock of the bus. */
static const uint8_t MEASURE[2] = {0x24, 0x00};
/* It takes 15 ms at most. */
#define MEASURE_MS 16u

/* Of two bytes. */
static uint8_t checksum(const uint8_t *bytes)
{
    uint8_t sum = 0xFF;
    for (int i = 0; i < 2; i++) {
        sum ^= bytes[i];
        for (int bit = 0; bit < 8; bit++)
            sum = (uint8_t)(sum & 0x80 ? sum << 1 ^ 0x31 : sum << 1);
    }
    return sum;
}

static uint32_t number(const uint8_t *bytes)
{
    return (uint32_t)bytes[0] << 8 | bytes[1];
}

int32_t sht3x_measure(const struct sht3x_port *port, uint32_t port_size, uint8_t address,
                      struct sht3x_reading *reading, uint32_t reading_size)
{
    if (port == NULL || port_size != sizeof *port || reading == NULL ||
        reading_size != sizeof *reading)
        return SHT3X_ARGUMENT;
    if (port->write == NULL || port->read == NULL || port->wait_ms == NULL)
        return SHT3X_ARGUMENT;
    if (address != 0x44 && address != 0x45)
        return SHT3X_ADDRESS;

    if (port->write(port->handle, address, MEASURE, sizeof MEASURE) != 0)
        return SHT3X_BUS;
    port->wait_ms(port->handle, MEASURE_MS);
    /* Temperature and humidity, each two bytes and their checksum. */
    uint8_t answer[6] = {0};
    if (port->read(port->handle, address, answer, sizeof answer) != 0)
        return SHT3X_BUS;
    if (checksum(answer) != answer[2] || checksum(answer + 3) != answer[5])
        return SHT3X_CHECKSUM;

    /* -45 + 175 * t / 65535 and 100 * h / 65535, in thousandths and rounded. Split so that nothing
       needs more than 32 bits: 175000 is 2 * 65535 + 43930, and 100000 is 65535 + 34465. */
    uint32_t t = number(answer), h = number(answer + 3);
    reading->temperature = (int32_t)(2 * t + (43930 * t + 32767) / 65535) - 45000;
    reading->humidity = h + (34465 * h + 32767) / 65535;
    return SHT3X_OK;
}
