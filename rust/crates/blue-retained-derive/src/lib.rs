//! Private field traversal for blue-data's history budget. Every field must
//! implement Retained, including fields added to an existing variant.
#![forbid(unsafe_code)]

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, parse_macro_input};

#[proc_macro_derive(Retained)]
pub fn retained(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = input.ident;
    let arms = match input.data {
        Data::Struct(data) => arm(quote!(Self), &data.fields),
        Data::Enum(data) => data
            .variants
            .iter()
            .map(|variant| {
                let tag = &variant.ident;
                arm(quote!(Self::#tag), &variant.fields)
            })
            .collect(),
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "unions cannot derive Retained")
                .to_compile_error()
                .into();
        }
    };
    quote! {
        impl crate::retained::Retained for #name {
            fn heap_bytes(&self) -> usize {
                match self { #arms }
            }
        }
    }
    .into()
}

fn arm(path: Tokens, fields: &Fields) -> Tokens {
    let members = fields.members();
    let bindings: Vec<_> = (0..fields.len())
        .map(|i| format_ident!("field_{i}"))
        .collect();
    quote! {
        #path { #(#members: #bindings),* } =>
            0usize #(.saturating_add(crate::retained::Retained::heap_bytes(#bindings)))*,
    }
}
