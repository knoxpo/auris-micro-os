#![no_main]

#[auris::main(priority = 5, stack = 1024, threads = [t1, t2, t3, t4, t5, t6, t7, t8, t9, t10, t11, t12, t13, t14, t15, t16, t17, t18, t19, t20, t21, t22, t23, t24, t25, t26, t27, t28, t29, t30])]
//~ error at `#[auris::main(priority = 5, stack = 1024, threads = [t1, t2, t3, t4, t5, t6, t7, t8, t9, t10, t11, t12, t13, t14, t15, t16, t17, t18, t19, t20, t21, t22, t23, t24, t25, t26, t27, t28, t29, t30])]`: evaluation panicked: the program has more threads than auris::MAX_APP_THREADS
fn main(_: auris::ThreadCx) -> ! { loop {} }

macro_rules! threads {
    ($($name:ident)*) => {$(
        #[auris::thread(priority = 1, stack = 1024)]
        fn $name(_: auris::ThreadCx) -> ! { loop {} }
    )*};
}
threads!(t1 t2 t3 t4 t5 t6 t7 t8 t9 t10 t11 t12 t13 t14 t15 t16 t17 t18 t19 t20 t21 t22 t23 t24 t25 t26 t27 t28 t29 t30);
