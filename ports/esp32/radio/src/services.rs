//! What an operating system does for the closed library, done by the Auris kernel: critical
//! sections, interrupts, semaphores, queues, memory and its thread.
//!
//! The library calls these from its thread, from the thread that uses the radio, and from its
//! interrupt handlers.

use core::{
    cell::UnsafeCell,
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
    ptr::NonNull,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use auris_chip_esp32::{
    cpu,
    interrupt::{RADIO_LINES, RADIO_SOFTWARE_LINE},
};
use auris_kernel::{
    Deadline, Duration, IsrCx, Priority, Semaphore, Stack, ThreadCx, port, spawn_raw,
};
use auris_kernel_esp32::in_interrupt;
use auris_runtime_esp32::interrupt;

use crate::{
    heap::{Heap, HeapUse},
    pauses::Pauses,
    queue::Ring,
};

// Critical sections.

/// Something that code touches only with interrupts masked.
pub struct Masked<T>(UnsafeCell<T>);
// SAFETY: `with` lets only one in at a time.
unsafe impl<T: Send> Sync for Masked<T> {}

impl<T> Masked<T> {
    pub const fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }

    /// `work` must not call `with` for the same content.
    pub fn with<R>(&self, work: impl FnOnce(&mut T) -> R) -> R {
        let state = cpu::mask();
        // SAFETY: nothing else can run on the only core until `restore`, and no `work` in this
        // package calls `with` for the same content.
        let result = work(unsafe { &mut *self.0.get() });
        // SAFETY: from `mask` above.
        unsafe { cpu::restore(state) };
        result
    }
}

/// The library nests these, and does not hand back the state of the first one.
static NESTED: AtomicU32 = AtomicU32::new(0);
static STATE: AtomicU32 = AtomicU32::new(0);

pub fn enter_critical() {
    let state = cpu::mask();
    let nested = NESTED.load(Relaxed);
    if nested == 0 {
        STATE.store(state, Relaxed);
    }
    NESTED.store(nested + 1, Relaxed);
}

pub fn exit_critical() {
    let nested = NESTED.load(Relaxed);
    assert!(nested > 0, "the radio library left a section twice");
    NESTED.store(nested - 1, Relaxed);
    if nested == 1 {
        // SAFETY: from the first `enter_critical`. Nothing else ran since then.
        unsafe { cpu::restore(STATE.load(Relaxed)) };
    }
}

// Interrupts.

/// Handlers of the library take one argument.
type LibraryHandler = unsafe extern "C" fn(*const c_void);
struct Handler {
    function: AtomicUsize,
    argument: AtomicPtr<c_void>,
}
static HANDLERS: [Handler; 3] = [const {
    Handler {
        function: AtomicUsize::new(0),
        argument: AtomicPtr::new(core::ptr::null_mut()),
    }
}; 3];
/// All three lines have the same level, so no handler can interrupt another.
static IN_HANDLER: AtomicBool = AtomicBool::new(false);

/// This is in flash on purpose. The kernel then keeps the radio's interrupts waiting while flash
/// is written. The library's own handlers are in RAM, but what they call here is not.
fn serve(index: usize) {
    let Handler { function, argument } = &HANDLERS[index];
    IN_HANDLER.store(true, Relaxed);
    // The library raises the other one itself, so it says nothing about the radio.
    if index != 1 {
        PAUSES.interrupt(port::now() as u32);
    }
    // SAFETY: `set_handler` stored a handler before it gave this function to a line, and the
    // runtime calls it only for that. The line has level 1.
    unsafe {
        let function = core::mem::transmute::<usize, LibraryHandler>(function.load(Relaxed));
        in_interrupt(|_| function(argument.load(Relaxed)));
    }
    IN_HANDLER.store(false, Relaxed);
}

static PAUSES: Pauses = Pauses::new();

/// The longest time in which the radio had no interrupt served, since the last call of this, or since the start. If
/// one lasts now, it counts as far as it is.
///
/// The radio works with the phone only if its interrupts are served in time. So a pause of many meetings with the
/// phone says that something in the device held them up, or that the radio had no reason for one.
/// Short pauses do not clear the device: its controller thread can be held up while interrupts go on, or the radio can
/// listen at the wrong time or on the wrong channel.
pub fn longest_pause() -> Duration {
    Duration::from_micros(PAUSES.take(|| port::now() as u32).into())
}

/// The library connects the lines to its parts of the chip itself, with a function in the ROM.
///
/// # Safety
/// `function` must be a handler that can be called with `argument` from now on.
pub unsafe fn set_handler(line: u32, function: LibraryHandler, argument: *const c_void) {
    let (index, entry): (_, fn()) = match line {
        5 => (0, || serve(0)),
        RADIO_SOFTWARE_LINE => (1, || serve(1)),
        8 => (2, || serve(2)),
        _ => panic!("the radio library asks for interrupt line {line}"),
    };
    HANDLERS[index].argument.store(argument.cast_mut(), Relaxed);
    HANDLERS[index].function.store(function as usize, Relaxed);
    interrupt::set_handler(line as usize, entry);
}

