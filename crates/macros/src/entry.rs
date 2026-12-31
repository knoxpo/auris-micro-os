//! `#[auris::main]`, `#[auris::thread]` and `#[auris::task]`.

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{ToTokens, quote, quote_spanned};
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
pub struct Function {
    pub attrs: Vec<Attribute>,
    pub vis: Visibility,
    pub sig: Signature,
    pub body: TokenTree,
}

impl Function {
    pub fn read(item: TokenStream) -> Result<Self> {
        syn::parse2(item).map_err(|_| Error::new(Span::call_site(), "this belongs on a function"))
    }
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
                    let read = |list: ParseStream| read_name(list, "threads = [level]");
                    let list = Punctuated::<_, Token![,]>::parse_terminated_with(&list, read)?;
                    settings.threads = list.into_iter().collect();
                }
                "supervisor" if is_main => {
                    settings.supervisor = Some(read_name(input, "supervisor = SUPERVISOR")?);
                }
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

/// Reads the name of something, with the modules that it is in.
fn read_name(input: ParseStream, example: &str) -> Result<Path> {
    let start = input.span();
    match input.parse() {
        Ok(path) if input.is_empty() || input.peek(Token![,]) => Ok(path),
        _ => {
            let text = format!("only a name can stand here, such as `{example}`");
            Err(Error::new(start, text))
        }
    }
}

/// Embassy's decorator does the work. It only has to know where its package is.
pub fn task(settings: TokenStream) -> TokenStream {
    let more = (!settings.is_empty()).then(|| quote!(, #settings));
    quote!(#[::auris::__embassy_executor::task(embassy_executor = ::auris::__embassy_executor #more)])
}

pub fn expand(decorator: Decorator, settings: TokenStream, item: TokenStream) -> TokenStream {
    or_error(decorate(decorator, settings, item.clone()), item)
}

/// Whatever is wrong, the function stays, so that an editor still knows it.
pub fn or_error(code: Result<TokenStream>, item: TokenStream) -> TokenStream {
    code.unwrap_or_else(|error| {
        let error = error.into_compile_error();
        quote!(#item #error)
    })
}

fn decorate(decorator: Decorator, settings: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let function = Function::read(item)?;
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
    let (task, run, entry) = if sig.asyncness.is_some() {
        // Local names from here hide none of the program. This one also gets the place of the argument,
        // which is underlined if it has another type.
        let place = sig.inputs[0].span();
        let spawner = Ident::new("spawner", Span::mixed_site().located_at(place));
        let cx = Ident::new("cx", Span::mixed_site());
        // A thread that runs the async main as its first task.
        let run = quote! {
            fn run(#cx: ::auris::ThreadCx) -> ! {
                ::auris::run_tasks(&#cx, |#spawner| #spawner.spawn(#name(#spawner).unwrap()))
            }
        };
        (task(TokenStream::new()), run, quote!(#name::run))
    } else {
        (
            TokenStream::new(),
            TokenStream::new(),
            name.to_token_stream(),
        )
    };
    let app = (decorator == Decorator::Main).then(|| {
        let threads = &settings.threads;
        let supervisor = match &settings.supervisor {
            Some(path) => quote_spanned!(path.span()=> ::core::option::Option::Some(&#path)),
            None => quote!(::core::option::Option::None),
        };
        // `<level>` makes a better message than `level` if there is no such thread.
        let threads = threads
            .iter()
            .map(|path| quote_spanned!(path.span()=> <#path>::THREAD));
        quote! {
            #(#cfgs)*
            ::auris::__app!(#supervisor; #name::THREAD #(, #threads)*);
        }
    });
    // The type has the name of the function, so whoever finds the function finds the thread. What
    // comes from the program is outside the block, where its own `STACK` and `THREAD` are not hidden.
    Ok(quote! {
        #(#attrs)*
        #task
        #vis #sig #body

        #(#cfgs)*
        #[doc(hidden)]
        #[allow(non_camel_case_types, clippy::empty_enums)]
        #vis enum #name {}
        #(#cfgs)*
        impl #name {
            #run
            const STACK: usize = #stack;
            const PRIORITY: ::auris::Priority = #priority;
            const ENTRY: fn(::auris::ThreadCx) -> ! = #entry;
            pub const THREAD: &'static ::auris::Thread = {
                static STACK: ::auris::Stack<{ #name::STACK }> = #new_stack;
                static THREAD: ::auris::Thread =
                    ::auris::Thread::new(#label, #name::PRIORITY, &STACK, #name::ENTRY);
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
    check_plain(sig, "a thread")?;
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
    let never = matches!(&sig.output, ReturnType::Type(_, t) if is_never(t));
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

/// `what` is `a thread` or `a command`.
pub fn check_plain(sig: &Signature, what: &str) -> Result<()> {
    if !sig.generics.params.is_empty() {
        return refuse(&sig.generics, format!("{what} cannot be generic"));
    }
    if let Some(word) = &sig.constness {
        return refuse(word, format!("{what} cannot be `const`"));
    }
    if let Some(word) = &sig.unsafety {
        let text = "the system starts this function, so it cannot be `unsafe`";
        return refuse(word, text);
    }
    if let Some(word) = &sig.abi {
        return refuse(word, format!("{what} is a plain Rust function"));
    }
    Ok(())
}

fn is_never(result: &Type) -> bool {
    match result {
        Type::Never(_) => true,
        // From a macro, as in `$result:ty`.
        Type::Group(group) => is_never(&group.elem),
        _ => false,
    }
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

pub fn refuse<T>(at: &impl ToTokens, text: impl std::fmt::Display) -> Result<T> {
    Err(Error::new_spanned(at, text))
}
