//! `auris::log::error!` and the others. The text of a message is taken apart here, so that a mistake in
//! it does not compile, and the computer that shows it later has little to do.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::{
    Error, Expr, LitStr, Result, Token,
    parse::{ParseStream, Parser},
    punctuated::Punctuated,
    spanned::Spanned,
};

/// As in `auris-log`, which holds code for the device.
const MAX_VALUES: usize = 6;

/// `level` is the name of the level in `auris::log::Level`.
pub fn expand(level: &str, input: TokenStream) -> TokenStream {
    message(level, input).unwrap_or_else(Error::into_compile_error)
}

fn message(level: &str, input: TokenStream) -> Result<TokenStream> {
    let read = |input: ParseStream| {
        let text: LitStr = input.parse().map_err(|e| {
            let text = "the text of a log message has to stand here, in quotes";
            Error::new(e.span(), text)
        })?;
        if !input.is_empty() {
            input.parse::<Token![,]>()?;
        }
        let values = Punctuated::<Expr, Token![,]>::parse_terminated(input)?;
        Ok((text, values.into_iter().collect::<Vec<_>>()))
    };
    let (literal, given) = read.parse2(input)?;
    let refuse = |text: String| Err(Error::new(literal.span(), text));
    let whole = literal.value();
    if whole.chars().any(char::is_control) {
        return refuse("a log message is one line, without control characters".into());
    }
    let mut given = given.into_iter();
    let (mut text, mut values) = (String::new(), Vec::new());
    let mut formats = Vec::new();
    let mut missing = 0;
    let mut rest = whole.chars().peekable();
    while let Some(c) = rest.next() {
        text.push(c);
        match c {
            '{' | '}' if rest.next_if_eq(&c).is_some() => text.push(c),
            '{' => {
                let mut inside = String::new();
                loop {
                    match rest.next() {
                        Some('}') => break,
                        Some(c) => inside.push(c),
                        None => {
                            return refuse(
                                "a `{` has no `}`. For the sign itself, write `{{`".into(),
                            );
                        }
                    }
                }
                let (name, format) = inside.split_once(':').unwrap_or((&inside, ""));
                if !is_known(format) {
                    return refuse(format!(
                        "the log does not know `{{:{format}}}`. It knows `{{}}`, `{{:x}}`, `{{:#x}}`, and a number of digits such as `{{:.2}}`"
                    ));
                }
                formats.push(match format.as_bytes() {
                    [] => Format::Plain,
                    [b'.', ..] => Format::Decimal,
                    _ => Format::Whole,
                });
                if !format.is_empty() {
                    text += &format!(":{format}");
                }
                text.push('}');
                if name.is_empty() {
                    match given.next() {
                        Some(value) => values.push(value.into_token_stream()),
                        None => missing += 1,
                    }
                } else if let Ok(name) = syn::parse_str::<Ident>(name) {
                    // With the place of the text, so that it finds the variables there.
                    let name = Ident::new(&name.to_string(), literal.span());
                    values.push(name.into_token_stream());
                } else {
                    return refuse(format!(
                        "between `{{` and `}}`, there can only be the name of a variable, not `{name}`"
                    ));
                }
            }
            '}' => return refuse("a `}` has no `{`. For the sign itself, write `}}`".into()),
            _ => {}
        }
    }
    if let Some(more) = given.next() {
        return Err(Error::new_spanned(
            more,
            "the text has no `{}` for this value",
        ));
    }
    if missing > 0 {
        return refuse(format!("{missing} of the `{{}}` have no value"));
    }
    if values.len() > MAX_VALUES {
        return refuse(format!("a log message has at most {MAX_VALUES} values"));
    }
    // The error for a type that does not belong in a log, or does not fit its pattern, shows the value.
    let values = values.into_iter().zip(formats).map(|(value, format)| {
        let at = value.span();
        let read = match format {
            Format::Plain => quote_spanned!(at=> Loggable::value),
            Format::Whole => quote_spanned!(at=> __Whole::whole),
            Format::Decimal => quote_spanned!(at=> __Decimal::decimal),
        };
        quote_spanned!(at=> ::auris::log::#read(&(#value)))
    });
    let name = level.to_lowercase();
    let level = Ident::new(level, Span::call_site());
    Ok(quote!(::auris::__log!(#level #name #text #(, #values)*)))
}

/// How a value is shown. Each takes other types.
enum Format {
    Plain,
    Whole,
    Decimal,
}

/// Whether `auris monitor` can show a value in this way.
fn is_known(format: &str) -> bool {
    let digits = |text: &str| matches!(text.parse(), Ok(0..=9u8)) && text.len() == 1;
    matches!(format, "" | "x" | "#x") || format.strip_prefix('.').is_some_and(digits)
}
