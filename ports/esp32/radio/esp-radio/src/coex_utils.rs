#![macro_use]
#![allow(unused_macros)]

macro_rules! coex_fns {
    (
        $(
            $(#[$meta:meta])?
            fn $name:ident $args:tt $(-> $ret:ty)?;
        )*
    ) => {
        $(



            $(#[$meta])?
            #[allow(unused_variables)]
            pub(crate) unsafe extern "C" fn $name $args $(-> $ret)? {
                $(<$ret>::default())?
            }
        )*
    };
}

macro_rules! extern_coex_fns {
    (
        $(
            $(#[$meta:meta])?
            fn $name:ident ($($arg:ident: $arg_ty:ty),*) $(-> $ret:ty)?;
        )*
    ) => {
        $(
            $(#[$meta])?
            #[allow(unused_variables)]
            pub(crate) unsafe extern "C" fn $name ($($arg: $arg_ty),*) $(-> $ret)? {
                {
                        $(<$ret>::default())?
                    }
            }
        )*
    };
}
