//! Setup → Users: the accounts an administrator manages, their tenant
//! memberships and passwords (PHP `NoerdUsersList`, `NoerdUserPage`,
//! `NoerdUserDetail`, `UserUpdatePassword`, `NoerdUserAccountService`).

use std::sync::Arc;

use laravel::db::{self, Builder, col, values};
use laravel::hash;
use laravel::model::create;
use rand::Rng;
use rand::distr::Alphanumeric;
use serde_json::{Map, Value, json};

use crate::detail::{self, DetailHooks, DetailOptions};
use crate::list::{self, ListFilter, ListHooks, ListOptions};
use crate::models::{NoerdUser, Tenant};
use crate::presenter::Hooks;
use crate::resource::{ListPage, ListQuery, Resource, Saved, SharedResource};
use crate::screens::{self, BoxFuture, Cx, Screen, as_int, object, scalar_string};
use crate::table::{TableHooks, TableResource};

pub const WITHOUT_TENANT: &str = "none";

/// The profiles a membership can carry, `(key, label)`.
pub const PROFILES: [(&str, &str); 5] = [
    ("ADMIN", "Admin"),
    ("USER", "User"),
    ("READ_ONLY", "Read Only"),
    ("MINIMAL", "Minimal Access"),
    ("MINIMAL_READ_ONLY", "Minimal Read Only"),
];

/// The interface languages a user may choose.
pub const USER_LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("de", "Deutsch")];

/// The format locales (numbers, dates).
pub const FORMAT_LOCALES: [(&str, &str); 20] = [
    ("de-DE", "Deutsch (Deutschland) · 1.234,56 · 31.12.2026"),
    ("de-AT", "Deutsch (Österreich) · 1.234,56 · 31.12.2026"),
    ("de-CH", "Deutsch (Schweiz) · 1’234.56 · 31.12.2026"),
    ("en-US", "English (United States) · 1,234.56 · 12/31/2026"),
    ("en-GB", "English (United Kingdom) · 1,234.56 · 31/12/2026"),
    ("en-IE", "English (Ireland) · 1,234.56 · 31/12/2026"),
    ("fr-FR", "Français (France) · 1 234,56 · 31/12/2026"),
    ("fr-CH", "Français (Suisse) · 1 234,56 · 31.12.2026"),
    ("it-IT", "Italiano (Italia) · 1.234,56 · 31/12/2026"),
    ("it-CH", "Italiano (Svizzera) · 1’234.56 · 31.12.2026"),
    ("nl-NL", "Nederlands (Nederland) · 1.234,56 · 31-12-2026"),
    ("nl-BE", "Nederlands (België) · 1.234,56 · 31/12/2026"),
    ("es-ES", "Español (España) · 1234,56 · 31/12/2026"),
    ("pt-PT", "Português (Portugal) · 1234,56 · 31/12/2026"),
    ("pl-PL", "Polski (Polska) · 1234,56 · 31.12.2026"),
    ("cs-CZ", "Čeština (Česko) · 1 234,56 · 31.12.2026"),
    ("da-DK", "Dansk (Danmark) · 1.234,56 · 31.12.2026"),
    ("sv-SE", "Svenska (Sverige) · 1 234,56 · 2026-12-31"),
    ("nb-NO", "Norsk bokmål (Norge) · 1 234,56 · 31.12.2026"),
    ("fi-FI", "Suomi (Suomi) · 1 234,56 · 31.12.2026"),
];

fn profile_label(key: &str) -> &str {
    PROFILES.iter().find(|(profile, _)| *profile == key).map_or(key, |(_, label)| label)
}

/// The tenants $admin administers (every tenant for a super admin).
pub async fn admin_tenants(admin: &NoerdUser) -> laravel::Result<Vec<Tenant>> {
    if admin.super_admin {
        return Tenant::query().order_by(Tenant::name.asc()).get().await;
    }
    let ids: Vec<i64> = db::table("users_tenants").filter(col("user_id").eq(admin.id) & col("profile_key").eq("ADMIN")).pluck("tenant_id").await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Tenant::query().filter(Tenant::id.is_in(&ids)).order_by(Tenant::name.asc()).get().await
}

/// Whether $admin administers any tenant.
pub async fn is_admin(admin: &NoerdUser) -> laravel::Result<bool> {
    Ok(admin.super_admin || db::table("users_tenants").filter(col("user_id").eq(admin.id) & col("profile_key").eq("ADMIN")).exists().await?)
}

