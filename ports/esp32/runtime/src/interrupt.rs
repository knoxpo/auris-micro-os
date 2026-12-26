//! Interrupts of level 1 to 3: connects handlers, calls them, and switches threads on the way
//! out.
//!
//! The entry code saves the registers of the interrupted code in a [`Frame`] on its own stack.
//! Handlers then run on one stack that they all share, so a thread only needs room for one frame.
//! A handler can be interrupted by a higher level. Floating point is off in handlers: using it
//! there is an exception.
//!
//! The function given to [`set_switch`] chooses the thread to go on with. It gets what the thread
//! that stops has left on its stack, and returns what the next one has left. There are two ways to
//! get there, and a thread that stopped in one way can go on in the other:
//!
//! - When the last handler returns to a thread, and [`request_switch`] was called. The thread can be
//!   anywhere, so it leaves all its registers, in a [`Frame`].
//! - When a thread calls [`switch_now`]. To the compiler that is an ordinary call, which may change
//!   most registers. So the thread leaves only a few words, and this takes far less time.
//!
//! The way in and out is in RAM. A handler that is in RAM too, with all that it calls and reads,
//! can also run while flash is written. [`hold_flash_handlers`] keeps the others waiting, and the
//! kernel's flash windows use it.

use core::{
    arch::{asm, global_asm},
    mem::{offset_of, transmute},
    sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use auris_chip_esp32::{
    cpu,
    interrupt::{LINES, PERIPHERAL_LINES, RADIO_LINES, Source},
};

/// The state of interrupted code. All zeros is a valid frame, but not a useful one.
#[repr(C)]
pub struct Frame {
    /// a0 to a15.
    pub registers: [u32; 16],
    /// The next instruction.
    pub at: u32,
    /// The processor state register.
    pub state: u32,
    /// What handlers may change: shift amount, hardware loop, compare value for atomic
    /// operations, the accumulator, which coprocessors are on, and the boolean registers.
    special: [u32; 9],
    /// What handlers leave alone, so only a switch fills this in: the multiplier's registers, the
    /// thread pointer, and floating point.
    switched: [u32; 26],
}

/// The entry code moves the stack by this much. The 16 bytes at the top belong to the caller of
/// the interrupted function.
const FRAME_ROOM: usize = 256;
const _: () = assert!(size_of::<Frame>() + 16 <= FRAME_ROOM);

const STACK_SIZE: usize = 4096;
#[repr(C, align(64))]
struct Stack(core::cell::UnsafeCell<[u8; STACK_SIZE]>);
// SAFETY: only the entry code uses it.
unsafe impl Sync for Stack {}
static STACK: Stack = Stack(core::cell::UnsafeCell::new([0; STACK_SIZE]));

/// Where the stack for handlers ends.
pub(crate) fn stack_bottom() -> usize {
    STACK.0.get() as usize
}

/// How much of the stack for handlers was never used, in bytes. For tests: it takes a while.
pub fn stack_unused() -> usize {
    let words = STACK.0.get().cast::<u32>();
    // The runtime has cleared it at the start.
    (0..STACK_SIZE / 4)
        // SAFETY: inside the stack. A handler that runs meanwhile can only make the count stale.
        .take_while(|&i| unsafe { words.add(i).read_volatile() } == 0)
        .count()
        * 4
}

/// The handler of each line, as a `fn()`, or 0.
static HANDLERS: [AtomicUsize; 32] = [const { AtomicUsize::new(0) }; 32];
/// The lines whose handler is in RAM.
static IN_RAM: AtomicU32 = AtomicU32::new(0);

/// The line for [`request_switch`], at level 1, and its source.
const SWITCH_LINE: u32 = 0;
const SWITCH: Source = Source::SOFTWARE[0];
/// Takes and returns what a waiting thread has left: the address of its [`Frame`], or, if the lowest
/// bit is set, of the few words that `auris_switch_now` saves.
type Switch = unsafe extern "C" fn(*mut Frame) -> *mut Frame;
static SWITCH_TO: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    One = 1,
    Two = 2,
    Three = 3,
}

