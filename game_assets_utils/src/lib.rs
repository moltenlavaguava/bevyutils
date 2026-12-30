/// AI Declaration: Claude was used to create this file and macro.
use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};
use syn::{Ident, LitStr};

/// `game_assets!();` scans `assets/`. `game_assets!("some/dir");` scans another folder.
#[proc_macro]
pub fn game_assets(input: TokenStream) -> TokenStream {
    let dir = syn::parse::<Option<LitStr>>(input);
    let result = dir.and_then(|dir| {
        let dir = dir.map_or_else(|| "assets".to_string(), |d| d.value());
        let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join(dir);
        let mut items = Vec::new();
        generate(&root, "", format_ident!("GameAssets"), &mut items)
            .map_err(|e| syn::Error::new(Span::call_site(), e))?;
        Ok(quote! {
            #(#items)*

            impl ::bevy::prelude::FromWorld for GameAssets {
                fn from_world(world: &mut ::bevy::prelude::World) -> Self {
                    Self::load(world.resource::<::bevy::prelude::AssetServer>())
                }
            }

            /// Add after `DefaultPlugins`.
            pub struct GameAssetsPlugin;

            impl ::bevy::prelude::Plugin for GameAssetsPlugin {
                fn build(&self, app: &mut ::bevy::prelude::App) {
                    ::bevy::prelude::App::init_resource::<GameAssets>(app);
                }
            }
        })
    });
    result.unwrap_or_else(syn::Error::into_compile_error).into()
}

fn ident(name: &str) -> Ident {
    let mut s = name
        .to_lowercase()
        .replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        s.insert(0, '_');
    }
    // parse_str rejects keywords, so those get a trailing underscore
    if s == "gen" || syn::parse_str::<Ident>(&s).is_err() {
        s.push('_');
    }
    format_ident!("{s}")
}

fn generate(dir: &Path, rel: &str, name: Ident, items: &mut Vec<Tokens>) -> Result<(), String> {
    let read_error = |e| format!("cannot read {}: {e}", dir.display());
    let mut entries = fs::read_dir(dir)
        .map_err(read_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_error)?;
    entries.sort_by_key(|e| e.file_name());

    let (mut fields, mut inits, mut tracked) = (Vec::new(), Vec::new(), Vec::new());
    let mut seen = HashMap::new();

    for entry in entries {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let asset_path = format!("{rel}{file_name}");

        let (field, ty, init) = if path.is_dir() {
            let field = ident(&file_name);
            let child = format_ident!("{}_{}", name, field);
            generate(&path, &format!("{asset_path}/"), child.clone(), items)?;
            (field, quote!(#child), quote!(#child::load(server)))
        } else {
            let ty = match path.extension().and_then(|e| e.to_str()) {
                Some("ttf" | "otf") => quote!(::bevy::prelude::Font),
                Some("png" | "jpg" | "jpeg") => quote!(::bevy::prelude::Image),
                Some("ogg") => quote!(::bevy::audio::AudioSource),
                _ => continue,
            };
            // makes Cargo rebuild when this file is changed or removed
            let full = path.to_string_lossy().into_owned();
            tracked.push(quote!(
                const _: &[u8] = include_bytes!(#full);
            ));
            let field = ident(&path.file_stem().unwrap().to_string_lossy());
            (
                field,
                quote!(::bevy::prelude::Handle<#ty>),
                quote!(server.load(#asset_path)),
            )
        };

        if let Some(other) = seen.insert(field.to_string(), asset_path.clone()) {
            return Err(format!(
                "`{other}` and `{asset_path}` both become the field `{field}`"
            ));
        }
        fields.push(quote!(pub #field: #ty));
        inits.push(quote!(#field: #init));
    }

    let derive = (name == "GameAssets").then(|| quote!(#[derive(::bevy::prelude::Resource)]));
    items.push(quote! {
        #(#tracked)*

        #derive
        #[allow(non_camel_case_types, dead_code)]
        pub struct #name { #(#fields),* }

        impl #name {
            fn load(server: &::bevy::prelude::AssetServer) -> Self {
                let _ = server;
                Self { #(#inits),* }
            }
        }
    });
    Ok(())
}