/// The tenants an administrator may give $user access to: the administered
/// ones, for a super admin also the selected tenant and the user's own.
async fn assignable_tenants(admin: &NoerdUser, user: Option<&NoerdUser>, selected: Option<i64>) -> laravel::Result<Vec<Tenant>> {
    let mut tenants = admin_tenants(admin).await?;
    if admin.super_admin {
        let mut ids: Vec<i64> = selected.into_iter().collect();
        if let Some(user) = user {
            ids.extend(user.tenant_ids().await?);
        }
        if !ids.is_empty() {
            tenants.extend(Tenant::query().filter(Tenant::id.is_in(&ids)).get().await?);
        }
    }
    tenants.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    tenants.dedup_by_key(|tenant| tenant.id);
    let mut seen = std::collections::HashSet::new();
    tenants.retain(|tenant| seen.insert(tenant.id));
    Ok(tenants)
}

/// Whether removing $user (or giving them $profile) would leave $tenant without an admin.
async fn would_lose_last_admin(tenant_id: i64, user: &NoerdUser, profile: Option<&str>) -> laravel::Result<bool> {
    if profile == Some("ADMIN") || user.profile_in(tenant_id).await?.as_deref() != Some("ADMIN") {
        return Ok(false);
    }
    let admins = db::table("users_tenants").filter(col("tenant_id").eq(tenant_id) & col("profile_key").eq("ADMIN")).count().await?;
    Ok(admins <= 1)
}

async fn remove_member(tenant_id: i64, user_id: i64) -> laravel::Result<()> {
    db::table("users_tenants").filter(col("tenant_id").eq(tenant_id) & col("user_id").eq(user_id)).delete().await?;
    Ok(())
}

fn can_manage_account(cx: &Cx, admin: &NoerdUser, user_id: Option<i64>) -> bool {
    admin.super_admin || (user_id == Some(admin.id) && !crate::impersonation::active(cx))
}

/// The person working: an administrator, else 403.
async fn admin_of(cx: &Cx) -> laravel::Result<NoerdUser> {
    match cx.user.clone() {
        Some(user) if is_admin(&user).await? => Ok(user),
        _ => laravel::abort!(403),
    }
}

/// A tenant admin only opens members of the tenants they administer, never a super admin.
async fn authorize_target(cx: &Cx, admin: &NoerdUser, target: Option<i64>) -> laravel::Result<()> {
    let Some(target) = target else { return Ok(()) };
    if admin.super_admin {
        return Ok(());
    }
    let Some(user) = NoerdUser::find(target).await? else {
        laravel::abort!(404);
    };
    if user.super_admin {
        laravel::abort!(403);
    }
    let administered: Vec<i64> = admin_tenants(admin).await?.iter().map(|tenant| tenant.id).collect();
    let shared = !administered.is_empty() && db::table("users_tenants").filter(col("user_id").eq(user.id) & col("tenant_id").is_in(&administered)).exists().await?;
    if !shared {
        laravel::abort!(403);
    }
    let _ = cx;
    Ok(())
}

/// The scope of the users resource: every account for a super admin, the
/// members of the administered tenants else.
struct UserTableHooks;

impl TableHooks for UserTableHooks {
    fn list_scope<'a>(&'a self, query: Builder, list: &'a ListQuery) -> BoxFuture<'a, laravel::Result<Option<Builder>>> {
        Box::pin(async move {
            let mut query = query;
            let actor = match list.actor {
                Some(id) => NoerdUser::find(id).await?,
                None => None,
            };
            let Some(actor) = actor else { return Ok(None) };
            if !actor.super_admin {
                let administered: Vec<i64> = admin_tenants(&actor).await?.iter().map(|tenant| tenant.id).collect();
                if administered.is_empty() {
                    return Ok(None);
                }
                query = query
                    .filter(col("noerd_users.super_admin").eq(false))
                    .filter(db::exists(db::table("users_tenants").filter(db::raw!("users_tenants.user_id = noerd_users.id")).filter(col("users_tenants.tenant_id").is_in(&administered))));
            }
            if let Some(filter) = list.column_filters.get("latestLogin.created_at").map(scalar_string)
                && let Some(condition) = crate::table::column_filter("noerd_logins.created_at", &filter, "datetime")
            {
                let latest = db::table("noerd_logins").filter(db::raw!("noerd_logins.user_id = noerd_users.id")).filter(condition);
                query = query.filter(db::exists(latest));
            }
            match list.filters.get("tenant_id").map(scalar_string).as_deref() {
                Some(WITHOUT_TENANT) => {
                    if !actor.super_admin {
                        return Ok(None);
                    }
                    query = query.filter(!db::exists(db::table("users_tenants").filter(db::raw!("users_tenants.user_id = noerd_users.id"))));
                }
                Some(tenant) => {
                    if let Ok(tenant_id) = tenant.parse::<i64>() {
                        query = query.filter(db::exists(db::table("users_tenants").filter(db::raw!("users_tenants.user_id = noerd_users.id")).filter(col("users_tenants.tenant_id").eq(tenant_id))));
                    }
                }
                None => {}
            }
            Ok(Some(query))
        })
    }

