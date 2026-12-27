//! `#[tauri::command]` and `generate_handler!` for the browser build: a dispatcher that takes a command's arguments
//! from JSON (camelCase names, as Tauri does) and gives its result back to the page.
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{FnArg, ItemFn, Pat, ReturnType, Type, parse_macro_input, punctuated::Punctuated};

fn last(t: &Type) -> String {
    match t {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        _ => String::new(),
    }
}

fn camel(s: &str) -> String {
    let mut up = false;
    s.chars().filter_map(|c| if c == '_' { up = true; None } else if std::mem::take(&mut up) { Some(c.to_ascii_uppercase()) } else { Some(c) }).collect()
}

/// Whether a command is async (it then runs on a thread of its own), for `generate_handler!`.
fn flag_of(name: &syn::Ident) -> syn::Ident {
    format_ident!("__TAURI_ASYNC_{}", name.to_string().to_uppercase())
}

#[proc_macro_attribute]
pub fn command(_: TokenStream, item: TokenStream) -> TokenStream {
    let f = parse_macro_input!(item as ItemFn);
    let (name, run) = (&f.sig.ident, format_ident!("__tauri_{}", f.sig.ident));
    let flag = flag_of(name);
    let args = f.sig.inputs.iter().map(|a| {
        let FnArg::Typed(a) = a else { panic!("a command takes no self") };
        let Pat::Ident(p) = &*a.pat else { panic!("a command's argument is a name") };
        let key = camel(&p.ident.to_string());
        match last(&a.ty).as_str() {
            "State" => quote!(::tauri::Manager::state(app)),
            "AppHandle" => quote!(app.clone()),
            _ => quote!(::tauri::ipc::arg(args, #key)?),
        }
    });
    let is_async = f.sig.asyncness.is_some();
    let call = quote!(#name(#(#args),*));
    let call = if is_async { quote!(::tauri::async_runtime::block_on(#call)) } else { call };
    let (result, raw) = match &f.sig.output {
        ReturnType::Default => (false, false),
        ReturnType::Type(_, t) => {
            let text = quote!(#t).to_string();
            (last(t) == "Result", text.contains("Response"))
        }
    };
    let value = if result { quote!(#call.map_err(|e| e.to_string())?) } else { call };
    let done = if raw { quote!(Ok(#value)) } else { quote!(::tauri::ipc::json(&#value)) };
    quote! {
        #f
        #[doc(hidden)]
        fn #run(app: &::tauri::AppHandle, args: &::tauri::ipc::Args) -> ::std::result::Result<::tauri::ipc::Response, String> {
            #done
        }
        #[doc(hidden)]
        const #flag: bool = #is_async;
    }
    .into()
}

#[proc_macro]
pub fn generate_handler(items: TokenStream) -> TokenStream {
    let names = parse_macro_input!(items with Punctuated::<syn::Ident, syn::Token![,]>::parse_terminated);
    let arms = names.iter().map(|n| {
        let (run, flag, key) = (format_ident!("__tauri_{n}"), flag_of(n), n.to_string());
        quote!(#key => Some((#run as ::tauri::ipc::Run, #flag)),)
    });
    quote!(|name: &str| -> Option<::tauri::ipc::Command> { match name { #(#arms)* _ => None } }).into()
}
