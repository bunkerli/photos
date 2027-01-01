use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::quote;
use syn::{Data, DeriveInput, Fields, Ident, LitStr, Type, parse_macro_input};

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Path,
    Query,
    Header,
    Json,
    Body,
}

struct Field {
    ident: Ident,
    wire_name: String,
    class: &'static str,
    place: Place,
    header: Option<String>,
    reason: Option<String>,
    optional: bool,
}

const CLASSES: [&str; 5] = ["ciphertext", "hash", "credential", "protocol", "plaintext"];

fn is_option(ty: &Type) -> bool {
    matches!(ty, Type::Path(p) if p.qself.is_none() && p.path.segments.last().is_some_and(|s| s.ident == "Option"))
}

fn class_variant(class: &str) -> Ident {
    let mut name = class.to_string();
    name[..1].make_ascii_uppercase();
    Ident::new(&name, Span::call_site())
}

/// Splits `/vault/{vault_id}/commit` into literal pieces and placeholder names, in order.
fn route_parts(route: &str, span: Span) -> syn::Result<Vec<(bool, String)>> {
    let mut parts = Vec::new();
    let mut rest = route;
    while let Some(open) = rest.find('{') {
        if open > 0 {
            parts.push((false, rest[..open].to_string()));
        }
        let close = rest[open..].find('}').ok_or_else(|| syn::Error::new(span, "an unclosed `{` in the route"))? + open;
        parts.push((true, rest[open + 1..close].to_string()));
        rest = &rest[close + 1..];
    }
    if !rest.is_empty() {
        parts.push((false, rest.to_string()));
    }
    if !route.starts_with('/') || route.contains('?') {
        return Err(syn::Error::new(span, "a route starts with `/` and has no query: give query values their own `query` fields"));
    }
    Ok(parts)
}

#[proc_macro_derive(Wire, attributes(wire))]
pub fn derive_wire(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input).unwrap_or_else(syn::Error::into_compile_error).into()
}