    fn rows<'a>(&'a self, rows: &'a mut Vec<Map<String, Value>>, tenant_id: Option<i64>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            for row in rows.iter_mut() {
                let id = row.get("id").and_then(as_int).unwrap_or_default();
                add_computed(row, id, tenant_id).await?;
            }
            Ok(())
        })
    }

    fn values<'a>(&'a self, values: &'a mut Map<String, Value>, _row: &'a Map<String, Value>, tenant_id: Option<i64>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let id = values.get("id").and_then(as_int).unwrap_or_default();
            let tenants: Vec<Map<String, Value>> = crate::table::rows(
                &db::table("tenants")
                    .join("users_tenants", col("users_tenants.tenant_id").eq(col("tenants.id")))
                    .filter(col("users_tenants.user_id").eq(id))
                    .select([col("tenants.id"), col("tenants.name"), col("tenants.uuid"), col("users_tenants.profile_key")])
                    .order_by(col("tenants.id").asc()),
            )
            .await?;
            let tenants: Vec<Value> = tenants
                .into_iter()
                .map(|mut tenant| {
                    let profile = tenant.remove("profile_key").unwrap_or(Value::Null);
                    let tenant_id = tenant.get("id").cloned().unwrap_or(Value::Null);
                    tenant.insert("pivot".to_owned(), json!({ "user_id": id, "tenant_id": tenant_id, "profile_key": profile }));
                    Value::Object(tenant)
                })
                .collect();
            let mut ordered = Map::new();
            ordered.insert("tenants".to_owned(), json!(tenants));
            add_computed(values, id, tenant_id).await?;
            ordered.insert("latest_login".to_owned(), values.get("latestLogin").filter(|login| !login.get("created_at").is_some_and(Value::is_null)).cloned().unwrap_or(Value::Null));
            ordered.extend(std::mem::take(values));
            *values = ordered;
            Ok(())
        })
    }
}

/// `profile_for_tenant` and `latestLogin` of the user $id.
async fn add_computed(row: &mut Map<String, Value>, id: i64, tenant_id: Option<i64>) -> laravel::Result<()> {
    let super_admin = row.get("super_admin").is_some_and(crate::list::truthy) || db::table("noerd_users").filter(col("id").eq(id) & col("super_admin").eq(true)).exists().await?;
    let profile = match tenant_id {
        Some(tenant_id) => db::table("users_tenants").filter(col("user_id").eq(id) & col("tenant_id").eq(tenant_id)).value::<Option<String>>("profile_key").await?.flatten(),
        None => None,
    };
    row.insert(
        "profile_for_tenant".to_owned(),
        json!({ "badge": if super_admin { "Super Admin" } else { "" }, "text": profile.as_deref().map(profile_label).unwrap_or_default() }),
    );
    let login: Option<Value> = crate::table::first(&db::table("noerd_logins").filter(col("user_id").eq(id)).order_by(col("created_at").desc()).select([col("created_at")])).await?.map(Value::Object);
    row.insert("latestLogin".to_owned(), json!({ "created_at": login.and_then(|login| login.get("created_at").cloned()).unwrap_or(Value::Null) }));
    Ok(())
}

/// The users resource: the table resource reads, the account rules write.
struct UserResource {
    table: TableResource<UserTableHooks>,
}

impl UserResource {
    fn new() -> Self {
        Self { table: TableResource::new("noerd_user", "noerd_users").with(UserTableHooks) }
    }
}