/// Calls `handler` at this level whenever `source` interrupts. The handler must clear the
/// interrupt at its source, or it runs again and again. Lines of the same level are served from
/// the lowest up, in the order of these calls.
///
/// # Panics
/// If all lines of that level are taken: 9 of level 1, 3 of level 2 and 2 of level 3.
pub fn connect(source: Source, level: Level, handler: fn()) {
    let all = LINES[level as usize - 1] & PERIPHERAL_LINES & !RADIO_LINES & !(1 << SWITCH_LINE);
    cpu::masked(|| {
        let line = (0..32)
            .find(|&line| all & 1 << line != 0 && HANDLERS[line].load(Relaxed) == 0)
            .expect("no interrupt line left at this level");
        set_handler(line, handler);
        // SAFETY: the line was free and now has a handler.
        unsafe { source.connect(line as u32) };
        enable(1 << line);
    });
}

/// Sets the handler of one line, without a source and without enabling it. For the radio driver,
/// whose library names its lines itself. Everything else uses [`connect`].
///
/// # Panics
/// If there is no such line.
pub fn set_handler(line: usize, handler: fn()) {
    let address = handler as usize;
    let in_ram = (0x4008_0000..0x400A_0000).contains(&address);
    cpu::masked(|| {
        HANDLERS[line].store(address, Relaxed);
        let others = IN_RAM.load(Relaxed) & !(1 << line);
        IN_RAM.store(others | u32::from(in_ram) << line, Relaxed);
    });
}

/// Lets these lines interrupt, one bit each. One without a handler ends in a report.
pub fn enable(lines: u32) {
    // SAFETY: a line without a handler does no harm, see above.
    cpu::masked(|| unsafe { write_enabled(enabled() | lines) });
}

/// Keeps these lines waiting.
pub fn disable(lines: u32) {
    // SAFETY: only delays interrupts.
    cpu::masked(|| unsafe { write_enabled(enabled() & !lines) });
}

/// Keeps every handler that is not in RAM waiting, and thread switches too. Returns what
/// [`release_flash_handlers`] needs. Between the two, connect nothing.
pub fn hold_flash_handlers() -> u32 {
    cpu::masked(|| {
        let before = enabled();
        // SAFETY: only delays interrupts.
        unsafe { write_enabled(before & IN_RAM.load(Relaxed)) };
        before
    })
}

/// Ends [`hold_flash_handlers`]. Whatever waited comes at once.
pub fn release_flash_handlers(held: u32) {
    // SAFETY: these lines were enabled before.
    cpu::masked(|| unsafe { write_enabled(held) });
}

/// Sets the function that chooses the thread to go on with. It runs with level 1 to 3 masked, on the
/// interrupt stack or, for [`switch_now`], on the stack of the thread that stops.
///
/// # Safety
/// `switch` must return its argument, or an address that it got earlier or that [`first_frame`]
/// returned, each only once.
pub unsafe fn set_switch(switch: Switch) {
    SWITCH_TO.store(switch as usize, Relaxed);
    // SAFETY: nothing else gets this line, and `auris_interrupt` serves it.
    unsafe { SWITCH.connect(SWITCH_LINE) };
    enable(1 << SWITCH_LINE);
}

/// Asks for a switch. It happens as soon as no handler runs and no interrupt is masked, but a few
/// instructions later at the earliest. A thread can wait for that with [`switch_requested`].
#[inline(always)]
pub fn request_switch() {
    SWITCH.raise();
}

/// Whether [`request_switch`] was called and the switch has not happened yet.
#[inline(always)]
pub fn switch_requested() -> bool {
    SWITCH.is_raised()
}

/// Whether a request has arrived at the processor, which then switches as soon as interrupts are
/// allowed.
#[inline(always)]
pub fn switch_arrived() -> bool {
    arrived() & 1 << SWITCH_LINE != 0
}

/// Switches at once, without an interrupt. Returns when the switch function chooses this thread
/// again.
///
/// # Safety
/// Only in a thread, with exactly level 1 to 3 masked, and after [`set_switch`]. The code before
/// the first thread may call it too, and never goes on if the switch function forgets it.
#[inline(always)]
pub unsafe fn switch_now() {
    unsafe extern "C" {
        fn auris_switch_now();
    }
    // SAFETY: promised by the caller. It keeps every register that a function must keep.
    unsafe { auris_switch_now() };
}

