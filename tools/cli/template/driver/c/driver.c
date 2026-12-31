#include "driver.h"

#include <stddef.h>

/* CHANGE: the registers and numbers from the datasheet, or call the code of the maker from here. */
static const uint8_t WHO_AM_I = 0x00;
static const uint8_t MY_PART = 0xA5;
static const uint8_t MEASURE = 0x01;
static const uint8_t RESULT = 0x02;
#define MEASURE_MS 20u

static int32_t read_register(const struct {c}_port *port, uint8_t address, const uint8_t *which,
                             uint8_t *answer, uint32_t length)
{
    if (port->write(port->handle, address, which, 1) != 0)
        return {C}_BUS;
    if (port->read(port->handle, address, answer, length) != 0)
        return {C}_BUS;
    return {C}_OK;
}

int32_t {c}_measure(const struct {c}_port *port, uint32_t port_size, uint8_t address,
                    struct {c}_reading *reading, uint32_t reading_size)
{
    if (port == NULL || port_size != sizeof *port || reading == NULL ||
        reading_size != sizeof *reading)
        return {C}_ARGUMENT;
    if (port->write == NULL || port->read == NULL || port->wait_ms == NULL)
        return {C}_ARGUMENT;

    uint8_t part = 0;
    int32_t status = read_register(port, address, &WHO_AM_I, &part, sizeof part);
    if (status != {C}_OK)
        return status;
    if (part != MY_PART)
        return {C}_WRONG_DEVICE;

    if (port->write(port->handle, address, &MEASURE, 1) != 0)
        return {C}_BUS;
    port->wait_ms(port->handle, MEASURE_MS);

    uint8_t answer[2] = {0};
    status = read_register(port, address, &RESULT, answer, sizeof answer);
    if (status != {C}_OK)
        return status;
    reading->raw = (uint32_t)answer[0] << 8 | answer[1];
    return {C}_OK;
}