/// The memberships the detail's `possibleTenants` carry: tenant → (access, profile).
fn memberships_of(cx: &Cx) -> Vec<(i64, bool, String)> {
    cx.get("possibleTenants")
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(tenant, value)| {
            Some((
                tenant.parse::<i64>().ok()?,
                value.get("hasAccess").is_some_and(crate::list::truthy),
                value.get("selectedProfile").map(scalar_string).filter(|profile| !profile.is_empty()).unwrap_or_else(|| "USER".to_owned()),
            ))
        })
        .collect()
}

impl Resource for UserResource {
    fn column_type(&self, field: &str) -> Option<&'static str> {
        self.table.column_type(field)
    }

    fn columns(&self) -> Vec<&'static str> {
        let mut columns: Vec<&'static str> = self.table.columns().into_iter().filter(|column| *column != "profile_for_tenant").collect();
        columns.push("latestLogin.created_at");
        columns
    }

    async fn list(&self, query: ListQuery) -> laravel::Result<ListPage> {
        self.table.list(query).await
    }

    async fn find(&self, tenant_id: Option<i64>, id: i64) -> laravel::Result<Option<Map<String, Value>>> {
        self.table.find(tenant_id, id).await
    }

    fn blank(&self, cx: &Cx) -> Map<String, Value> {
        let mut data = Map::new();
        data.insert("locale".to_owned(), json!(crate::i18n::locale(&cx.session)));
        data.insert("format_locale".to_owned(), json!("en-US"));
        data
    }

    async fn save(&self, cx: &mut Cx, id: Option<i64>, data: Map<String, Value>) -> laravel::Result<Saved> {
        let admin = admin_of(cx).await?;
        let selected = cx.tenant_id;
        let t = |key: &str| crate::i18n::translate(cx, key);
        let text = |key: &str| data.get(key).map(scalar_string).map(|text| text.trim().to_owned()).filter(|text| !text.is_empty());
        let email = text("email");
        let name = text("name");

        let existing = match (id, &email) {
            (Some(id), _) => NoerdUser::find(id).await?,
            (None, Some(email)) => NoerdUser::first_where(NoerdUser::email.eq(email.as_str())).await?,
            (None, None) => None,
        };
        if existing.as_ref().is_some_and(|user| user.super_admin && Some(user.id) != Some(admin.id) && !admin.super_admin) {
            laravel::abort!(403);
        }

        let assignable = assignable_tenants(&admin, existing.as_ref(), selected).await?;
        let memberships: Vec<(i64, bool, String)> = memberships_of(cx).into_iter().filter(|(tenant, ..)| assignable.iter().any(|candidate| candidate.id == *tenant)).collect();
        let manages = id.is_none() || can_manage_account(cx, &admin, id);

        let mut errors = Map::new();
        let mut fail = |key: &str, message: String| {
            errors.entry(key.to_owned()).or_insert_with(|| json!([])).as_array_mut().expect("messages").push(json!(message));
        };
        if manages {
            match &email {
                None => fail("detailData.email", t("The email field is required.")),
                Some(email) if !email.contains('@') || !email.split('@').nth(1).is_some_and(|domain| domain.contains('.')) => fail("detailData.email", t("The email field must be a valid email address.")),
                Some(email) if email.chars().count() > 255 => fail("detailData.email", t("The email field must not be greater than 255 characters.")),
                Some(email) => {
                    if let Some(id) = id
                        && db::table("noerd_users").filter(col("email").eq(email.as_str()) & col("id").ne(id)).exists().await?
                    {
                        fail("detailData.email", t("The email has already been taken."));
                    }
                }
            }
        }
        if id.is_none() && existing.is_none() {
            if name.is_none() {
                fail("detailData.name", t("The name field is required."));
            }
            if !memberships.iter().any(|(_, access, _)| *access) {
                fail("tenantAccess", t("The tenant access field must have at least 1 items."));
            }
        }
        for (tenant, access, profile) in &memberships {
            if *access && !PROFILES.iter().any(|(key, _)| key == profile) {
                fail(&format!("possibleTenants.{tenant}.selectedProfile"), t("The selected profile is invalid."));
            }
        }
        if let Some(user) = &existing
            && id.is_some()
        {
            for (tenant, access, profile) in &memberships {
                if !access && user.id == admin.id {
                    continue;
                }
                if would_lose_last_admin(*tenant, user, access.then_some(profile.as_str())).await? {
                    let tenant_name = assignable.iter().find(|candidate| candidate.id == *tenant).map(|tenant| tenant.name.clone()).unwrap_or_default();
                    fail(
                        &format!("possibleTenants.{tenant}.selectedProfile"),
                        t("This is the only administrator of :tenant. Assign another administrator first.").replace(":tenant", &tenant_name),
                    );
                }
            }
        }
        if !errors.is_empty() {
            return Ok(Saved::Invalid(errors));
        }

        let user = match existing {
            Some(user) => {
                if id.is_some() && manages {
                    let now = laravel::now();
                    db::table("noerd_users")
                        .filter(col("id").eq(user.id))
                        .update(values! { name: name.clone().unwrap_or_else(|| user.name.clone()), email: email.clone(), updated_at: &now })
                        .await?;
                }
                user
            }
            None => {
                let password: String = rand::rng().sample_iter(&Alphanumeric).take(32).map(char::from).collect();
                let user = create!(NoerdUser { name: name.clone().unwrap_or_default(), email: email.clone(), password: hash::make(&password).await? }).await?;
                let settings = user.settings().await?;
                let locale = text("locale").filter(|locale| USER_LANGUAGES.iter().any(|(code, _)| code == locale)).unwrap_or_else(|| "en".to_owned());
                let format_locale = text("format_locale").filter(|locale| FORMAT_LOCALES.iter().any(|(code, _)| code == locale));
                db::table("noerd_user_settings").filter(col("id").eq(settings.id)).update(values! { locale: locale, format_locale: format_locale }).await?;
                user
            }
        };

        for (tenant_id, access, profile) in memberships {
            if access {
                let now = laravel::now();
                let added = db::table("users_tenants")
                    .insert_or_ignore(values! { user_id: user.id, tenant_id: tenant_id, profile_key: profile.as_str(), created_at: &now, updated_at: &now })
                    .await?;
                if added == 0 {
                    db::table("users_tenants")
                        .filter(col("user_id").eq(user.id) & col("tenant_id").eq(tenant_id))
                        .update(values! { profile_key: profile.as_str(), updated_at: &now })
                        .await?;
                }
            } else if id.is_some() && user.id != admin.id {
                remove_member(tenant_id, user.id).await?;
            }
        }

        Ok(Saved::Stored(user.id))
    }

    async fn delete(&self, _tenant_id: Option<i64>, _id: i64) -> laravel::Result<Option<String>> {
        Ok(None)
    }
}