/// Makes the frame of a thread that has not run yet: it starts with `entry(arg)` at the top of
/// its stack, with interrupts allowed.
///
/// # Safety
/// The caller must own the memory below `top`, enough for the thread, and `top` must be a
/// multiple of 16.
pub unsafe fn first_frame(
    top: *mut u8,
    entry: extern "C" fn(usize) -> !,
    arg: usize,
) -> *mut Frame {
    // SAFETY: the caller owns the memory. The room above the frame is for registers that calls
    // save.
    unsafe {
        let stack = top.sub(32);
        let frame = stack.sub(FRAME_ROOM).cast::<Frame>();
        frame.write_bytes(0, 1);
        (*frame).at = entry as usize as u32;
        // As if it was just called with `call4`, whose first argument is in a6.
        (*frame).state = crate::vectors::RUNNING | 1 << 16;
        (*frame).registers[1] = stack as u32;
        (*frame).registers[6] = arg as u32;
        (*frame).special[COPROCESSORS] = 1;
        frame
    }
}

/// The place in `Frame::special`.
const COPROCESSORS: usize = 7;

#[inline(always)]
fn enabled() -> u32 {
    let lines: u32;
    // SAFETY: only reads a register.
    unsafe { asm!("rsr.intenable {0}", out(reg) lines) };
    lines
}

/// # Safety
/// Each new line must have a handler, or its report must be wanted.
#[inline(always)]
unsafe fn write_enabled(lines: u32) {
    // SAFETY: promised by the caller.
    unsafe { asm!("wsr.intenable {0}", "rsync", in(reg) lines) };
}

/// The enabled lines that want to interrupt now.
#[inline(always)]
pub(crate) fn pending() -> u32 {
    arrived() & enabled()
}

#[inline(always)]
fn arrived() -> u32 {
    let lines: u32;
    // SAFETY: only reads a register.
    unsafe { asm!("rsr.interrupt {0}", out(reg) lines) };
    lines
}

/// Masks level 1 to 3, as the way out of an interrupt needs. It ends with the state of the frame.
#[inline(always)]
fn mask() {
    // SAFETY: only delays interrupts.
    unsafe { asm!("rsil {0}, 3", out(reg) _) };
}

/// Calls the handlers of `lines`, which are all lines of the level that interrupted. Returns the
/// frame to go on with, and leaves level 1 to 3 masked. Returns null if a line has no handler.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".rwtext.auris.interrupt")]
unsafe extern "C" fn auris_interrupt(lines: u32, frame: *mut Frame) -> *mut Frame {
    loop {
        let waiting = pending() & lines & !(1 << SWITCH_LINE);
        if waiting == 0 {
            break;
        }
        let line = waiting.trailing_zeros();
        let handler = match HANDLERS.get(line as usize) {
            Some(handler) => handler.load(Relaxed),
            None => 0,
        };
        if handler == 0 {
            mask();
            return core::ptr::null_mut();
        }
        // Only does something for software interrupts and edges, which stay set otherwise.
        // SAFETY: the handler for it runs next.
        unsafe { asm!("wsr.intclear {0}", "rsync", in(reg) 1 << line) };
        // SAFETY: `set_handler` stores nothing but a `fn()`.
        unsafe { transmute::<usize, fn()>(handler)() };
    }
    mask();
    // SAFETY: the entry code has just filled in the frame.
    let to_thread = unsafe { (*frame).state } & 0xF == 0;
    if to_thread && pending() & 1 << SWITCH_LINE != 0 {
        SWITCH.clear();
        // SAFETY: only `set_switch` enables this line, and it has stored a `Switch` before.
        return unsafe { transmute::<usize, Switch>(SWITCH_TO.load(Relaxed))(frame) };
    }
    frame
}