pub fn enable_interrupts(lines: u32) {
    assert!(
        lines & !RADIO_LINES == 0,
        "the radio library enables lines {lines:#x}"
    );
    interrupt::enable(lines);
}

pub fn in_handler() -> bool {
    IN_HANDLER.load(Relaxed)
}

// Waiting.

/// What the caller is now. The library has one function for each, but does not say so to the
/// functions that it calls back.
enum Caller {
    Thread(ThreadCx),
    Handler(IsrCx),
}

fn caller() -> Caller {
    // SAFETY: everything of the library that is not in one of its handlers runs in a thread, and
    // `serve` asks for a switch at the end of a handler.
    unsafe {
        if in_handler() {
            Caller::Handler(IsrCx::new())
        } else {
            Caller::Thread(ThreadCx::new())
        }
    }
}

fn thread() -> ThreadCx {
    match caller() {
        Caller::Thread(cx) => cx,
        Caller::Handler(_) => panic!("the radio library waits in an interrupt handler"),
    }
}

/// Gives a permit from wherever the caller is. Returns whether there was room.
pub fn give(semaphore: &Semaphore) -> bool {
    match caller() {
        Caller::Thread(cx) => semaphore.release(&cx),
        Caller::Handler(cx) => semaphore.release_from_isr(&cx),
    }
}

/// Takes a permit. In a handler, it does not wait.
fn take(semaphore: &Semaphore, milliseconds: u32) -> bool {
    if in_handler() {
        return semaphore.try_acquire();
    }
    let cx = thread();
    let deadline = match milliseconds {
        0 => Deadline::NOW,
        u32::MAX => Deadline::NEVER,
        ms => Deadline::at(cx.now() + Duration::from_millis(ms.into())),
    };
    semaphore.acquire(&cx, deadline).is_ok()
}

/// Puts `value` in the heap. `None` if there is no room.
fn boxed<T>(value: T) -> Option<NonNull<T>> {
    const { assert!(align_of::<T>() <= 8) };
    let place = allocate(size_of::<T>())?.cast::<T>();
    // SAFETY: the block is new, large enough, and aligned to 8.
    unsafe { place.write(value) };
    Some(place)
}

fn raw<T>(object: Option<NonNull<T>>) -> *mut c_void {
    object.map_or(core::ptr::null_mut(), |object| object.as_ptr().cast())
}

pub fn semaphore_create(max: u32, count: u32) -> *mut c_void {
    raw(boxed(Semaphore::with_max(count, max)))
}

/// # Safety
/// For this and the next two: `semaphore` must come from `semaphore_create`, and not be deleted.
pub unsafe fn semaphore_take(semaphore: *mut c_void, milliseconds: u32) -> bool {
    // SAFETY: promised by the caller.
    take(unsafe { &*semaphore.cast::<Semaphore>() }, milliseconds)
}

/// # Safety
/// See `semaphore_take`.
pub unsafe fn semaphore_give(semaphore: *mut c_void) -> bool {
    // SAFETY: promised by the caller.
    give(unsafe { &*semaphore.cast::<Semaphore>() })
}

/// Bytes in the heap as a queue of the library.
struct Queue {
    ring: Masked<Ring>,
    items: NonNull<u8>,
    item_size: usize,
    free: Semaphore,
    filled: Semaphore,
}

pub fn queue_create(length: u32, item_size: u32) -> *mut c_void {
    let (places, item_size) = (length as usize, item_size as usize);
    let Some(items) = places.checked_mul(item_size).and_then(allocate) else {
        return core::ptr::null_mut();
    };
    let queue = boxed(Queue {
        ring: Masked::new(Ring::new(places, item_size)),
        items,
        item_size,
        free: Semaphore::new(length),
        filled: Semaphore::new(0),
    });
    if queue.is_none() {
        free(items.as_ptr());
    }
    raw(queue)
}

/// # Safety
/// `queue` must come from `queue_create`, and nothing may use it any more.
pub unsafe fn queue_delete(queue: *mut c_void) {
    // SAFETY: promised by the caller.
    free(unsafe { (*queue.cast::<Queue>()).items.as_ptr() });
    free(queue.cast());
}