/// Remove the opened user from the selected tenant (the delete of the user screens).
async fn remove_from_selected_tenant(cx: &mut Cx) -> laravel::Result<()> {
    let admin = admin_of(cx).await?;
    let Some(id) = detail::model_id_of(cx.get("modelId")) else { return Ok(()) };
    authorize_target(cx, &admin, Some(id)).await?;
    if id == admin.id {
        laravel::abort!(403);
    }
    let Some(tenant_id) = cx.tenant_id else { laravel::abort!(403) };
    if !admin.is_admin_of(tenant_id).await? {
        laravel::abort!(403);
    }
    let Some(user) = NoerdUser::find(id).await? else { laravel::abort!(404) };
    let tenant = Tenant::find(tenant_id).await?.ok_or_else(|| crate::error(404, "No tenant."))?;
    if would_lose_last_admin(tenant_id, &user, None).await? {
        let message = crate::i18n::translate(cx, "This is the only administrator of :tenant. Assign another administrator first.").replace(":tenant", &tenant.name);
        cx.error("detailData.email", message);
        return Ok(());
    }
    remove_member(tenant_id, user.id).await?;
    close(cx);
    Ok(())
}

/// Delete the opened account for good (a super admin only).
async fn delete_account(cx: &mut Cx) -> laravel::Result<()> {
    let admin = admin_of(cx).await?;
    let Some(id) = detail::model_id_of(cx.get("modelId")) else { laravel::abort!(403) };
    if !admin.super_admin || id == admin.id {
        laravel::abort!(403);
    }
    let Some(user) = NoerdUser::find(id).await? else { laravel::abort!(404) };
    if user.super_admin {
        laravel::abort!(403);
    }
    db::table("users_tenants").filter(col("user_id").eq(user.id)).delete().await?;
    db::table("noerd_users").filter(col("id").eq(user.id)).delete().await?;
    close(cx);
    Ok(())
}

