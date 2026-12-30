//! `#[auris::command]`.

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, ExprLit, FnArg, Ident, Lit, Meta, Pat, Result, ReturnType, Signature,
    Type, ext::IdentExt, spanned::Spanned,
};

use crate::entry::{Function, check_plain, or_error, refuse};

/// `auris_shell::MAX_COMMAND`. A test compares them.
const ROOM: usize = 96;

pub fn expand(settings: TokenStream, item: TokenStream) -> TokenStream {
    or_error(decorate(settings, item.clone()), item)
}

/// An argument of the command, behind `cx` and `out`.
struct Argument<'a> {
    name: &'a Ident,
    kind: &'a Type,
}

fn decorate(settings: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let function = Function::read(item)?;
    if !settings.is_empty() {
        return refuse(&settings, "`#[auris::command]` takes no settings");
    }
    let Function {
        attrs,
        vis,
        sig,
        body,
    } = &function;
    let name = &sig.ident;
    let arguments = check_signature(sig)?;
    let label = name.unraw().to_string();
    if !label.is_ascii() {
        return refuse(name, "the name of a command has only ASCII characters");
    }
    let shown: Vec<_> = arguments.iter().map(shown).collect();
    let shown = shown.join(" ");
    let help = help(attrs)?;
    let length = label.len() + shown.len() + help.len();
    if length > ROOM {
        let text = format!(
            "the name, the arguments and the help of this command have {length} characters together, \
             and there is room for {ROOM}. The help is the comment up to its first empty line"
        );
        return refuse(name, text);
    }

    let cfgs: Vec<_> = attrs.iter().filter(|a| a.path().is_ident("cfg")).collect();
    // These hide no name of the program. The spans underline what has a wrong type in the program.
    let local = |name: &str, at: Span| Ident::new(name, Span::mixed_site().located_at(at));
    let cx = local("cx", sig.inputs[0].span());
    let out = local("out", sig.inputs[1].span());
    let given = local("given", Span::mixed_site());
    let line = local("line", Span::mixed_site());
    let values: Vec<_> = (0..arguments.len())
        .map(|number| local(&format!("argument_{number}"), Span::mixed_site()))
        .collect();
    let kinds = arguments.iter().map(|argument| argument.kind);
    let output = match &sig.output {
        ReturnType::Type(_, output) => output.span(),
        ReturnType::Default => Span::call_site(),
    };
    let call = quote_spanned!(output=> #name(#cx, #out #(, #values)*));
    // As with a thread, the type has the name of the function, so whoever finds one finds the other.
    Ok(quote! {
        #(#attrs)*
        #vis #sig #body

        #(#cfgs)*
        #[doc(hidden)]
        #[allow(non_camel_case_types, clippy::empty_enums)]
        #vis enum #name {}
        #(#cfgs)*
        impl #name {
            #[allow(unused_mut)]
            fn run(
                #given: &dyn ::core::any::Any,
                mut #line: ::auris::shell::__Arguments,
            ) -> ::core::option::Option<::auris::shell::Result> {
                #(let #values = #line.take::<#kinds>()?;)*
                let #cx = ::auris::shell::__cx(#given)?;
                let #out = #line.end()?;
                ::core::option::Option::Some(#call)
            }
            pub const COMMAND: ::auris::shell::__Command =
                ::auris::shell::__Command::new(#label, #shown, #help, #name::run);
        }
    })
}

fn check_signature(sig: &Signature) -> Result<Vec<Argument<'_>>> {
    if let Some(word) = &sig.asyncness {
        let text = "a command is not async. It runs in the thread of the shell, and may block";
        return refuse(word, text);
    }
    check_plain(sig, "a command")?;
    let example = || {
        let name = &sig.ident;
        format!(
            "a command looks like `fn {name}(cx: &ThreadCx, out: &mut Out) -> shell::Result`. \
             Its arguments come behind `out`"
        )
    };
    let is_reference = |number: usize, mutable: bool| match sig.inputs.get(number) {
        Some(FnArg::Typed(input)) => {
            matches!(&*input.ty, Type::Reference(r) if r.mutability.is_some() == mutable)
        }
        _ => false,
    };
    let returns = matches!(sig.output, ReturnType::Type(..));
    if !is_reference(0, false) || !is_reference(1, true) || !returns {
        return refuse(sig, example());
    }
    let mut arguments = Vec::new();
    for input in sig.inputs.iter().skip(2) {
        let FnArg::Typed(input) = input else {
            return refuse(input, example());
        };
        let name = match &*input.pat {
            Pat::Ident(pat) if pat.by_ref.is_none() && pat.subpat.is_none() => &pat.ident,
            other => {
                let text = "an argument of a command is a plain name, because the help shows it";
                return refuse(other, text);
            }
        };
        if let Type::Reference(reference) = &*input.ty
            && let Some(lifetime) = &reference.lifetime
        {
            let text = "the text is gone when the command has ended, so write `&str`";
            return refuse(lifetime, text);
        }
        arguments.push(Argument {
            name,
            kind: &input.ty,
        });
    }
    Ok(arguments)
}

/// As in the help, such as `<percent>`.
fn shown(argument: &Argument) -> String {
    let name = argument.name.unraw().to_string();
    let name = name.trim_start_matches('_');
    match argument.kind {
        Type::Path(kind) if kind.path.is_ident("bool") => format!("<{name}: true or false>"),
        _ => format!("<{name}>"),
    }
}

/// The comment above the function, up to its first empty line.
fn help(attrs: &[Attribute]) -> Result<String> {
    let mut help = String::new();
    for attr in attrs {
        let Meta::NameValue(comment) = &attr.meta else {
            continue;
        };
        if !comment.path.is_ident("doc") {
            continue;
        }
        let Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) = &comment.value
        else {
            continue;
        };
        let text = text.value();
        let text = text.trim();
        if text.is_empty() && !help.is_empty() {
            break;
        }
        if !text.bytes().all(|b| b == b' ' || b.is_ascii_graphic()) {
            let text = "this comment is the help of the command, so it has only ASCII characters";
            return Err(Error::new_spanned(attr, text));
        }
        if !help.is_empty() {
            help.push(' ');
        }
        help.push_str(text);
    }
    Ok(help)
}