/// Copies one item from `item` to the queue. Returns false if there was no room in time.
///
/// # Safety
/// `queue` must come from `queue_create`, and `item` must have the size of its items.
pub unsafe fn queue_send(queue: *mut c_void, item: *const c_void, milliseconds: u32) -> bool {
    // SAFETY: promised by the caller.
    let queue = unsafe { &*queue.cast::<Queue>() };
    if !take(&queue.free, milliseconds) {
        return false;
    }
    queue.ring.with(|ring| {
        let at = ring.push().expect("`free` has counted the places");
        // SAFETY: the ring stays inside the block that `queue_create` got for it. With interrupts
        // masked, nobody can see half an item.
        unsafe { copy(item.cast(), queue.items.as_ptr().add(at), queue.item_size) };
    });
    give(&queue.filled)
}

/// Copies the oldest item to `item`. Returns false if there was none in time.
///
/// # Safety
/// As for `queue_send`, and `item` must be writable.
pub unsafe fn queue_receive(queue: *mut c_void, item: *mut c_void, milliseconds: u32) -> bool {
    // SAFETY: promised by the caller.
    let queue = unsafe { &*queue.cast::<Queue>() };
    if !take(&queue.filled, milliseconds) {
        return false;
    }
    queue.ring.with(|ring| {
        let at = ring.pop().expect("`filled` has counted the items");
        // SAFETY: as in `queue_send`.
        unsafe { copy(queue.items.as_ptr().add(at), item.cast(), queue.item_size) };
    });
    give(&queue.free)
}

use core::ptr::copy_nonoverlapping as copy;

// Memory.

/// Within the 80 KiB that the PRD allows for the Bluetooth host and the radio together.
const HEAP_SIZE: usize = 48 * 1024;
#[repr(C, align(8))]
struct Memory(UnsafeCell<MaybeUninit<[u8; HEAP_SIZE]>>);
// SAFETY: only the heap uses it.
unsafe impl Sync for Memory {}
/// In the upper data RAM, which is never cleared. The heap accepts any content.
#[unsafe(link_section = ".upper.auris_radio_heap")]
static MEMORY: Memory = Memory(UnsafeCell::new(MaybeUninit::uninit()));
static HEAP: Masked<Heap> = Masked::new(Heap::new());

/// # Panics
/// If called a second time.
pub fn give_memory() {
    // SAFETY: the static is this large, aligned to 8, and nothing else names it.
    HEAP.with(|heap| unsafe { heap.give(MEMORY.0.get().cast(), HEAP_SIZE) });
}

pub fn allocate(bytes: usize) -> Option<NonNull<u8>> {
    HEAP.with(|heap| heap.allocate(bytes))
}

/// Does nothing for null, as in C.
pub fn free(block: *mut u8) {
    if !block.is_null() {
        HEAP.with(|heap| heap.free(block));
    }
}

/// How full the memory of the radio is.
pub fn heap_use() -> HeapUse {
    HEAP.with(|heap| heap.usage())
}

// The thread of the library.

pub const STACK_SIZE: usize = 5120;
static STACK: Stack<STACK_SIZE> = Stack::new();
type Entry = unsafe extern "C" fn(*mut c_void);
static ENTRY: AtomicUsize = AtomicUsize::new(0);

extern "C" fn run(argument: usize) -> ! {
    // SAFETY: `thread_create` stored an `Entry` that takes this argument.
    unsafe {
        let entry = core::mem::transmute::<usize, Entry>(ENTRY.load(Relaxed));
        entry(argument as *mut c_void);
    }
    end_thread()
}

/// Starts the only thread that the library has. Returns false if there is no room for it.
///
/// # Safety
/// `entry` must be a thread function for this argument, `name` a string that stays, and `handle`
/// null or writable.
pub unsafe fn thread_create(
    entry: Entry,
    name: *const c_char,
    stack_size: u32,
    argument: *mut c_void,
    priority: u32,
    handle: *mut *mut c_void,
) -> bool {
    assert!(
        ENTRY.swap(entry as usize, Relaxed) == 0,
        "the radio library starts a second thread"
    );
    assert!(stack_size as usize <= STACK_SIZE);
    // SAFETY: promised by the caller. The thread runs at once, so its handle has to be there. The
    // library only compares it with null and gives it to `task_delete`.
    unsafe {
        if !handle.is_null() {
            handle.write((&raw const ENTRY).cast_mut().cast());
        }
        let name = CStr::from_ptr::<'static>(name).to_str().unwrap_or("radio");
        spawn_raw(
            name,
            Priority::new(priority as u8),
            (&raw const STACK).cast_mut().cast(),
            STACK_SIZE,
            run,
            argument as usize,
        )
        .is_ok()
    }
}

pub fn end_thread() -> ! {
    thread().exit()
}

/// Lets others with the same priority run.
pub fn give_way() {
    match caller() {
        Caller::Thread(cx) => cx.give_way(),
        Caller::Handler(cx) => cx.give_way(),
    }
}