fn close(cx: &mut Cx) {
    cx.set("currentTab", 1);
    cx.dispatch("closeTopModal", json!([]));
    cx.dispatch("refreshList-noerd::noerd-users-list", json!([]));
}

async fn assigned_to_current_tenant(cx: &Cx) -> laravel::Result<bool> {
    let (Some(id), Some(tenant_id)) = (detail::model_id_of(cx.get("modelId")), cx.tenant_id) else {
        return Ok(false);
    };
    Ok(db::table("users_tenants").filter(col("user_id").eq(id) & col("tenant_id").eq(tenant_id)).exists().await?)
}

struct UsersList;

impl ListHooks for UsersList {
    fn state(&self, _cx: &Cx) -> Map<String, Value> {
        object(json!({ "impersonationNotice": null }))
    }

    fn writable(&self) -> Vec<&'static str> {
        vec!["impersonationNotice"]
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            if method != "loginAsUser" {
                return Ok(false);
            }
            let admin = admin_of(cx).await?;
            if !admin.super_admin {
                laravel::abort!(403);
            }
            let Some(target) = (match params.first().and_then(as_int) {
                Some(id) => NoerdUser::find(id).await?,
                None => None,
            }) else {
                laravel::abort!(403);
            };
            let member = match cx.tenant_id {
                Some(tenant_id) => target.is_member_of(tenant_id).await?,
                None => false,
            };
            if !target.super_admin && !member {
                let notice = crate::i18n::translate(cx, "This user does not belong to the selected tenant. Select one of their tenants to sign in as them.");
                cx.set("impersonationNotice", notice);
                return Ok(true);
            }
            crate::impersonation::start(cx, &target).await?;
            cx.redirect(cx.url("/"));
            Ok(true)
        })
    }

    fn filters<'a>(&'a self, cx: &'a Cx) -> BoxFuture<'a, laravel::Result<Vec<ListFilter>>> {
        Box::pin(async move {
            let Some(user) = cx.user.clone() else { return Ok(Vec::new()) };
            let mut options: Vec<(String, String)> = admin_tenants(&user).await?.into_iter().map(|tenant| (tenant.id.to_string(), tenant.name)).collect();
            options.sort_by_key(|(id, _)| id.parse::<i64>().unwrap_or_default());
            if user.super_admin {
                options.push((WITHOUT_TENANT.to_owned(), crate::i18n::translate(cx, "Without tenant")));
            }
            Ok(vec![ListFilter { label: crate::i18n::translate(cx, "Tenant"), column: "tenant_id".to_owned(), kind: "picklist".to_owned(), options, default: None }])
        })
    }
}

struct UserPage;

impl Hooks for UserPage {}

impl DetailHooks for UserPage {
    fn state(&self, _cx: &Cx) -> Map<String, Value> {
        object(json!({ "accountManageable": false, "accountDeletable": false }))
    }

    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let admin = admin_of(cx).await?;
            let id = detail::model_id_of(cx.get("modelId"));
            authorize_target(cx, &admin, id).await?;
            let manageable = id.is_some() && can_manage_account(cx, &admin, id);
            let target = match id {
                Some(id) => NoerdUser::find(id).await?,
                None => None,
            };
            let deletable = target.is_some_and(|target| admin.super_admin && target.id != admin.id && !target.super_admin);
            cx.set("accountManageable", manageable);
            cx.set("accountDeletable", deletable);
            Ok(())
        })
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, _params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            match method {
                "delete" => remove_from_selected_tenant(cx).await.map(|_| true),
                "deleteAccount" => delete_account(cx).await.map(|_| true),
                _ => Ok(false),
            }
        })
    }

    fn present<'a>(&'a self, cx: &'a mut Cx, props: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let id = detail::model_id_of(cx.get("modelId"));
            let form = match id {
                Some(id) if cx.bool("accountManageable") => json!({ "name": "noerd::user-update-password", "params": { "userId": id } }),
                _ => Value::Null,
            };
            props.insert("passwordForm".to_owned(), form);
            let show_delete = id.is_some_and(|id| Some(id) != cx.user.as_ref().map(|user| user.id)) && assigned_to_current_tenant(cx).await?;
            if let Some(Value::Object(page)) = props.get_mut("page") {
                page.insert("modalTitle".to_owned(), json!(crate::i18n::translate(cx, "User")));
                page.insert("showDelete".to_owned(), json!(show_delete));
                page.insert("deleteLabel".to_owned(), json!(crate::i18n::translate(cx, "Remove from tenant")));
            }
            Ok(())
        })
    }
}

