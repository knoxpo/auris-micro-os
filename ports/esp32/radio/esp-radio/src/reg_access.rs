//! Minimal chip-agnostic access to PAC register blocks.
#![macro_use]
#![allow(unused_macros)]

/// Chip-selected PAC crate re-export.
pub(crate) use esp32 as pac;

/// Get a peripheral register block reference from the PAC.
macro_rules! regs {
    ($P:ident) => {{ unsafe { &*$crate::reg_access::pac::$P::ptr() } }};
}
