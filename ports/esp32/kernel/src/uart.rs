//! Lets threads sleep while UART1 or UART2 sends, and while they wait for bytes. Both handlers have
//! to be in RAM, so that no byte gets lost while flash is written.
//!
//! Not built yet. The design is in proposals/io-drivers.md.
