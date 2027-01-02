//! One tree of names for what the device has and does, to look at in the [shell](crate::shell): `ls /`,
//! `cat /sys/uptime`, `stat /boot/slot`. Nothing is changed through it.
//!
//! [`tree!`](crate::tree!) makes the module `tree` of the program with the commands `ls`, `cat` and `stat`. The program
//! names those that it wants. One that names none holds none of this code.
//!
//! ```ignore
//! auris::tree!(); // once, at the top of the program
//!
//! shell::over_cable(cx, &ACCESS, shell::commands![tree::ls, tree::cat, tree::stat])
//! ```
//!
//! A program with [`storage!`](crate::storage!) gives its module, as `auris::tree!(storage)`. Then the volumes are in
//! `/mnt`, and `/mnt/data/a.txt` is the same file as `data/a.txt`. `tree::ls` and `tree::cat` take both names, and take
//! the place of `storage::ls` and `storage::cat`.

pub use auris_names::{Entry as __Entry, Node as __Node, Tree as __Tree};
pub use auris_shell::tree::{
    BOOT as __BOOT, Key as __Key, Look as __Look, PROC as __PROC, SYS as __SYS,
};

use crate::{ThreadCx, shell::Out};

/// The same commands for what is in a volume.
#[doc(hidden)]
pub type __Files = fn(__Look, &ThreadCx, &mut Out, &str) -> crate::shell::Result;

/// See [`tree`](crate::tree).
#[macro_export]
macro_rules! tree {
    () => {
        $crate::__tree!([], ::core::option::Option::None);
    };
    ($storage:ident) => {
        $crate::__tree!(
            [$crate::tree::__Entry::new(
                "mnt",
                $crate::tree::__Node::Folder(super::$storage::__tree::MNT)
            ),],
            ::core::option::Option::Some(super::$storage::__tree::files)
        );
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __tree {
    ([$($mnt:tt)*], $files:expr) => {
        /// The commands that show the tree of names.
        mod tree {
            static __TREE: $crate::tree::__Tree<$crate::tree::__Key> = $crate::tree::__Tree::new(&[
                $crate::tree::__Entry::new("boot", $crate::tree::__BOOT),
                $($mnt)*
                $crate::tree::__Entry::new("proc", $crate::tree::__PROC),
                $crate::tree::__Entry::new("sys", $crate::tree::__SYS),
            ]);
            const __FILES: ::core::option::Option<$crate::tree::__Files> = $files;

            /// Lists a folder, such as / or /sys
            #[allow(dead_code)]
            #[$crate::command]
            pub fn ls(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, folder: &str) -> $crate::shell::Result {
                $crate::tree::__look(cx, out, ($crate::tree::__Look::Ls, &__TREE, __FILES), folder)
            }

            /// Shows a value or a file, such as /sys/uptime
            #[allow(dead_code)]
            #[$crate::command]
            pub fn cat(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, path: &str) -> $crate::shell::Result {
                $crate::tree::__look(cx, out, ($crate::tree::__Look::Cat, &__TREE, __FILES), path)
            }

            /// Says what has this name
            #[allow(dead_code)]
            #[$crate::command]
            pub fn stat(cx: &$crate::ThreadCx, out: &mut $crate::shell::Out, path: &str) -> $crate::shell::Result {
                $crate::tree::__look(cx, out, ($crate::tree::__Look::Stat, &__TREE, __FILES), path)
            }
        }
    };
}

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
#[doc(hidden)]
pub fn __look(
    cx: &ThreadCx,
    out: &mut Out,
    (how, tree, files): (__Look, &__Tree<__Key>, Option<__Files>),
    path: &str,
) -> crate::shell::Result {
    let mut is_done = Ok(false);
    // Without it, this is the short name of a file.
    if path.starts_with('/') {
        auris_start_esp32::shell::with_facts(cx, &mut |facts| {
            is_done = auris_shell::tree::look(how, tree, facts, path, out);
        });
    }
    match (is_done?, files) {
        (true, _) => Ok(()),
        (false, Some(files)) => files(how, cx, out, path),
        (false, None) => auris_shell::tree::no_files(),
    }
}
