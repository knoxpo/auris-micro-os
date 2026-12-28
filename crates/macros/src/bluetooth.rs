//! `#[bluetooth::device]` and `#[bluetooth::service]`.

use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, Field, Fields, Ident, ItemStruct, Lit, Result, Token,
    ext::IdentExt,
    parse::{ParseStream, Parser},
    spanned::Spanned,
};

#[derive(Clone, Copy)]
pub enum Decorator {
    Device,
    Service,
}

pub fn expand(decorator: Decorator, settings: TokenStream, item: TokenStream) -> TokenStream {
    let result = match decorator {
        Decorator::Device => device(settings, item.clone()),
        Decorator::Service => service(settings, item.clone()),
    };
    // Whatever is wrong, the struct stays, so that an editor still knows it. The compiler knows no
    // `#[value]`, and would only complain about that too.
    result.unwrap_or_else(|error| {
        let error = error.into_compile_error();
        let item = match syn::parse2::<ItemStruct>(item.clone()) {
            Ok(mut item) => {
                for field in &mut item.fields {
                    field.attrs.retain(|a| !a.path().is_ident("value"));
                }
                item.into_token_stream()
            }
            Err(_) => item,
        };
        quote!(#item #error)
    })
}

/// One setting: `name = value`, or only `name`.
struct Setting {
    name: Ident,
    value: Option<Expr>,
}

impl Setting {
    fn needed(self) -> Result<Expr> {
        let Self { name, value } = self;
        value.ok_or_else(|| Error::new_spanned(&name, format!("`{name}` needs a value")))
    }
}

fn settings(input: ParseStream) -> Result<Vec<Setting>> {
    let mut found: Vec<Setting> = Vec::new();
    while !input.is_empty() {
        let name = input.call(Ident::parse_any)?;
        if found.iter().any(|other| other.name == name) {
            return refuse(&name, format!("`{name}` is there twice"));
        }
        let value = match input.parse::<Option<Token![=]>>()? {
            Some(_) => Some(input.parse()?),
            None => None,
        };
        found.push(Setting { name, value });
        if !input.is_empty() {
            input.parse::<Token![,]>()?;
        }
    }
    Ok(found)
}

fn unknown<T>(name: &Ident, known: &str) -> Result<T> {
    let text = format!("there is no setting `{name}`. There are {known}");
    refuse(name, text)
}

fn device(settings_in: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let item = structure(item, "services")?;
    let (mut name, mut connections, mut remember) = (None, None, false);
    for setting in settings.parse2(settings_in)? {
        match setting.name.to_string().as_str() {
            "name" => name = Some(setting.needed()?),
            "connections" => connections = Some(setting.needed()?),
            "remember" => match &setting.value {
                None => remember = true,
                Some(value) => return refuse(value, "`remember` takes no value"),
            },
            _ => return unknown(&setting.name, "`name`, `connections` and `remember`"),
        }
    }
    let name = name.ok_or_else(|| missing("name", "\"Lamp\""))?;
    let connections = connections.unwrap_or_else(|| syn::parse_quote!(1));

    // With these spans, the wrong value is underlined, and not the decorator.
    let check_name = quote_spanned! {name.span()=>
        const _: () = ::core::assert!(
            !NAME.is_empty() && NAME.len() <= 29,
            "the name of a Bluetooth device has 1 to 29 bytes"
        );
    };
    let check_connections = quote_spanned! {connections.span()=>
        const _: () = ::core::assert!(CONNECTIONS > 0, "a device needs at least one connection");
    };
    let remember = match remember {
        true => quote!(__bluetooth::PHONES),
        false => quote!(0),
    };
    let this = &item.ident;
    let check_notify = quote_spanned! {this.span()=>
        const _: () = ::core::assert!(
            <#this as __bluetooth::Services>::NOTIFY <= __bluetooth::MOST_NOTIFY,
            "a Bluetooth device has at most 9 values with `notify`"
        );
    };
    let fields: Vec<_> = item
        .fields
        .iter()
        .filter_map(|f| f.ident.as_ref())
        .collect();
    let types: Vec<_> = item.fields.iter().map(|f| &f.ty).collect();
    // With these spans, a type that is no service is underlined.
    let service = types
        .iter()
        .map(|ty| quote_spanned!(ty.span()=> <#ty as __bluetooth::Service>));
    let service: Vec<_> = service.collect();
    let first = &service[0];
    let build = types
        .iter()
        .map(|ty| quote_spanned!(ty.span()=> __bluetooth::build::<#ty, N>(table, store)));
    Ok(quote! {
        #[allow(dead_code)]
        #item
        const _: () = {
            use ::auris::bluetooth::__private as __bluetooth;
            const NAME: &str = #name;
            const CONNECTIONS: usize = #connections;
            const REMEMBER: usize = #remember;
            #check_name
            #check_connections
            #check_notify
            impl __bluetooth::Services for #this {
                const NAME: &'static str = NAME;
                const UUID: __bluetooth::Uuid = #first::UUID;
                const ENTRIES: usize = 0 #(+ #service::ENTRIES)*;
                const BYTES: usize = 0 #(+ #service::BYTES)*;
                const NOTIFY: usize = 0 #(+ #service::NOTIFY)*;
                const REMEMBER: usize = REMEMBER;
                fn build<'d, const N: usize>(
                    table: &mut __bluetooth::Table<'d, N>,
                    store: &mut &'d mut [u8],
                ) -> Self {
                    Self { #(#fields: #build),* }
                }
                fn check(&self, handle: u16, bytes: &[u8]) -> ::core::option::Option<bool> {
                    ::core::option::Option::None
                        #(.or_else(|| #service::check(&self.#fields, handle, bytes)))*
                }
            }
            impl #this {
                /// Runs the device in this task. `work` gets it, and says what happens. This ends with what
                /// `work` returns, or if the radio fails.
                pub fn run<L: __bluetooth::Link, R>(
                    bluetooth: __bluetooth::Bluetooth<L>,
                    work: impl ::core::ops::AsyncFnOnce(&__bluetooth::Device<'_, Self, L>) -> R,
                ) -> impl ::core::future::Future<Output = ::core::result::Result<R, __bluetooth::Error>> {
                    // An async function here would be a second future around this one, which has 7 KiB. The
                    // compiler would copy this one on the stack, to put it in there.
                    __bluetooth::run::<
                        Self, L, R, _,
                        { __bluetooth::entries::<#this>() },
                        { <#this as __bluetooth::Services>::BYTES },
                        CONNECTIONS,
                        REMEMBER,
                        { CONNECTIONS + REMEMBER },
                    >(bluetooth, work)
                }
            }
        };
    })
}

fn service(settings_in: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let mut item = structure(item, "values")?;
    let mut service_uuid = None;
    for setting in settings.parse2(settings_in)? {
        match setting.name.to_string().as_str() {
            "uuid" => service_uuid = Some(uuid(&setting.needed()?)?),
            _ => return unknown(&setting.name, "`uuid`"),
        }
    }
    let service_uuid = service_uuid.ok_or_else(|| missing("uuid", UUID_EXAMPLE))?;

    let mut uuids: Vec<String> = Vec::new();
    let mut limits = Vec::new();
    // Of the service itself.
    let mut entries = 1_usize;
    let mut notify = 0_usize;
    let (mut sizes, mut builds, mut checks) = (Vec::new(), Vec::new(), Vec::new());
    for field in &mut item.fields {
        let name = field.ident.clone().expect("`structure` has looked");
        let ty = field.ty.to_token_stream();
        let value = Value::read(field)?;
        let Value {
            uuid,
            uses,
            paired,
            initial,
        } = &value;
        let text = uuid.to_string();
        if uuids.contains(&text) {
            return refuse(&name, "another value of this service has the same `uuid`");
        }
        uuids.push(text);
        entries += 2;
        if uses & NOTIFY != 0 {
            entries += 1;
            notify += 1;
        }
        let size = quote_spanned!(ty.span()=> <#ty as ::auris::bluetooth::AsGatt>::MAX_SIZE);
        limits.push(quote_spanned! {ty.span()=>
            const _: () = ::core::assert!(#size <= 512, "a value in Bluetooth has at most 512 bytes");
        });
        sizes.push(size);
        builds.push(quote!(#name: to.value::<#ty>(#uuid, #uses, #paired, #initial)));
        if uses & (WRITE | WRITE_WITHOUT_RESPONSE) != 0 {
            checks.push(quote!(.or_else(|| self.#name.check(handle, bytes))));
        }
        field.ty = syn::parse_quote_spanned!(ty.span()=> ::auris::bluetooth::Value<#ty>);
    }
    let this = &item.ident;
    Ok(quote! {
        #[allow(dead_code)]
        #item
        const _: () = {
            use ::auris::bluetooth::__private as __bluetooth;
            #(#limits)*
            impl __bluetooth::Service for #this {
                const UUID: __bluetooth::Uuid = #service_uuid;
                const ENTRIES: usize = #entries;
                const BYTES: usize = 0 #(+ #sizes)*;
                const NOTIFY: usize = #notify;
                fn build<const N: usize>(mut to: __bluetooth::Builder<'_, '_, N>) -> Self {
                    Self { #(#builds),* }
                }
                #[allow(unused_variables)]
                fn check(&self, handle: u16, bytes: &[u8]) -> ::core::option::Option<bool> {
                    ::core::option::Option::None #(#checks)*
                }
            }
        };
    })
}

// The bits that Bluetooth has for the uses of a value.
const READ: u8 = 0x02;
const WRITE_WITHOUT_RESPONSE: u8 = 0x04;
const WRITE: u8 = 0x08;
const NOTIFY: u8 = 0x10;

/// What `#[value(...)]` says.
struct Value {
    uuid: TokenStream,
    uses: u8,
    paired: bool,
    initial: TokenStream,
}

impl Value {
    /// Also takes the attribute off the field, because the compiler does not know it.
    fn read(field: &mut Field) -> Result<Self> {
        let is_value = |a: &Attribute| a.path().is_ident("value");
        let Some(at) = field.attrs.iter().position(is_value) else {
            return refuse(
                &*field,
                "every value of a service needs `#[value(uuid = \"...\", read)]`",
            );
        };
        let attribute = field.attrs.remove(at);
        let (mut own_uuid, mut uses, mut paired, mut initial) = (None, 0, false, None);
        for setting in attribute.parse_args_with(settings)? {
            let name = setting.name.to_string();
            let bit = match name.as_str() {
                "read" => READ,
                "write" => WRITE,
                "write_without_response" => WRITE_WITHOUT_RESPONSE,
                "notify" => NOTIFY,
                "paired" => 0,
                "uuid" => {
                    own_uuid = Some(uuid(&setting.needed()?)?);
                    continue;
                }
                "initial" => {
                    initial = Some(setting.needed()?);
                    continue;
                }
                _ => {
                    return unknown(
                        &setting.name,
                        "`uuid`, `read`, `write`, `write_without_response`, `notify`, `paired` and `initial`",
                    );
                }
            };
            if let Some(value) = &setting.value {
                return refuse(value, format!("`{name}` takes no value"));
            }
            uses |= bit;
            paired |= bit == 0;
        }
        let place = attribute.path();
        let at_place = |error: Error| Error::new_spanned(place, error);
        let uuid = own_uuid.ok_or_else(|| at_place(missing("uuid", UUID_EXAMPLE)))?;
        if uses == 0 {
            return refuse(
                place,
                "a phone can do nothing with this value. Add `read`, `write`, `write_without_response` or `notify`",
            );
        }
        let ty = &field.ty;
        let initial = match initial {
            Some(value) => value.into_token_stream(),
            None => quote_spanned!(ty.span()=> <#ty as ::core::default::Default>::default()),
        };
        Ok(Self {
            uuid,
            uses,
            paired,
            initial,
        })
    }
}

fn structure(item: TokenStream, what: &str) -> Result<ItemStruct> {
    let text = format!("this belongs on a struct with {what} as its fields");
    let item: ItemStruct =
        syn::parse2(item).map_err(|_| Error::new(Span::call_site(), text.clone()))?;
    if !item.generics.params.is_empty() {
        return refuse(&item.generics, "this struct cannot be generic");
    }
    match &item.fields {
        Fields::Named(fields) if !fields.named.is_empty() => Ok(item),
        _ => refuse(&item.ident, text),
    }
}

const UUID_EXAMPLE: &str = "\"6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20\"";

/// Makes the code for a UUID from a text such as [`UUID_EXAMPLE`], or from a short number such as `0x180F`,
/// which Bluetooth gives to its own services.
fn uuid(value: &Expr) -> Result<TokenStream> {
    if let Expr::Lit(literal) = value {
        match &literal.lit {
            Lit::Int(number) => {
                if let Ok(number) = number.base10_parse::<u16>() {
                    return Ok(quote!(::auris::bluetooth::__private::Uuid::new_short(#number)));
                }
            }
            Lit::Str(text) => {
                if let Some(number) = long(&text.value()) {
                    // The lowest byte first, as it is sent.
                    let bytes = number.to_le_bytes();
                    return Ok(
                        quote!(::auris::bluetooth::__private::Uuid::new_long([#(#bytes),*])),
                    );
                }
            }
            _ => {}
        }
    }
    let text = format!("this is no UUID. It looks like {UUID_EXAMPLE}, or like 0x180F");
    refuse(value, text)
}

fn long(text: &str) -> Option<u128> {
    let parts: Vec<_> = text.split('-').collect();
    let lengths: Vec<_> = parts.iter().map(|part| part.len()).collect();
    let digits = parts.concat();
    let fits = lengths == [8, 4, 4, 4, 12] && digits.bytes().all(|c| c.is_ascii_hexdigit());
    fits.then(|| u128::from_str_radix(&digits, 16).ok())
        .flatten()
}

fn missing(name: &str, example: &str) -> Error {
    let text = format!("`{name}` is missing, such as `{name} = {example}`");
    Error::new(Span::call_site(), text)
}

fn refuse<T>(at: &impl ToTokens, text: impl std::fmt::Display) -> Result<T> {
    Err(Error::new_spanned(at, text))
}
