//! Holds the calls of the file system, so that `scripts/fs_size.sh` can see how large they are.
//! The features choose the calls. It uses none of them: the calls themselves would count too.
#![no_std]
#![no_main]

use auris::{Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static SIZE: Thread = Thread::new("size", Priority::new(5), &STACK, size);

auris::app!(SIZE);

/// Keeps these functions in the program.
macro_rules! keep {
    ($($call:path),* $(,)?) => {
        [$(core::hint::black_box($call as *const ())),*].len()
    };
}

fn size(cx: ThreadCx) -> ! {
    #[allow(unused_mut, reason = "without any group, nothing is added")]
    let mut calls = 0;
    #[cfg(feature = "read")]
    {
        use auris_fs::Fs;
        calls += keep!(Fs::mount_read_only, Fs::open, Fs::read, Fs::seek, Fs::discard, Fs::get);
        println!("fs-size: a volume takes {} bytes of RAM", size_of::<Fs>());
        println!("fs-size: an open file takes {}", size_of::<auris_fs::File>());
    }
    #[cfg(feature = "write")]
    {
        use auris_fs::Fs;
        calls += keep!(Fs::mount, Fs::format, Fs::write, Fs::sync, Fs::close);
        calls += keep!(Fs::put, Fs::append);
    }
    #[cfg(feature = "folders")]
    {
        use auris_fs::Fs;
        calls += keep!(Fs::create_dir, Fs::remove, Fs::list, Fs::next_entry);
        calls += keep!(Fs::size, Fs::space);
    }
    #[cfg(feature = "copy")]
    {
        calls += keep!(auris_fs::Fs::copy, auris_fs::Fs::rename);
    }
    println!("fs-size: {calls} calls");
    loop {
        cx.sleep(auris::Duration::from_millis(1000));
    }
}
