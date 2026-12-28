//! `#[auris::main]`, `#[auris::thread]` and `#[auris::task]`.

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, FnArg, Ident, Path, Result, ReturnType, Signature, Token, Type,
    Visibility, bracketed,
    ext::IdentExt,
    parse::{Parse, ParseStream, Parser},
    punctuated::Punctuated,
    spanned::Spanned,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Decorator {
    Main,
    Thread,
}

/// A function. Its body is not parsed, so that the compiler reports what is wrong in it.
struct Function {
    attrs: Vec<Attribute>,
    vis: Visibility,
    sig: Signature,
    body: TokenTree,
}

impl Parse for Function {
    fn parse(input: ParseStream) -> Result<Self> {
        Ok(Self {
            attrs: input.call(Attribute::parse_outer)?,
            vis: input.parse()?,
            sig: input.parse()?,
            body: input.parse()?,
        })
    }
}

#[derive(Default)]
struct Settings {
    priority: Option<Expr>,
    stack: Option<Expr>,
    threads: Vec<Path>,
    supervisor: Option<Path>,
}

impl Settings {
    fn read(input: ParseStream, decorator: Decorator) -> Result<Self> {
        let is_main = decorator == Decorator::Main;
        let mut settings = Self::default();
        let mut seen: Vec<Ident> = Vec::new();
        while !input.is_empty() {
            let name: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if seen.contains(&name) {
                return refuse(&name, format!("`{name}` is there twice"));
            }
            match name.to_string().as_str() {
                "priority" => settings.priority = Some(input.parse()?),
                "stack" => settings.stack = Some(input.parse()?),
                "threads" if is_main => {
                    let list;
                    bracketed!(list in input);
                    let list = Punctuated::<Path, Token![,]>::parse_terminated(&list)?;
                    settings.threads = list.into_iter().collect();
                }
                "supervisor" if is_main => settings.supervisor = Some(input.parse()?),
                "threads" | "supervisor" => {
                    return refuse(&name, format!("only `#[auris::main]` takes `{name}`"));
                }
                _ => {
                    let known = if is_main {
                        "`priority`, `stack`, `threads` and `supervisor`"
                    } else {
                        "`priority` and `stack`"
                    };
                    let text = format!("there is no setting `{name}`. There are {known}");
                    return refuse(&name, text);
                }
            }
            seen.push(name);
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(settings)
    }
}

/// Embassy's decorator does the work. It only has to know where its package is.
pub fn task(settings: TokenStream) -> TokenStream {
    let more = (!settings.is_empty()).then(|| quote!(, #settings));
    quote!(#[::auris::__embassy_executor::task(embassy_executor = ::auris::__embassy_executor #more)])
}

pub fn expand(decorator: Decorator, settings: TokenStream, item: TokenStream) -> TokenStream {
    // Whatever is wrong, the function stays, so that an editor still knows it.
    decorate(decorator, settings, item.clone()).unwrap_or_else(|error| {
        let error = error.into_compile_error();
        quote!(#item #error)
    })
}

fn decorate(decorator: Decorator, settings: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let function: Function = syn::parse2(item)
        .map_err(|_| Error::new(Span::call_site(), "this belongs on a function"))?;
    let read = |input: ParseStream| Settings::read(input, decorator);
    let settings = read.parse2(settings)?;
    let Function {
        attrs,
        vis,
        sig,
        body,
    } = &function;
    let name = &sig.ident;
    check_signature(decorator, sig)?;
    check_list(name, &settings.threads)?;
    let priority = needed(&settings.priority, "priority", "5")?;
    let stack = needed(&settings.stack, "stack", "4096")?;

    let cfgs: Vec<_> = attrs.iter().filter(|a| a.path().is_ident("cfg")).collect();
    let label = name.unraw().to_string();
    // With these spans, a wrong number is underlined, and not the decorator.
    let priority = quote_spanned!(priority.span()=> ::auris::Priority::new(#priority));
    let new_stack = quote_spanned!(stack.span()=> ::auris::Stack::new());
    // A thread that runs the async main as its first task.
    let (task, run, entry) = if sig.asyncness.is_some() {
        let run = quote! {
            fn __run(cx: ::auris::ThreadCx) -> ! {
                ::auris::run_tasks(&cx, |spawner| spawner.spawn(#name(spawner).unwrap()))
            }
        };
        (task(TokenStream::new()), run, format_ident!("__run"))
    } else {
        (TokenStream::new(), TokenStream::new(), name.clone())
    };
    let app = (decorator == Decorator::Main).then(|| {
        let threads = &settings.threads;
        let supervisor = match &settings.supervisor {
            Some(path) => quote!(::core::option::Option::Some(&#path)),
            None => quote!(::core::option::Option::None),
        };
        // `<level>` makes a better message than `level` if there is no such thread.
        quote! {
            #(#cfgs)*
            ::auris::__app!(#supervisor; #name::THREAD #(, <#threads>::THREAD)*);
        }
    });
    // The type has the name of the function, so whoever finds the function finds the thread. The size
    // of the stack is set outside the block, where the program's own `STACK` is not hidden.
    Ok(quote! {
        #(#attrs)*
        #task
        #vis #sig #body

        #(#cfgs)*
        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        #vis enum #name {}
        #(#cfgs)*
        impl #name {
            const STACK: usize = #stack;
            const PRIORITY: ::auris::Priority = #priority;
            pub const THREAD: &'static ::auris::Thread = {
                #run
                static STACK: ::auris::Stack<{ #name::STACK }> = #new_stack;
                static THREAD: ::auris::Thread =
                    ::auris::Thread::new(#label, #name::PRIORITY, &STACK, #entry);
                &THREAD
            };
        }
        #app
    })
}

fn check_signature(decorator: Decorator, sig: &Signature) -> Result<()> {
    if let Some(word) = &sig.asyncness {
        if decorator == Decorator::Thread {
            let text =
                "a thread is not async. Use `#[auris::task]`, and spawn the task in an async main";
            return refuse(word, text);
        }
        if !cfg!(feature = "async") {
            let text = "an async main needs the feature `async` of the auris package";
            return refuse(word, text);
        }
    }
    if !sig.generics.params.is_empty() {
        return refuse(&sig.generics, "a thread cannot be generic");
    }
    if let Some(word) = &sig.constness {
        return refuse(word, "a thread cannot be `const`");
    }
    if let Some(word) = &sig.unsafety {
        let text = "the system starts this function, so it cannot be `unsafe`";
        return refuse(word, text);
    }
    if let Some(word) = &sig.abi {
        return refuse(word, "a thread is a plain Rust function");
    }
    let one = sig.inputs.len() == 1 && matches!(sig.inputs[0], FnArg::Typed(_));
    if sig.asyncness.is_some() {
        if !one {
            let text = format!(
                "an async main looks like `async fn {}(spawner: Spawner)`",
                sig.ident
            );
            return refuse(sig, text);
        }
        return Ok(());
    }
    let never = matches!(&sig.output, ReturnType::Type(_, t) if matches!(**t, Type::Never(_)));
    if !one || !never {
        let text = format!(
            "a thread looks like `fn {}(cx: ThreadCx) -> !`. \
             It never returns, but can end with `cx.exit()`",
            sig.ident
        );
        return refuse(sig, text);
    }
    Ok(())
}

/// Compares only what is written. The kernel finds the rest at the start.
fn check_list(main: &Ident, threads: &[Path]) -> Result<()> {
    let text = |path: &Path| path.to_token_stream().to_string();
    for (i, thread) in threads.iter().enumerate() {
        if thread.is_ident(main) {
            let text = "main starts itself, so it does not belong in its own list";
            return refuse(thread, text);
        }
        if threads[..i].iter().any(|other| text(other) == text(thread)) {
            return refuse(thread, "this thread is in the list twice");
        }
    }
    Ok(())
}

fn needed<'a>(value: &'a Option<Expr>, name: &str, example: &str) -> Result<&'a Expr> {
    let text = || format!("`{name}` is missing, such as `{name} = {example}`");
    value
        .as_ref()
        .ok_or_else(|| Error::new(Span::call_site(), text()))
}

fn refuse<T>(at: &impl ToTokens, text: impl std::fmt::Display) -> Result<T> {
    Err(Error::new_spanned(at, text))
}
