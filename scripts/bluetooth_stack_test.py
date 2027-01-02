"""Tests bluetooth_stack.py with a short made-up program in place of a real one."""
import contextlib, io, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bluetooth_stack

SIZES = """3ffc0000 00001c00 b _R4test4POOL
3ffd0000 00005000 b _R4main6THREAD5STACK
"""
# `main` calls `run_tasks`. That polls the task through a pointer, and the task pairs.
CODE = """
40000000 <{main}>:
40000000:	entry	a1, {frame}
40000003:	l32r	a8, 40000100 <_text+0x100> (40001000 <{run}>)
40000006:	callx8	a8
40001000 <{run}>:
40001000:	entry	a1, 128
40002000 <<embassy_executor::raw::TaskStorage<device::test>>::poll>:
40002000:	entry	a1, 0x1000
40002003:	call8	40003000 <<trouble_host::pairing::Pairing>::handle>
40003000 <<trouble_host::pairing::Pairing>::handle>:
40003000:	entry	a1, 0x1c00
40003003:	retw.n
{data}
"""


def result(main="device::main", run="auris_async::run::<device::main::{closure#0}>", frame=128, data=""):
    """What the check says about such a program, and whether it is content."""
    code = CODE.format(main=main, run=run, frame=frame, data=data)
    bluetooth_stack.tool = lambda name, *_: {"nm": SIZES, "objdump": code}[name]
    with contextlib.redirect_stdout(io.StringIO()) as said:
        try:
            bluetooth_stack.check("device")
        except SystemExit as end:
            return False, said.getvalue() + str(end)
    return True, said.getvalue()


need = 0x1000 + 0x1C00 + 128 + 128 + bluetooth_stack.REST
good, said = result()
assert good and f"needs about {need} bytes" in said, said
# An async `main` starts in another function.
assert result(main="<device::main>::run") == (good, said)

# A large value in `main` stays on the stack below the tasks.
good, said = result(frame=9632)
assert not good and f"needs about {need - 128 + 9632} bytes" in said and "9632 device::main" in said, said

# Without `run_tasks`, the frames above the task are not known.
good, said = result(run="something_else")
assert not good and "found no way from main to run_tasks" in said, said

# Data after a function can look like `entry`.
good, said = result(data="40003010:	entry	a14, 0x4078\n40003020:	entry	a1, 0x6830")
assert good and f"needs about {need} bytes" in said, said

print("bluetooth_stack.py: ok")
