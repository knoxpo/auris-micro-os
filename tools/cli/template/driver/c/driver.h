/* The border between the C code and its adapter in lib.rs, which has the same types. Only numbers of a
   fixed width, pointers and sizes cross it. */
#ifndef {C}_H
#define {C}_H

#include <stdint.h>

enum {
    {C}_OK = 0,
    /* A function of the port has failed. The adapter knows why. */
    {C}_BUS = 1,
    /* Another part has this address. */
    {C}_WRONG_DEVICE = 2,
    /* A pointer is missing, or a size is another one than here. A mistake in the adapter. */
    {C}_ARGUMENT = 3,
};

/* What the adapter gives. `handle` belongs to it, and only goes back to it. */
struct {c}_port {
    void *handle;
    /* Both move exactly `length` bytes, and return 0 if that worked. */
    int32_t (*write)(void *handle, uint8_t address, const uint8_t *bytes, uint32_t length);
    int32_t (*read)(void *handle, uint8_t address, uint8_t *bytes, uint32_t length);
    /* At least so long. */
    void (*wait_ms)(void *handle, uint32_t ms);
};

/* CHANGE: what your part measures, with the unit in the name. */
struct {c}_reading {
    uint32_t raw;
};

/* Measures once. Writes `reading` only if it returns {C}_OK. Keeps no pointer and has no variables of its
   own, so threads can use different parts at the same time. */
int32_t {c}_measure(const struct {c}_port *port, uint32_t port_size, uint8_t address,
                    struct {c}_reading *reading, uint32_t reading_size);

#endif
