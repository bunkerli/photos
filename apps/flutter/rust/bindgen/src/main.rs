//! Writes the Flutter bindings of bunkerli-api: `src/api/bunkerli.rs` (the types and methods
//! flutter_rust_bridge sees) and `src/convert.rs` (conversions to and from the core's types, and
//! the adapters that let Dart closures implement the core's callback traits).
//!
//! Mapping: `u64`/`usize` become `i64`; records and enums are mirrored; objects become opaque
//! handles; an `Arc<dyn Trait>` argument becomes one Dart closure per trait method, named
//! `<arg>_<method>`. Methods are async unless listed in `sync.txt` as `Type.method`; the core's
//! own `async` exports are waited for on flutter_rust_bridge's worker thread.

use std::collections::{BTreeSet, HashMap};
use std::fs;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Attribute, FnArg, GenericArgument, Ident, ImplItem, Item, PathArguments, ReturnType, Signature, TraitItem, Type, TypeParamBound};

#[derive(Clone, Debug)]
enum Ty {
    Unit,
    Prim(Ident),
    Wide(Ident),
    Vec(Box<Ty>),
    Opt(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Named(Ident),
    Object(Ident),
    Foreign(Ident),
    Result(Box<Ty>),
}

struct Field {
    name: Ident,
    ty: Ty,
    docs: Vec<Attribute>,
}

struct Record {
    name: Ident,
    docs: Vec<Attribute>,
    fields: Vec<Field>,
}

struct Variant {
    name: Ident,
    docs: Vec<Attribute>,
    fields: Option<Vec<Field>>,
}

struct Enum {
    name: Ident,
    docs: Vec<Attribute>,
    variants: Vec<Variant>,
}

struct Method {
    name: Ident,
    docs: Vec<Attribute>,
    receiver: bool,
    is_async: bool,
    args: Vec<(Ident, Ty)>,
    ret: Ty,
}

struct Object {
    name: Ident,
    docs: Vec<Attribute>,
    methods: Vec<Method>,
}

struct Trait {
    name: Ident,
    docs: Vec<Attribute>,
    methods: Vec<Method>,
}

#[derive(Default)]
struct Names {
    named: BTreeSet<String>,
    objects: BTreeSet<String>,
    traits: BTreeSet<String>,
    remote: BTreeSet<String>,
}

fn docs(attrs: &[Attribute]) -> Vec<Attribute> {
    attrs.iter().filter(|a| a.path().is_ident("doc")).cloned().collect()
}

fn attr_text(attrs: &[Attribute]) -> String {
    attrs.iter().map(|a| quote!(#a).to_string().replace(' ', "")).collect::<Vec<_>>().join(" ")
}

fn derives(attrs: &[Attribute], what: &str) -> bool {
    let t = attr_text(attrs);
    t.contains(&format!("uniffi::{what}")) && t.contains("derive")
}

fn remote(attrs: &[Attribute], what: &str) -> bool {
    attr_text(attrs).contains(&format!("uniffi::remote({what})"))
}

fn exported(attrs: &[Attribute]) -> Option<bool> {
    let t = attr_text(attrs);
    if t.contains("#[uniffi::export(with_foreign)]") {
        Some(true)
    } else if t.contains("#[uniffi::export") {
        Some(false)
    } else {
        None
    }
}

fn generic_types(args: &PathArguments) -> Vec<&Type> {
    match args {
        PathArguments::AngleBracketed(a) => a.args.iter().filter_map(|g| if let GenericArgument::Type(t) = g { Some(t) } else { None }).collect(),
        _ => vec![],
    }
}

impl Names {
    fn ty(&self, t: &Type, self_ty: Option<&Ident>) -> Ty {
        match t {
            Type::Tuple(t) if t.elems.is_empty() => Ty::Unit,
            Type::Path(p) => {
                let seg = p.path.segments.last().unwrap();
                let name = seg.ident.to_string();
                let args = generic_types(&seg.arguments);
                match name.as_str() {
                    "bool" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "f32" | "f64" | "String" => Ty::Prim(seg.ident.clone()),
                    "u64" | "usize" => Ty::Wide(seg.ident.clone()),
                    "Vec" => Ty::Vec(Box::new(self.ty(args[0], self_ty))),
                    "Option" => Ty::Opt(Box::new(self.ty(args[0], self_ty))),
                    "HashMap" => Ty::Map(Box::new(self.ty(args[0], self_ty)), Box::new(self.ty(args[1], self_ty))),
                    "Result" => Ty::Result(Box::new(self.ty(args[0], self_ty))),
                    "Arc" => match args[0] {
                        Type::TraitObject(o) => {
                            let tr = o.bounds.iter().find_map(|b| if let TypeParamBound::Trait(t) = b { Some(t.path.segments.last().unwrap().ident.clone()) } else { None }).unwrap();
                            assert!(self.traits.contains(&tr.to_string()), "unknown trait {tr}");
                            Ty::Foreign(tr)
                        }
                        Type::Path(p) => {
                            let id = p.path.segments.last().unwrap().ident.clone();
                            let id = if id == "Self" { self_ty.expect("Self outside impl").clone() } else { id };
                            assert!(self.objects.contains(&id.to_string()), "unknown object {id}");
                            Ty::Object(id)
                        }
                        other => panic!("unsupported Arc<{}>", quote!(#other)),
                    },
                    n if self.named.contains(n) => Ty::Named(seg.ident.clone()),
                    _ => panic!("unknown type {}", quote!(#t)),
                }
            }
            other => panic!("unsupported type {}", quote!(#other)),
        }
    }

    fn core(&self, n: &Ident) -> TokenStream {
        if self.remote.contains(&n.to_string()) {
            quote!(bunkerli_store::#n)
        } else {
            quote!(bunkerli_api::#n)
        }
    }

    fn fields(&self, f: &syn::Fields) -> Vec<Field> {
        f.iter().map(|f| Field { name: f.ident.clone().expect("tuple fields are not supported"), ty: self.ty(&f.ty, None), docs: docs(&f.attrs) }).collect()
    }

    fn method(&self, sig: &Signature, attrs: &[Attribute], self_ty: Option<&Ident>) -> Method {
        let mut receiver = false;
        let mut args = vec![];
        for a in &sig.inputs {
            match a {
                FnArg::Receiver(_) => receiver = true,
                FnArg::Typed(p) => {
                    let syn::Pat::Ident(id) = &*p.pat else { panic!("pattern argument in {}", sig.ident) };
                    args.push((id.ident.clone(), self.ty(&p.ty, self_ty)));
                }
            }
        }
        let ret = match &sig.output {
            ReturnType::Default => Ty::Unit,
            ReturnType::Type(_, t) => self.ty(t, self_ty),
        };
        Method { name: sig.ident.clone(), docs: docs(attrs), receiver, is_async: sig.asyncness.is_some(), args, ret }
    }
}

fn identity(t: &Ty) -> bool {
    match t {
        Ty::Unit | Ty::Prim(_) => true,
        Ty::Vec(x) | Ty::Opt(x) => identity(x),
        Ty::Map(k, v) => identity(k) && identity(v),
        _ => false,
    }
}

fn rs(t: &Ty) -> TokenStream {
    match t {
        Ty::Unit => quote!(()),
        Ty::Prim(i) => quote!(#i),
        Ty::Wide(_) => quote!(i64),
        Ty::Vec(x) => {
            let x = rs(x);
            quote!(Vec<#x>)
        }
        Ty::Opt(x) => {
            let x = rs(x);
            quote!(Option<#x>)
        }
        Ty::Map(k, v) => {
            let (k, v) = (rs(k), rs(v));
            quote!(std::collections::HashMap<#k, #v>)
        }
        Ty::Named(n) | Ty::Object(n) => quote!(#n),
        Ty::Result(x) => {
            let x = rs(x);
            quote!(Result<#x, ApiError>)
        }
        Ty::Foreign(n) => panic!("callback {n} outside an argument"),
    }
}

/// Converts a core value into the binding's type.
fn out(n: &Names, t: &Ty, e: TokenStream) -> TokenStream {
    if identity(t) {
        return e;
    }
    match t {
        Ty::Wide(_) => quote!((#e as i64)),
        Ty::Vec(x) => {
            let c = out(n, x, quote!(x));
            quote!(#e.into_iter().map(|x| #c).collect::<Vec<_>>())
        }
        Ty::Opt(x) => {
            let c = out(n, x, quote!(x));
            quote!(#e.map(|x| #c))
        }
        Ty::Map(k, v) => {
            let (ck, cv) = (out(n, k, quote!(k)), out(n, v, quote!(v)));
            quote!(#e.into_iter().map(|(k, v)| (#ck, #cv)).collect::<std::collections::HashMap<_, _>>())
        }
        Ty::Named(id) => quote!(crate::api::bunkerli::#id::from(#e)),
        Ty::Object(id) => quote!(crate::api::bunkerli::#id { inner: #e }),
        Ty::Result(x) => {
            let c = out(n, x, quote!(x));
            quote!(#e.map(|x| #c).map_err(crate::api::bunkerli::ApiError::from))
        }
        _ => unreachable!(),
    }
}

/// Converts a binding value into the core's type.
fn inn(n: &Names, t: &Ty, e: TokenStream) -> TokenStream {
    if identity(t) {
        return e;
    }
    match t {
        Ty::Wide(orig) => quote!((#e as #orig)),
        Ty::Vec(x) => {
            let c = inn(n, x, quote!(x));
            quote!(#e.into_iter().map(|x| #c).collect::<Vec<_>>())
        }
        Ty::Opt(x) => {
            let c = inn(n, x, quote!(x));
            quote!(#e.map(|x| #c))
        }
        Ty::Map(k, v) => {
            let (ck, cv) = (inn(n, k, quote!(k)), inn(n, v, quote!(v)));
            quote!(#e.into_iter().map(|(k, v)| (#ck, #cv)).collect::<std::collections::HashMap<_, _>>())
        }
        Ty::Named(id) => {
            let core = n.core(id);
            quote!(#core::from(#e))
        }
        Ty::Object(_) => quote!(#e.inner.clone()),
        Ty::Result(x) => {
            let c = inn(n, x, quote!(x));
            quote!(#e.map(|x| #c).map_err(bunkerli_api::ApiError::from))
        }
        _ => unreachable!(),
    }
}

fn closure_ty(m: &Method) -> TokenStream {
    let args: Vec<_> = m.args.iter().map(|(_, t)| rs(t)).collect();
    let ret = rs(&m.ret);
    quote!(Fn(#(#args),*) -> DartFnFuture<#ret> + Send + Sync + 'static)
}

struct Out {
    api: Vec<TokenStream>,
    convert: Vec<TokenStream>,
}

fn record(n: &Names, r: &Record, o: &mut Out) {
    let (name, d, core) = (&r.name, &r.docs, n.core(&r.name));
    let fields = r.fields.iter().map(|f| {
        let (fname, fty, fd) = (&f.name, rs(&f.ty), &f.docs);
        quote!(#(#fd)* pub #fname: #fty)
    });
    o.api.push(quote! {
        #(#d)*
        #[derive(Clone, Debug)]
        #[flutter_rust_bridge::frb(dart_metadata = ("freezed"))]
        pub struct #name { #(#fields,)* }
    });
    let outs = r.fields.iter().map(|f| {
        let fname = &f.name;
        let c = out(n, &f.ty, quote!(v.#fname));
        quote!(#fname: #c)
    });
    let ins = r.fields.iter().map(|f| {
        let fname = &f.name;
        let c = inn(n, &f.ty, quote!(v.#fname));
        quote!(#fname: #c)
    });
    o.convert.push(quote! {
        impl From<#core> for crate::api::bunkerli::#name {
            fn from(v: #core) -> Self { Self { #(#outs,)* } }
        }
        impl From<crate::api::bunkerli::#name> for #core {
            fn from(v: crate::api::bunkerli::#name) -> Self { Self { #(#ins,)* } }
        }
    });
}

fn enumeration(n: &Names, e: &Enum, o: &mut Out) {
    let (name, d, core) = (&e.name, &e.docs, n.core(&e.name));
    let variants = e.variants.iter().map(|v| {
        let (vn, vd) = (&v.name, &v.docs);
        match &v.fields {
            None => quote!(#(#vd)* #vn),
            Some(fs) => {
                let fs = fs.iter().map(|f| {
                    let (fname, fty, fd) = (&f.name, rs(&f.ty), &f.docs);
                    quote!(#(#fd)* #fname: #fty)
                });
                quote!(#(#vd)* #vn { #(#fs,)* })
            }
        }
    });
    o.api.push(quote! {
        #(#d)*
        #[derive(Clone, Debug)]
        pub enum #name { #(#variants,)* }
    });
    let arm = |to_api: bool| {
        let (from, to) = if to_api { (core.clone(), quote!(crate::api::bunkerli::#name)) } else { (quote!(crate::api::bunkerli::#name), core.clone()) };
        let arms: Vec<_> = e
            .variants
            .iter()
            .map(|v| {
                let vn = &v.name;
                match &v.fields {
                    None => quote!(#from::#vn => #to::#vn),
                    Some(fs) => {
                        let names: Vec<_> = fs.iter().map(|f| &f.name).collect();
                        let convs = fs.iter().map(|f| {
                            let fname = &f.name;
                            let c = if to_api { out(n, &f.ty, quote!(#fname)) } else { inn(n, &f.ty, quote!(#fname)) };
                            quote!(#fname: #c)
                        });
                        quote!(#from::#vn { #(#names),* } => #to::#vn { #(#convs,)* })
                    }
                }
            })
            .collect();
        quote! {
            impl From<#from> for #to {
                fn from(v: #from) -> Self { match v { #(#arms,)* } }
            }
        }
    };
    let (a, b) = (arm(true), arm(false));
    o.convert.push(quote!(#a #b));
}

fn adapter(n: &Names, t: &Trait, o: &mut Out, blocking: &BTreeSet<String>) {
    let core = n.core(&t.name);
    let adapter = format_ident!("Dart{}", t.name);
    let fields = t.methods.iter().map(|m| {
        let (mn, ct) = (&m.name, closure_ty(m));
        quote!(pub #mn: Box<dyn #ct>)
    });
    let impls = t.methods.iter().map(|m| {
        let mn = &m.name;
        let params = m.args.iter().map(|(a, ty)| {
            let cty = core_ty(n, ty);
            quote!(#a: #cty)
        });
        let args = m.args.iter().map(|(a, ty)| out(n, ty, quote!(#a)));
        let ret = core_ty(n, &m.ret);
        let call = quote!((self.#mn)(#(#args),*));
        let body = if matches!(m.ret, Ty::Unit) && !blocking.contains(&t.name.to_string()) {
            quote!(crate::convert::post(#call))
        } else {
            let r = inn(n, &m.ret, quote!(r));
            quote!({ let r = futures::executor::block_on(#call); #r })
        };
        quote!(fn #mn(&self, #(#params),*) -> #ret { #body })
    });
    o.convert.push(quote! {
        pub struct #adapter { #(#fields,)* }
        impl #core for #adapter { #(#impls)* }
    });
}

fn core_ty(n: &Names, t: &Ty) -> TokenStream {
    match t {
        Ty::Unit => quote!(()),
        Ty::Prim(i) | Ty::Wide(i) => quote!(#i),
        Ty::Vec(x) => {
            let x = core_ty(n, x);
            quote!(Vec<#x>)
        }
        Ty::Opt(x) => {
            let x = core_ty(n, x);
            quote!(Option<#x>)
        }
        Ty::Map(k, v) => {
            let (k, v) = (core_ty(n, k), core_ty(n, v));
            quote!(std::collections::HashMap<#k, #v>)
        }
        Ty::Named(id) => n.core(id),
        Ty::Object(id) => {
            let c = n.core(id);
            quote!(std::sync::Arc<#c>)
        }
        Ty::Result(x) => {
            let x = core_ty(n, x);
            quote!(Result<#x, bunkerli_api::ApiError>)
        }
        Ty::Foreign(id) => {
            let c = n.core(id);
            quote!(std::sync::Arc<dyn #c>)
        }
    }
}

fn function(n: &Names, owner: Option<&Ident>, m: &Method, traits: &HashMap<String, &Trait>, sync: &BTreeSet<String>) -> TokenStream {
    let (mn, d) = (&m.name, &m.docs);
    let mut params = vec![];
    let mut setup = vec![];
    let mut call_args = vec![];
    for (a, t) in &m.args {
        match t {
            Ty::Foreign(tr) => {
                let tdef = traits[&tr.to_string()];
                let adapter = format_ident!("Dart{}", tr);
                let mut inits = vec![];
                for tm in &tdef.methods {
                    let p = format_ident!("{}_{}", a, tm.name);
                    let ct = closure_ty(tm);
                    params.push(quote!(#p: impl #ct));
                    let tmn = &tm.name;
                    inits.push(quote!(#tmn: Box::new(#p)));
                }
                setup.push(quote!(let #a = std::sync::Arc::new(crate::convert::#adapter { #(#inits,)* });));
                call_args.push(quote!(#a));
            }
            Ty::Object(o) => {
                params.push(quote!(#a: &#o));
                call_args.push(quote!(#a.inner.clone()));
            }
            _ => {
                let ty = rs(t);
                params.push(quote!(#a: #ty));
                call_args.push(inn(n, t, quote!(#a)));
            }
        }
    }
    let ret = rs(&m.ret);
    let call = match (owner, m.receiver) {
        (Some(_), true) if m.is_async => quote!(self.inner.clone().#mn(#(#call_args),*)),
        (Some(_), true) => quote!(self.inner.#mn(#(#call_args),*)),
        (Some(o), false) => {
            let c = n.core(o);
            quote!(#c::#mn(#(#call_args),*))
        }
        (None, _) => quote!(bunkerli_api::#mn(#(#call_args),*)),
    };
    // An async export does its work on the core's blocking pool; flutter_rust_bridge already calls
    // this wrapper on a worker thread, so it waits there.
    let call = if m.is_async { quote!(crate::convert::wait(#call)) } else { call };
    let result = out(n, &m.ret, quote!(r));
    let key = format!("{}.{}", owner.map(|o| o.to_string()).unwrap_or_default(), mn);
    assert!(!(m.is_async && sync.contains(&key)), "{key} is async in the core but listed in sync.txt");
    let attr = if sync.contains(&key) { quote!(#[flutter_rust_bridge::frb(sync)]) } else { quote!() };
    let recv = if m.receiver { quote!(&self,) } else { quote!() };
    quote! {
        #(#d)*
        #attr
        pub fn #mn(#recv #(#params),*) -> #ret {
            #(#setup)*
            let r = #call;
            #result
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (src, out_dir, sync_file) = (&args[1], &args[2], &args[3]);
    let read_list = |p: &str| -> BTreeSet<String> { fs::read_to_string(p).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect() };
    let sync = read_list(sync_file);
    let blocking: BTreeSet<String> = ["SecretVault".to_string()].into();

    let mut files = vec![];
    for e in fs::read_dir(src).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("test_backend.rs") {
            files.push(syn::parse_file(&fs::read_to_string(&p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display())));
        }
    }
    files.sort_by_key(|f| quote!(#f).to_string().len());

    let mut n = Names::default();
    for f in &files {
        for item in &f.items {
            match item {
                Item::Struct(s) if derives(&s.attrs, "Record") || remote(&s.attrs, "Record") => {
                    n.named.insert(s.ident.to_string());
                    if remote(&s.attrs, "Record") {
                        n.remote.insert(s.ident.to_string());
                    }
                }
                Item::Enum(e) if derives(&e.attrs, "Enum") || derives(&e.attrs, "Error") || remote(&e.attrs, "Enum") => {
                    n.named.insert(e.ident.to_string());
                    if remote(&e.attrs, "Enum") {
                        n.remote.insert(e.ident.to_string());
                    }
                }
                Item::Struct(s) if derives(&s.attrs, "Object") => {
                    n.objects.insert(s.ident.to_string());
                }
                Item::Trait(t) if exported(&t.attrs) == Some(true) => {
                    n.traits.insert(t.ident.to_string());
                }
                _ => {}
            }
        }
    }

    let mut records = vec![];
    let mut enums = vec![];
    let mut objects: Vec<Object> = vec![];
    let mut trait_defs = vec![];
    let mut free = vec![];
    let mut methods: HashMap<String, Vec<Method>> = HashMap::new();
    for f in &files {
        for item in &f.items {
            match item {
                Item::Struct(s) if n.named.contains(&s.ident.to_string()) => records.push(Record { name: s.ident.clone(), docs: docs(&s.attrs), fields: n.fields(&s.fields) }),
                Item::Enum(e) if n.named.contains(&e.ident.to_string()) => enums.push(Enum {
                    name: e.ident.clone(),
                    docs: docs(&e.attrs),
                    variants: e
                        .variants
                        .iter()
                        .map(|v| Variant { name: v.ident.clone(), docs: docs(&v.attrs), fields: if v.fields.is_empty() { None } else { Some(n.fields(&v.fields)) } })
                        .collect(),
                }),
                Item::Struct(s) if n.objects.contains(&s.ident.to_string()) => objects.push(Object { name: s.ident.clone(), docs: docs(&s.attrs), methods: vec![] }),
                Item::Trait(t) if n.traits.contains(&t.ident.to_string()) => trait_defs.push(Trait {
                    name: t.ident.clone(),
                    docs: docs(&t.attrs),
                    methods: t.items.iter().filter_map(|i| if let TraitItem::Fn(f) = i { Some(n.method(&f.sig, &f.attrs, None)) } else { None }).collect(),
                }),
                Item::Impl(i) if exported(&i.attrs) == Some(false) && i.trait_.is_none() => {
                    let Type::Path(p) = &*i.self_ty else { panic!("impl on non-path") };
                    let owner = p.path.segments.last().unwrap().ident.clone();
                    for it in &i.items {
                        if let ImplItem::Fn(f) = it {
                            methods.entry(owner.to_string()).or_default().push(n.method(&f.sig, &f.attrs, Some(&owner)));
                        }
                    }
                }
                Item::Fn(f) if exported(&f.attrs) == Some(false) => free.push(n.method(&f.sig, &f.attrs, None)),
                _ => {}
            }
        }
    }
    for o in &mut objects {
        o.methods = methods.remove(&o.name.to_string()).unwrap_or_default();
        o.methods.sort_by_key(|m| m.name.to_string());
    }
    assert!(methods.is_empty(), "exported impls on unknown objects: {:?}", methods.keys().collect::<Vec<_>>());
    records.sort_by_key(|r| r.name.to_string());
    enums.sort_by_key(|e| e.name.to_string());
    objects.sort_by_key(|o| o.name.to_string());
    trait_defs.sort_by_key(|t| t.name.to_string());
    free.sort_by_key(|m| m.name.to_string());

    let mut o = Out { api: vec![], convert: vec![] };
    for r in &records {
        record(&n, r, &mut o);
    }
    for e in &enums {
        enumeration(&n, e, &mut o);
    }
    for t in &trait_defs {
        adapter(&n, t, &mut o, &blocking);
    }
    let trait_map: HashMap<String, &Trait> = trait_defs.iter().map(|t| (t.name.to_string(), t)).collect();
    for ob in &objects {
        let (name, d, core) = (&ob.name, &ob.docs, n.core(&ob.name));
        let fns = ob.methods.iter().map(|m| function(&n, Some(name), m, &trait_map, &sync));
        o.api.push(quote! {
            #(#d)*
            #[flutter_rust_bridge::frb(opaque)]
            pub struct #name { pub(crate) inner: std::sync::Arc<#core> }
            impl #name { #(#fns)* }
        });
    }
    for m in &free {
        o.api.push(function(&n, None, m, &trait_map, &sync));
    }
    let _ = trait_defs.iter().map(|t| &t.docs).count();

    let api = o.api;
    let convert = o.convert;
    let header = "// Generated by bunkerli-bindgen from core/crates/bunkerli-api. Do not edit.\n\n";
    let api_file: syn::File = syn::parse2(quote! {
        #![allow(clippy::all, unused)]
        use flutter_rust_bridge::DartFnFuture;
        #(#api)*
    })
    .unwrap();
    let convert_file: syn::File = syn::parse2(quote! {
        #![allow(clippy::all, unused)]
        use crate::api::bunkerli::*;
        use flutter_rust_bridge::DartFnFuture;
        #(#convert)*

        /// Waits on one of the bridge's threads for an export that takes a while. The bridge has one
        /// thread per core, so a few calls to a server that does not answer would keep every other
        /// call from starting, reads of the local store included: it gets more.
        pub fn wait<F: std::future::Future>(f: F) -> F::Output {
            static POOL: std::sync::Once = std::sync::Once::new();
            POOL.call_once(|| crate::frb_generated::FLUTTER_RUST_BRIDGE_HANDLER.thread_pool().0.clone().set_num_threads(32));
            bunkerli_api::Wait::wait(f)
        }

        static POSTED: std::sync::OnceLock<futures::channel::mpsc::UnboundedSender<flutter_rust_bridge::DartFnFuture<()>>> = std::sync::OnceLock::new();

        /// Calls Dart callbacks that return nothing from one thread, in the order they were made,
        /// without making the core's thread wait for Dart. None waits for the one before it to
        /// finish: a listener that reads the store or the server would hold up every tile.
        pub fn post(f: flutter_rust_bridge::DartFnFuture<()>) {
            use futures::StreamExt;
            let tx = POSTED.get_or_init(|| {
                let (tx, mut posted) = futures::channel::mpsc::unbounded::<flutter_rust_bridge::DartFnFuture<()>>();
                std::thread::Builder::new().name("dart-callbacks".into()).spawn(move || {
                    let mut running = futures::stream::FuturesUnordered::new();
                    futures::executor::block_on(std::future::poll_fn(move |cx| {
                        while let std::task::Poll::Ready(next) = posted.poll_next_unpin(cx) {
                            let Some(mut f) = next else { return std::task::Poll::Ready(()) };
                            // The first poll is what calls Dart.
                            if f.as_mut().poll(cx).is_pending() {
                                running.push(f);
                            }
                        }
                        while let std::task::Poll::Ready(Some(())) = running.poll_next_unpin(cx) {}
                        std::task::Poll::Pending
                    }))
                }).unwrap();
                tx
            });
            let _ = tx.unbounded_send(f);
        }
    })
    .unwrap();
    fs::write(format!("{out_dir}/api/bunkerli.rs"), format!("{header}{}", prettyplease::unparse(&api_file))).unwrap();
    fs::write(format!("{out_dir}/convert.rs"), format!("{header}{}", prettyplease::unparse(&convert_file))).unwrap();
    eprintln!("{} records, {} enums, {} objects, {} callback traits, {} functions", records.len(), enums.len(), objects.len(), trait_defs.len(), objects.iter().map(|o| o.methods.len()).sum::<usize>() + free.len());
}
