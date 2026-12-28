//! `#[auris::kept]` and `#[derive(Kept)]`, for data that survives deep sleep.

use proc_macro2::TokenStream;
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{Error, Fields, ItemStatic, ItemStruct, Result, parse_quote, spanned::Spanned};

pub fn attribute(settings: TokenStream, item: TokenStream) -> TokenStream {
    // Whatever is wrong, the item stays, so that an editor still knows it.
    place(settings, item.clone()).unwrap_or_else(|error| {
        let error = error.into_compile_error();
        quote!(#item #error)
    })
}

fn place(settings: TokenStream, item: TokenStream) -> Result<TokenStream> {
    if !settings.is_empty() {
        return Err(Error::new_spanned(
            settings,
            "`#[auris::kept]` takes nothing",
        ));
    }
    let wrong = "`#[auris::kept]` belongs in front of a static, such as `static COUNT: Kept<u32> = Kept::new();`";
    let item: ItemStatic =
        syn::parse2(item.clone()).map_err(|_| Error::new_spanned(item, wrong))?;
    // Each has a section of its own, so that the linker leaves out what nobody uses.
    let section = format!(".rtc_slow.kept.{}", item.ident);
    let (name, kind) = (&item.ident, &item.ty);
    let is_kept = quote_spanned!(kind.span()=> let _: &::auris::sleep::Kept<_> = &#name;);
    Ok(quote! {
        #[cfg_attr(target_os = "none", unsafe(link_section = #section))]
        #item
        const _: fn() = || { #is_kept };
    })
}

pub fn derive(item: TokenStream) -> TokenStream {
    keep(item).unwrap_or_else(Error::into_compile_error)
}

fn keep(item: TokenStream) -> Result<TokenStream> {
    let wrong = "only a struct can be kept, not an enum or a union. Keep a number for it";
    let mut item: ItemStruct =
        syn::parse2(item.clone()).map_err(|_| Error::new_spanned(item, wrong))?;
    let fields = &item.fields;
    if fields.is_empty() {
        return Err(Error::new_spanned(
            &item.ident,
            "this struct has nothing to keep",
        ));
    }
    let types: Vec<_> = fields.iter().map(|field| &field.ty).collect();
    let parts: Vec<_> = (0..types.len()).map(|i| format_ident!("part{i}")).collect();
    let (names, made) = match fields {
        Fields::Named(fields) => {
            let names: Vec<_> = fields
                .named
                .iter()
                .map(|f| f.ident.to_token_stream())
                .collect();
            (names.clone(), quote!({ #(#names: #parts),* }))
        }
        _ => {
            let number = |i| syn::Index::from(i).into_token_stream();
            (
                (0..types.len()).map(number).collect(),
                quote!((#(#parts),*)),
            )
        }
    };
    let keep = quote!(::auris::sleep::Keep);
    for parameter in item.generics.type_params_mut() {
        parameter.bounds.push(parse_quote!(#keep));
    }
    let name = &item.ident;
    let (generics, arguments, conditions) = item.generics.split_for_impl();
    // An error about a field points at its type.
    let sizes = types
        .iter()
        .map(|kind| quote_spanned!(kind.span()=> <#kind as #keep>::BYTES));
    let sizes: Vec<_> = sizes.collect();
    Ok(quote! {
        #[automatically_derived]
        impl #generics #keep for #name #arguments #conditions {
            const BYTES: usize = 0 #(+ #sizes)*;
            fn put(&self, to: &mut [u8]) {
                #(let (#parts, to) = to.split_at_mut(#sizes);)*
                let _ = to;
                #(#keep::put(&self.#names, #parts);)*
            }
            fn take(from: &[u8]) -> ::core::option::Option<Self> {
                #(
                    let (#parts, from) = from.split_at_checked(#sizes)?;
                    let #parts = <#types as #keep>::take(#parts)?;
                )*
                let _ = from;
                ::core::option::Option::Some(Self #made)
            }
        }
    })
}