global_asm!(
    "
    // Saves what the level needs before its number and lines go to the common part. The vector
    // has put a0 in the register `a0_in`. Level 1 to 3 are masked until the common part ends.
    .macro auris_enter level, a0_in, at_in
    .global auris_interrupt_\\level
    .p2align 2
    .type auris_interrupt_\\level,@function
auris_interrupt_\\level:
    mov     a0, a1
    addmi   a1, a1, -{room}
    s32i    a0, a1, 4
    rsr.\\a0_in a0
    s32i    a0, a1, 0
    rsr.\\at_in a0
    s32i    a0, a1, {at}
    .irp    n, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    s32i    a\\n, a1, 4 * \\n
    .endr
    .endm

    // Moves one register between the processor and the frame at a1, through a2.
    .macro auris_keep name, offset
    rsr.\\name a2
    s32i    a2, a1, \\offset
    .endm
    .macro auris_bring name, offset
    l32i    a2, a1, \\offset
    wsr.\\name a2
    .endm

    // Writes the registers of all callers to their stacks. Each touch of a12 makes the processor
    // do that for the callers in the next 12 registers, and then the window moves on by as many,
    // until it is back after all 64.
    .macro auris_save_callers
    .rept   5
    mov     a12, a12
    rotw    3
    .endr
    rotw    1
    .endm

    .section .rwtext.auris_interrupts,\"ax\",@progbits
    .literal .Lauris_lines_1, {lines_1}
    .literal .Lauris_lines_2, {lines_2}
    .literal .Lauris_lines_3, {lines_3}
    .literal .Lauris_running, {running}
    .literal .Lauris_interrupt_stack_top, {stack} + {stack_size}
    .literal .Lauris_interrupt_stack_size, {stack_size}

    auris_enter 1, excsave1, epc1
    rsr.ps  a0
    addi    a0, a0, -{exception}    // the interrupt has just set this bit
    movi    a2, 1
    l32r    a3, .Lauris_lines_1
    j       .Lauris_entered

    auris_enter 2, excsave2, epc2
    rsr.eps2 a0
    movi    a2, 2
    l32r    a3, .Lauris_lines_2
    j       .Lauris_entered

    auris_enter 3, excsave3, epc3
    rsr.eps3 a0
    movi    a2, 3
    l32r    a3, .Lauris_lines_3

    // a0 is the state of the interrupted code, a1 its frame, a2 the level, a3 the lines.
.Lauris_entered:
    s32i    a0, a1, {state}
    mov     a0, a2
    auris_keep sar, {special}
    auris_keep lbeg, {special} + 4
    auris_keep lend, {special} + 8
    auris_keep lcount, {special} + 12
    auris_keep scompare1, {special} + 16
    auris_keep acclo, {special} + 20
    auris_keep acchi, {special} + 24
    auris_keep cpenable, {special} + 28
    auris_keep br, {special} + 32
    movi    a2, 0
    wsr.lcount a2               // a handler may use the same code as the interrupted loop
    wsr.cpenable a2

    // The registers from a4 on may be a caller's, so nothing may change them before
    // `auris_save_callers`, which needs the stack pointer of the interrupted code.
    l32r    a2, .Lauris_running
    addi    a2, a2, 3
    wsr.ps  a2
    rsync
    addmi   a1, a1, {room}
    auris_save_callers
    addmi   a1, a1, -{room}

    mov     a2, a0
    mov     a6, a3
    mov     a7, a1
    mov     a3, a1
    // The first interrupt moves to the interrupt stack. Others are already on it.
    l32r    a4, .Lauris_interrupt_stack_top
    l32r    a5, .Lauris_interrupt_stack_size
    sub     a4, a4, a1
    bltu    a4, a5, 1f
    l32r    a1, .Lauris_interrupt_stack_top
1:  l32r    a4, .Lauris_running
    or      a4, a4, a2
    wsr.ps  a4                  // from here on, higher levels may interrupt
    rsync
    call4   auris_interrupt

    // a6 is the frame to go on with, a3 the one from before. Level 1 to 3 are masked.
    beqz    a6, 3f
    bne     a6, a3, 1f
    j       2f
3:  j       .Lauris_no_handler
1:  movi    a2, 1
    wsr.cpenable a2
    rsync
    mov     a1, a3
    auris_keep m0, {switched}
    auris_keep m1, {switched} + 4
    auris_keep m2, {switched} + 8
    auris_keep m3, {switched} + 12
    .set    .Lauris_offset, {switched} + 16
    .irp    name, threadptr, fcr, fsr, f64r_lo, f64r_hi, f64s
    rur.\\name a2
    s32i    a2, a1, .Lauris_offset
    .set    .Lauris_offset, .Lauris_offset + 4
    .endr
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    ssi     f\\n, a1, .Lauris_offset
    .set    .Lauris_offset, .Lauris_offset + 4
    .endr

    // Goes on with the thread that has left a6. Level 1 to 3 are masked, and the registers of all
    // callers are on their stacks.
.Lauris_go_on:
    bbci    a6, 0, 1f
    // It called `auris_switch_now`. The return gets the registers of its caller from the stack.
    addi    a1, a6, -1
    l32i    a2, a1, 4
    wur.threadptr a2
    l32i    a2, a1, 8
    wur.fcr a2
    l32i    a2, a1, 12
    wur.fsr a2
    l32i    a0, a1, 0
    retw
1:  mov     a1, a6
    auris_bring m0, {switched}
    auris_bring m1, {switched} + 4
    auris_bring m2, {switched} + 8
    auris_bring m3, {switched} + 12
    .set    .Lauris_offset, {switched} + 16
    .irp    name, threadptr, fcr, fsr, f64r_lo, f64r_hi, f64s
    l32i    a2, a1, .Lauris_offset
    wur.\\name a2
    .set    .Lauris_offset, .Lauris_offset + 4
    .endr
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    lsi     f\\n, a1, .Lauris_offset
    .set    .Lauris_offset, .Lauris_offset + 4
    .endr

2:  mov     a1, a6
    auris_bring sar, {special}
    auris_bring lbeg, {special} + 4
    auris_bring lend, {special} + 8
    auris_bring lcount, {special} + 12
    auris_bring scompare1, {special} + 16
    auris_bring acclo, {special} + 20
    auris_bring acchi, {special} + 24
    auris_bring cpenable, {special} + 28
    auris_bring br, {special} + 32
    // Leaving through level 3 works for a frame of any level, because all are masked.
    auris_bring eps3, {state}
    auris_bring epc3, {at}
    rsync
    .irp    n, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    l32i    a\\n, a1, 4 * \\n
    .endr
    l32i    a1, a1, 4
    rfi     3

    // Puts everything back and reports, as if this vector had no handlers at all.
.Lauris_no_handler:
    mov     a1, a3
    l32i    a0, a1, 0
    wsr.excsave1 a0
    l32i    a0, a1, {at}
    wsr.excsave3 a0
    mov     a0, a2
    .irp    n, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    l32i    a\\n, a1, 4 * \\n
    .endr
    l32i    a1, a1, 4
    j       auris_fault
    .size auris_interrupt_1, . - auris_interrupt_1

    // Saves what a caller expects to find again: its own registers, the thread pointer, and the
    // floating point settings. The compiler keeps nothing else across a call.
    .literal .Lauris_switch_to, {switch_to}
    .global auris_switch_now
    .p2align 2
    .type auris_switch_now,@function
auris_switch_now:
    entry   a1, 32
    s32i    a0, a1, 0
    rur.threadptr a2
    s32i    a2, a1, 4
    rur.fcr a2
    s32i    a2, a1, 8
    rur.fsr a2
    s32i    a2, a1, 12
    auris_save_callers
    l32r    a2, .Lauris_switch_to
    l32i    a2, a2, 0
    addi    a6, a1, 1           // the lowest bit tells it from a frame
    callx4  a2
    j       .Lauris_go_on
    .size auris_switch_now, . - auris_switch_now
    ",
    room = const FRAME_ROOM,
    at = const offset_of!(Frame, at),
    state = const offset_of!(Frame, state),
    special = const offset_of!(Frame, special),
    switched = const offset_of!(Frame, switched),
    exception = const crate::vectors::EXCEPTION,
    running = const crate::vectors::RUNNING,
    lines_1 = const LINES[0],
    lines_2 = const LINES[1],
    lines_3 = const LINES[2],
    stack = sym STACK,
    stack_size = const STACK_SIZE,
    switch_to = sym SWITCH_TO,
);
