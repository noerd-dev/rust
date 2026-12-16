//! Names of components (`customer::customers-list`) and their Inertia pages (PHP `ComponentNaming`, `PageNames`).

/// `customer::lists.customers-list` → `customers-list`.
pub fn bare_name(component: &str) -> &str {
    let name = component.rsplit_once("::").map_or(component, |(_, name)| name);
    name.rsplit_once('.').map_or(name, |(_, name)| name)
}

/// `customers-list` → `customer`, `None` for a name that is no list.
pub fn list_entity(list_component: &str) -> Option<String> {
    bare_name(list_component).strip_suffix("-list").map(singular)
}

/// `customer::customers-list` → `customer::customer-detail`.
pub fn paired_detail(list_component: &str) -> Option<String> {
    let entity = list_entity(list_component)?;
    let bare = bare_name(list_component);
    let prefix = &list_component[..list_component.len() - bare.len()];

    Some(format!("{prefix}{entity}-detail"))
}

pub fn without_namespace(component: &str) -> &str {
    component.split_once("::").map_or(component, |(_, name)| name)
}

/// The app folder a component's namespace names; `noerd::` is the setup app.
pub fn owner_app(component: &str) -> Option<String> {
    let (namespace, _) = component.split_once("::")?;
    let namespace = namespace.to_lowercase();

    Some(if namespace == "noerd" { "setup".to_owned() } else { namespace })
}

/// `customer::orders.order-detail` → `orders/order-detail`.
pub fn detail_sub_path(component: &str) -> String {
    without_namespace(component).replace('.', "/")
}

/// The Inertia page of a YAML: `customer/CustomersList`.
pub fn page_of(app: &str, yaml: &str) -> String {
    format!("{app}/{}", studly(bare_name(yaml)))
}

/// The page of a namespaced component, `None` without a namespace.
pub fn page_of_component(component: &str) -> Option<String> {
    let (namespace, _) = component.split_once("::")?;
    let namespace = namespace.to_lowercase();

    (!namespace.is_empty()).then(|| page_of(&namespace, component))
}

/// Laravel `Str::studly`: `customer-addresses_list` → `CustomerAddressesList`.
pub fn studly(value: &str) -> String {
    value
        .split(['-', '_', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect()
}

/// Laravel `Str::snake`: `CustomerAddress` → `customer_address`.
pub fn snake(value: &str) -> String {
    let mut out = String::new();
    for (index, char) in value.chars().enumerate() {
        if char.is_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.extend(char.to_lowercase());
        } else {
            out.push(char);
        }
    }
    out
}

/// Laravel `Str::kebab`.
pub fn kebab(value: &str) -> String {
    snake(value).replace('_', "-")
}

/// The English singular of the nouns noerd's names use.
pub fn singular(word: &str) -> String {
    let lower = word.to_lowercase();
    if lower.ends_with("ies") && word.len() > 3 {
        return format!("{}y", &word[..word.len() - 3]);
    }
    for ending in ["sses", "shes", "ches", "xes", "zzes"] {
        if lower.ends_with(ending) {
            return word[..word.len() - 2].to_owned();
        }
    }
    if lower.ends_with('s') && !lower.ends_with("ss") && !lower.ends_with("us") && !lower.ends_with("is") {
        return word[..word.len() - 1].to_owned();
    }
    word.to_owned()
}

/// The English plural of the nouns noerd's names use (Laravel `Str::plural`).
pub fn plural(word: &str) -> String {
    let lower = word.to_lowercase();
    if lower.ends_with('y') && !["ay", "ey", "iy", "oy", "uy"].iter().any(|ending| lower.ends_with(ending)) {
        return format!("{}ies", &word[..word.len() - 1]);
    }
    if ["s", "x", "z", "ch", "sh"].iter().any(|ending| lower.ends_with(ending)) {
        return format!("{word}es");
    }
    format!("{word}s")
}
