"""Writes inside.bin: the values in the middle of AES while the device of `seal-test` starts and opens one message.
It takes the code of the package `aes` for processors with 32 bits, makes it write down its values, and runs it
on this computer. Usage: python3 inside.py <aes-0.8.4/src/soft/fixslice32.rs> <empty folder> > inside.bin"""
import os, re, struct, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(here, "../../../crates/seal/cases"))
from ccm_ref import seal

FROM_APP, OTHER, TEXT, LENGTH = 1, 7, 3, 32


def fill(length, x):
    """As in main.rs."""
    out = []
    for _ in range(length):
        x = (x * 1664525 + 1013904223) % 2**32
        out.append(x >> 24)
    return bytes(out)


def hidden(word):
    """As in main.rs."""
    return word * 0x9E3779B1 % 2**32


code = open(sys.argv[1]).read()
code = code[:code.index("/// Low-level \"hazmat\"")]
# These lines are for the package. The program below has its own types.
code = re.sub(r"^(//!|#!|use |pub\(crate\) type (FixsliceBlocks|BatchBlocks) ).*\n", "", code, flags=re.M)
# After each step, and after each value inside a step.
code = re.sub(r"^( +\w+\(&mut (state|rkeys)\b.*\);)$", r"\1 \2.log();", code, flags=re.M)
code = re.sub(r"^( +let (?:mut )?(\w+) = .*;)$", r"\1 \2.log();", code, flags=re.M)
keys, text = [fill(16, FROM_APP), fill(16, OTHER)], fill(LENGTH, TEXT)
nonce = b"\x02" + bytes(8) + (1).to_bytes(4, "little")
main = """
#![allow(warnings)]
trait Log { fn log(&self) {} }
impl Log for u32 { fn log(&self) { println!("{self}"); } }
impl<const N: usize> Log for [u32; N] { fn log(&self) { self.iter().for_each(Log::log); } }
impl Log for usize {}
impl Log for BatchBlocks {}
type Block = [u8; 16];
type BatchBlocks = [Block; 2];
%s
fn main() {
    let (keys, nonce, text): ([[u8; 16]; 2], _, _) = (%s, %s, %s);
    let key = keys[std::env::args().count() - 1];
    let keys = aes128_key_schedule(&key);
    let mut two = BatchBlocks::default();
    let mut start = [0; 16];
    start[0] = 0x39;
    start[1..14].copy_from_slice(&nonce);
    start[15] = text.len() as u8;
    let parts = text.len() / 16;
    for i in 0..=parts {
        let part = if i == 0 { &start[..] } else { &text[i * 16 - 16..][..16] };
        two[0].iter_mut().zip(part).for_each(|(sum, byte)| *sum ^= byte);
        two[1] = [0; 16];
        two[1][0] = 1;
        two[1][1..14].copy_from_slice(&nonce);
        two[1][15] = if i == parts { 0 } else { i as u8 + 1 };
        two = aes128_encrypt(&keys, &two);
    }
    print!("tag");
    two[0].iter().zip(two[1]).for_each(|(a, b)| print!(" {}", a ^ b));
}
""" % (code, [list(key) for key in keys], list(nonce), list(text))
source, program = (os.path.join(sys.argv[2], name) for name in ("inside.rs", "inside"))
open(source, "w").write(main)
subprocess.run(["rustc", "--edition", "2021", "-o", program, source], check=True)


def values(which):
    out = subprocess.run([program] + ["other"] * which, check=True, capture_output=True, text=True).stdout
    *words, tag = out.splitlines()
    right = seal(keys[which], nonce, b"", text, 16)[-16:]
    assert bytes(map(int, tag.split()[1:])) == right, "it calculates something else"
    return {int(word) for word in words}


# Without those that are the same for another key, such as the first step with the nonce.
words = values(0) - values(1)
# Without those that could be there by accident.
words = [w for w in words if not {0, 255} & set(w.to_bytes(4, "little")) and 8 <= bin(w).count("1") <= 24]
sys.stdout.buffer.write(b"".join(struct.pack("<I", w) for w in sorted(map(hidden, words))))