fn expand(input: DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let mut method = None;
    let mut route = None;
    let mut encode: Option<syn::Path> = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("wire")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("method") {
                let value: LitStr = meta.value()?.parse()?;
                method = Some(match value.value().as_str() {
                    "GET" => quote!(Get),
                    "POST" => quote!(Post),
                    "PUT" => quote!(Put),
                    "DELETE" => quote!(Delete),
                    _ => return Err(meta.error("method is GET, POST, PUT or DELETE")),
                });
            } else if meta.path.is_ident("route") {
                route = Some(meta.value()?.parse::<LitStr>()?);
            } else if meta.path.is_ident("encode") {
                encode = Some(meta.value()?.parse::<LitStr>()?.parse()?);
            } else {
                return Err(meta.error("expected `method`, `route` or `encode`"));
            }
            Ok(())
        })?;
    }
    let method = method.ok_or_else(|| syn::Error::new_spanned(name, "#[wire(method = \"...\")] is required"))?;
    let route = route.ok_or_else(|| syn::Error::new_spanned(name, "#[wire(route = \"...\")] is required"))?;
    let parts = route_parts(&route.value(), route.span())?;
    let placeholders: Vec<&String> = parts.iter().filter(|(p, _)| *p).map(|(_, s)| s).collect();

    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(name, "Wire is derived for structs"));
    };
    let named = match &data.fields {
        Fields::Named(named) => named.named.iter().collect::<Vec<_>>(),
        Fields::Unit => Vec::new(),
        Fields::Unnamed(_) => return Err(syn::Error::new_spanned(name, "Wire is derived for structs with named fields")),
    };

    let mut fields = Vec::new();
    for field in named {
        let ident = field.ident.clone().unwrap();
        let mut class = None;
        let mut place = None;
        let mut header = None;
        let mut reason = None;
        let mut rename = None;
        let mut seen = false;
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("wire")) {
            seen = true;
            attr.parse_nested_meta(|meta| {
                if let Some(c) = CLASSES.iter().find(|c| meta.path.is_ident(c)) {
                    if class.replace(*c).is_some() {
                        return Err(meta.error("a field has exactly one class"));
                    }
                } else if meta.path.is_ident("query") {
                    place = Some(Place::Query);
                } else if meta.path.is_ident("body") {
                    place = Some(Place::Body);
                } else if meta.path.is_ident("header") {
                    place = Some(Place::Header);
                    header = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("rename") {
                    rename = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("reason") {
                    let text = meta.value()?.parse::<LitStr>()?.value();
                    if text.trim().is_empty() {
                        return Err(meta.error("a reason says why"));
                    }
                    reason = Some(text);
                } else {
                    return Err(meta.error("expected a class (ciphertext, hash, credential, protocol, plaintext), `query`, `header = \"...\"`, `body`, `rename = \"...\"` or `reason = \"...\"`"));
                }
                Ok(())
            })?;
        }
        if !seen {
            return Err(syn::Error::new_spanned(&ident, "every field sent to the server says its class: #[wire(ciphertext | hash | credential | protocol | plaintext)]"));
        }
        let class = class.ok_or_else(|| syn::Error::new_spanned(&ident, "this field has no class: ciphertext, hash, credential, protocol or plaintext"))?;
        if class == "plaintext" && reason.is_none() {
            return Err(syn::Error::new_spanned(&ident, "a plaintext field says why the server may read it: #[wire(plaintext, reason = \"...\")]"));
        }
        let wire_name = rename.unwrap_or_else(|| ident.to_string());
        let in_route = placeholders.iter().any(|p| **p == ident.to_string());
        let place = match (in_route, place) {
            (true, None) => Place::Path,
            (true, Some(_)) => return Err(syn::Error::new_spanned(&ident, "a field in the route goes in the path only")),
            (false, Some(p)) => p,
            (false, None) if encode.is_some() => Place::Body,
            (false, None) => Place::Json,
        };
        if place == Place::Path && is_option(&field.ty) {
            return Err(syn::Error::new_spanned(&ident, "a path segment cannot be optional"));
        }
        fields.push(Field { ident, wire_name, class, place, header, reason, optional: is_option(&field.ty) });
    }
    for p in &placeholders {
        if !fields.iter().any(|f| f.ident == p.as_str()) {
            return Err(syn::Error::new(route.span(), format!("the route's `{{{p}}}` is no field")));
        }
    }
    let raw: Vec<&Field> = fields.iter().filter(|f| f.place == Place::Body).collect();
    let json: Vec<&Field> = fields.iter().filter(|f| f.place == Place::Json).collect();
    if encode.is_none() && raw.len() > 1 {
        return Err(syn::Error::new_spanned(name, "one field at most is the raw body; give the endpoint an `encode` function for more"));
    }
    if !raw.is_empty() && !json.is_empty() {
        return Err(syn::Error::new_spanned(name, "a request has a raw body or a JSON one, not both"));
    }

    let mut path = Vec::new();
    for (placeholder, text) in &parts {
        if *placeholder {
            let ident = Ident::new(text, route.span());
            path.push(quote!(path.push_str(&::bunkerli_wire::__wire_segment(&self.#ident)?);));
        } else {
            path.push(quote!(path.push_str(#text);));
        }
    }
    let push = |f: &Field, list: Tokens, value: Tokens, key: &str| {
        let ident = &f.ident;
        if f.optional {
            quote!(if let Some(v) = &self.#ident { #list.push((#key, #value(v)?)); })
        } else {
            quote!(#list.push((#key, #value(&self.#ident)?));)
        }
    };
    let query: Vec<Tokens> =
        fields.iter().filter(|f| f.place == Place::Query).map(|f| push(f, quote!(query), quote!(::bunkerli_wire::__wire_query), &f.wire_name)).collect();
    let headers: Vec<Tokens> = fields
        .iter()
        .filter(|f| f.place == Place::Header)
        .map(|f| push(f, quote!(headers), quote!(::bunkerli_wire::__wire_header), f.header.as_deref().unwrap()))
        .collect();
    let body = if let Some(encode) = &encode {
        quote!(Some(::bunkerli_wire::Body::Bytes(#encode(&self)?)))
    } else if let Some(f) = raw.first() {
        let ident = &f.ident;
        quote!(Some(::bunkerli_wire::Body::Bytes(::core::convert::Into::<Vec<u8>>::into(self.#ident))))
    } else if json.is_empty() {
        quote!(None)
    } else {
        let inserts = json.iter().map(|f| {
            let ident = &f.ident;
            let key = &f.wire_name;
            if f.optional {
                quote!(if let Some(v) = &self.#ident { map.insert(#key.into(), ::bunkerli_wire::__wire_json(v)?); })
            } else {
                quote!(map.insert(#key.into(), ::bunkerli_wire::__wire_json(&self.#ident)?);)
            }
        });
        quote!({
            let mut map = ::bunkerli_wire::__WireMap::new();
            #(#inserts)*
            Some(::bunkerli_wire::Body::Json(::bunkerli_wire::__WireValue::Object(map)))
        })
    };
    let specs = fields.iter().map(|f| {
        let wire_name = match f.place {
            Place::Header => f.header.clone().unwrap(),
            _ => f.wire_name.clone(),
        };
        let class = class_variant(f.class);
        let place = Ident::new(
            match f.place {
                Place::Path => "Path",
                Place::Query => "Query",
                Place::Header => "Header",
                Place::Json => "Json",
                Place::Body => "Body",
            },
            Span::call_site(),
        );
        let reason = match &f.reason {
            Some(r) => quote!(Some(#r)),
            None => quote!(None),
        };
        quote!(::bunkerli_wire::Field { name: #wire_name, class: ::bunkerli_wire::Class::#class, place: ::bunkerli_wire::Place::#place, reason: #reason })
    });
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let route_text = route.value();
    Ok(quote! {
        impl #impl_generics ::bunkerli_wire::Wire for #name #ty_generics #where_clause {
            const METHOD: ::bunkerli_wire::Method = ::bunkerli_wire::Method::#method;
            const ROUTE: &'static str = #route_text;
            const FIELDS: &'static [::bunkerli_wire::Field] = &[#(#specs),*];
            #[allow(unused_mut)]
            fn into_request(self) -> ::core::result::Result<::bunkerli_wire::WireRequest, ::bunkerli_wire::Error> {
                let mut path = ::std::string::String::new();
                #(#path)*
                let mut query: ::std::vec::Vec<(&'static str, ::std::string::String)> = ::std::vec::Vec::new();
                #(#query)*
                let mut headers: ::std::vec::Vec<(&'static str, ::std::string::String)> = ::std::vec::Vec::new();
                #(#headers)*
                let body = #body;
                Ok(::bunkerli_wire::WireRequest::__wire_request(::bunkerli_wire::Method::#method, path, query, headers, body))
            }
        }
    })
}

/// `#[exempt("why")]`: the one way past the `disallowed_methods` lint that keeps requests to
/// [Wire] values. Every exemption is listed with its reason in `core/wire-manifest.md`.
#[proc_macro_attribute]
pub fn exempt(attr: TokenStream, item: TokenStream) -> TokenStream {
    let reason = parse_macro_input!(attr as LitStr);
    if reason.value().trim().is_empty() {
        return syn::Error::new(reason.span(), "an exemption says why").into_compile_error().into();
    }
    let item = Tokens::from(item);
    quote!(#[allow(clippy::disallowed_methods)] #item).into()
}