struct UserDetail;

impl Hooks for UserDetail {
    fn options<'a>(&'a self, _cx: &'a Cx, method: &'a str) -> BoxFuture<'a, laravel::Result<Vec<(String, String)>>> {
        Box::pin(async move {
            Ok(match method {
                "localeOptions" => USER_LANGUAGES.iter().map(|(code, label)| ((*code).to_owned(), (*label).to_owned())).collect(),
                "formatLocaleOptions" => FORMAT_LOCALES.iter().map(|(code, label)| ((*code).to_owned(), (*label).to_owned())).collect(),
                _ => Vec::new(),
            })
        })
    }
}

impl DetailHooks for UserDetail {
    fn state(&self, _cx: &Cx) -> Map<String, Value> {
        object(json!({
            "isOwner": false,
            "accountEditable": true,
            "sendPasswordResetMail": true,
            "initialPassword": null,
            "tenantAccess": [],
            "possibleTenants": [],
        }))
    }

    fn writable(&self) -> Vec<&'static str> {
        vec!["isOwner", "sendPasswordResetMail", "tenantAccess", "possibleTenants"]
    }

    fn loaded<'a>(&'a self, cx: &'a mut Cx) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            let admin = admin_of(cx).await?;
            let id = detail::model_id_of(cx.get("modelId"));
            authorize_target(cx, &admin, id).await?;
            cx.set("isOwner", id == Some(admin.id));

            let user = match id {
                Some(id) => NoerdUser::find(id).await?,
                None => None,
            };
            let editable = user.is_none() || can_manage_account(cx, &admin, id);
            cx.set("accountEditable", editable);
            if !editable {
                let mut layout = cx.get("pageLayout").clone();
                if let Some(Value::Array(fields)) = layout.get_mut("fields") {
                    for field in fields.iter_mut() {
                        if matches!(field.get("name").and_then(Value::as_str), Some("detailData.name" | "detailData.email" | "detailData.username")) {
                            field["readonly"] = json!(true);
                        }
                    }
                }
                cx.set("pageLayout", layout);
            }
            if !crate::config::enabled("noerd.auth.username_login") {
                let mut layout = cx.get("pageLayout").clone();
                if let Some(Value::Array(fields)) = layout.get_mut("fields") {
                    fields.retain(|field| field.get("name").and_then(Value::as_str) != Some("detailData.username"));
                }
                cx.set("pageLayout", layout);
            }

            let mut profiles: Map<String, Value> = Map::new();
            if let Some(user) = &user {
                for row in crate::table::rows(&db::table("users_tenants").filter(col("user_id").eq(user.id)).select([col("tenant_id"), col("profile_key")])).await? {
                    profiles.insert(row.get("tenant_id").map(scalar_string).unwrap_or_default(), row.get("profile_key").cloned().unwrap_or(Value::Null));
                }
            }
            let mut possible = Map::new();
            for tenant in assignable_tenants(&admin, user.as_ref(), cx.tenant_id).await? {
                let key = tenant.id.to_string();
                possible.insert(
                    key.clone(),
                    json!({
                        "id": tenant.id,
                        "name": tenant.name,
                        "selectedProfile": profiles.get(&key).filter(|profile| !profile.is_null()).cloned().unwrap_or(json!("USER")),
                        "hasAccess": profiles.contains_key(&key),
                    }),
                );
            }
            cx.set("possibleTenants", crate::presenter::map_value(possible));
            Ok(())
        })
    }

    fn call<'a>(&'a self, cx: &'a mut Cx, method: &'a str, _params: &'a [Value]) -> BoxFuture<'a, laravel::Result<bool>> {
        Box::pin(async move {
            match method {
                "delete" => remove_from_selected_tenant(cx).await.map(|_| true),
                "deleteAccount" => delete_account(cx).await.map(|_| true),
                _ => Ok(false),
            }
        })
    }

    fn present<'a>(&'a self, cx: &'a mut Cx, props: &'a mut Map<String, Value>) -> BoxFuture<'a, laravel::Result<()>> {
        Box::pin(async move {
            props.insert(
                "profileOptions".to_owned(),
                json!(PROFILES.iter().map(|(key, label)| json!({ "value": key, "label": crate::i18n::translate(cx, label) })).collect::<Vec<_>>()),
            );
            props.insert("userBelowForm".to_owned(), json!([]));
            let id = detail::model_id_of(cx.get("modelId"));
            let show_delete = id.is_some() && !cx.bool("isOwner") && assigned_to_current_tenant(cx).await?;
            if let Some(Value::Object(page)) = props.get_mut("page") {
                page.insert("modalTitle".to_owned(), json!(crate::i18n::translate(cx, "User")));
                page.insert("showDelete".to_owned(), json!(show_delete));
                page.insert("deleteLabel".to_owned(), json!(crate::i18n::translate(cx, "Remove from tenant")));
            }
            Ok(())
        })
    }
}

/// `noerd::user-update-password`: an administrator sets a password.
struct UpdatePassword;

impl UpdatePassword {
    async fn can_set(cx: &Cx) -> laravel::Result<bool> {
        let (Some(admin), Some(user_id)) = (cx.user.as_ref(), cx.int("userId")) else {
            return Ok(false);
        };
        if !is_admin(admin).await? {
            return Ok(false);
        }
        Ok(admin.super_admin || (user_id == admin.id && !crate::impersonation::active(cx)))
    }
}

impl Screen for UpdatePassword {
    fn writable(&self) -> Vec<&'static str> {
        vec!["password", "password_confirmation"]
    }

    fn sensitive(&self) -> Vec<&'static str> {
        vec!["password", "password_confirmation"]
    }

    async fn mount(&self, cx: &mut Cx) -> laravel::Result<()> {
        let user_id = cx.param_int("userId");
        cx.state = object(json!({ "userId": user_id, "password": "", "password_confirmation": "", "showSuccessIndicator": false }));
        Ok(())
    }

    async fn call(&self, cx: &mut Cx, method: &str, _params: Vec<Value>) -> laravel::Result<()> {
        if !Self::can_set(cx).await? {
            laravel::abort!(403);
        }
        match method {
            "generatePassword" => {
                let password: String = rand::rng().sample_iter(&Alphanumeric).take(16).map(char::from).collect();
                cx.set("password", &password);
                cx.set("password_confirmation", &password);
            }
            "updatePassword" => {
                let password = cx.string("password");
                if password.is_empty() {
                    cx.error("password", crate::i18n::translate(cx, "The password field is required."));
                } else if password.chars().count() < 8 {
                    cx.error("password", crate::i18n::translate(cx, "The password field must be at least 8 characters."));
                } else if password != cx.string("password_confirmation") {
                    cx.error("password", crate::i18n::translate(cx, "The password field confirmation does not match."));
                }
                if cx.has_errors() {
                    return Ok(());
                }
                let hashed = hash::make(&password).await?;
                let user_id = cx.int("userId").unwrap_or_default();
                db::table("noerd_users").filter(col("id").eq(user_id)).update(values! { password: hashed, updated_at: laravel::now() }).await?;
                cx.set("password", "");
                cx.set("password_confirmation", "");
                cx.set("showSuccessIndicator", true);
            }
            _ => {}
        }
        Ok(())
    }

    async fn present(&self, cx: &mut Cx) -> laravel::Result<Value> {
        let can = Self::can_set(cx).await?;
        let target = match (can, cx.int("userId")) {
            (true, Some(id)) => NoerdUser::find(id).await?,
            _ => None,
        };
        Ok(json!({
            "canSetPassword": can,
            "targetUser": target.map(|user| json!({ "name": user.name, "loginName": user.email.clone().or(user.username.clone()).unwrap_or_default() })),
        }))
    }
}

pub fn register() {
    let shared: SharedResource = Arc::new(UserResource::new());

    list::register_with(
        "noerd::noerd-users-list",
        shared.clone(),
        ListOptions { detail_route: Some("noerd.user.detail"), detail_component: Some("noerd::noerd-user-page"), expose_detail: true, ..Default::default() },
        UsersList,
    );
    detail::register_page("noerd::noerd-user-page", Some(shared.clone()), DetailOptions { list: Some("noerd::noerd-users-list"), url_alias: Some("noerdUserId"), deletable: false, ..Default::default() }, UserPage);
    detail::register_shared("noerd::noerd-user-detail", Some(shared), DetailOptions { list: Some("noerd::noerd-users-list"), deletable: false, ..Default::default() }, UserDetail);
    screens::register("noerd::user-update-password", UpdatePassword);
}

