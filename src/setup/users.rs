//! The accounts an administrator manages (PHP `NoerdUserResource`, `NoerdUserAccountService`,
//! `NoerdUserAdministrationService`): no tenant of their own, a membership per tenant.

use std::collections::HashMap;

use indexmap::IndexMap;
use laravel::db::{self, col, expr, values};
use serde_json::{Map, Value, json};

use crate::models::{NoerdTenant, NoerdUser, Profile};
use crate::resources::call::Call;
use crate::resources::definition::Operation;
use crate::resources::model::{Cast, ModelSpec};
use crate::resources::{BoxFuture, Record, Resource, ResourceError, Result, scalar_value};
use crate::validation::{Rule, ValidationErrors};

const TABLE: &str = "noerd_users";
const PIVOT: &str = "noerd_users_tenants";
const WITHOUT_TENANT: &str = "none";
pub const TENANT_OPTIONS: &str = "noerdUserTenants";
const WRITE_ONLY: [&str; 3] = ["locale", "format_locale", "send_password_reset_mail"];
const ACCOUNT_FIELDS: [&str; 3] = ["name", "email", "username"];
const NEW_ACCOUNT_FIELDS: [&str; 3] = ["locale", "format_locale", "send_password_reset_mail"];
const USERNAME_MAX_LENGTH: usize = 255;
const USERNAME_PATTERN: &str = "/^[a-z0-9][a-z0-9._@+-]*$/";

/// What `load()` puts next to a row.
const LOADED_TENANTS: &str = "__tenants";
const LOADED_LOGIN: &str = "__last_login_at";
const LOADED_MEMBERSHIPS: &str = "__memberships";
const LOADED_PROFILE: &str = "__profile_for_tenant";

pub struct NoerdUserResource;

/// One membership the administrator sets: tenant id → access and profile.
type Memberships = IndexMap<i64, (bool, String)>;

fn admin(call: &Call) -> Result<&NoerdUser> {
    call.ctx().user.as_ref().ok_or_else(|| ResourceError::Forbidden(String::new()))
}

fn record_id(record: &Record) -> i64 {
    record.get("id").and_then(|id| crate::format::numeric(id)).map_or(0, |id| id as i64)
}

/// The tenants $user_id is an administrator of (PHP `adminTenants()`), by id.
async fn admin_tenant_ids(user_id: i64) -> laravel::Result<Vec<i64>> {
    db::table(PIVOT).filter(col("user_id").eq(user_id) & col("profile_key").eq(Profile::Admin.key())).pluck("tenant_id").await
}

/// Tenant id → profile key of the memberships of $user_id.
async fn profiles_of(user_id: i64) -> laravel::Result<IndexMap<i64, Option<String>>> {
    let rows = crate::table::rows(&db::table(PIVOT).select(["tenant_id", "profile_key"]).filter(col("user_id").eq(user_id))).await?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            let tenant = row.get("tenant_id").and_then(|id| crate::format::numeric(id))? as i64;
            Some((tenant, row.get("profile_key").and_then(Value::as_str).map(str::to_owned)))
        })
        .collect())
}

async fn find_user(id: i64) -> laravel::Result<Option<NoerdUser>> {
    NoerdUser::find(id).await
}

/// PHP `canManageAccount()`: name, e-mail and username belong to the person.
fn can_manage_account(call: &Call, admin: &NoerdUser, user_id: Option<i64>) -> bool {
    admin.super_admin || (user_id == Some(admin.id) && !crate::impersonation::active(&call.ctx().session))
}

/// PHP `NoerdUserAdministrationService::canSetPassword()`.
async fn can_set_password(call: &Call, admin: &NoerdUser, user_id: i64) -> laravel::Result<bool> {
    if !crate::config::password_login() || !admin.is_admin_of(call.tenant_id()).await? {
        return Ok(false);
    }
    Ok(admin.super_admin || (user_id == admin.id && !crate::impersonation::active(&call.ctx().session)))
}

/// PHP `NoerdUserAdministrationService::canDeleteAccount()`.
fn can_delete_account(admin: &NoerdUser, user: &NoerdUser) -> bool {
    admin.super_admin && user.id != admin.id && !user.super_admin
}

/// The label of a profile key in the reader's language; an unregistered key shows as itself.
fn profile_label(call: &Call, key: &str) -> String {
    crate::registry::profiles().all().into_iter().find(|(known, _)| known == key).map_or_else(|| key.to_owned(), |(_, label)| call.t(&label))
}

/// PHP `assignableTenants()`: the tenants the administrator may give access to, by name.
async fn assignable_tenants(admin: &NoerdUser, user_id: Option<i64>, selected: Option<i64>) -> laravel::Result<Vec<(i64, String)>> {
    let mut ids = admin_tenant_ids(admin.id).await?;
    if admin.super_admin {
        ids.extend(selected);
        if let Some(user_id) = user_id {
            ids.extend(profiles_of(user_id).await?.into_keys());
        }
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = crate::table::rows(&db::table("noerd_tenants").select(["id", "name"]).filter(col("id").is_in(ids.clone()))).await?;
    let mut tenants: Vec<(i64, String)> = Vec::new();
    for id in ids {
        if tenants.iter().any(|(known, _)| *known == id) {
            continue;
        }
        if let Some(row) = rows.iter().find(|row| row.get("id").and_then(Value::as_i64) == Some(id)) {
            tenants.push((id, row.get("name").and_then(Value::as_str).unwrap_or_default().to_owned()));
        }
    }
    tenants.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(tenants)
}

/// PHP `NoerdUserResource::memberships()`: the memberships the form shows for $profiles (none for a new account).
async fn memberships_of(call: &Call, admin: &NoerdUser, profiles: &IndexMap<i64, Option<String>>) -> laravel::Result<Value> {
    let mut ids = admin_tenant_ids(admin.id).await?;
    if admin.super_admin {
        ids.extend(call.ctx().tenant_id());
        ids.extend(profiles.keys().copied());
    }
    let multiple = crate::tenancy::multiple();
    let mut memberships = Map::new();
    for id in ids {
        let key = id.to_string();
        if memberships.contains_key(&key) {
            continue;
        }
        let profile = profiles.get(&id).cloned().flatten().unwrap_or_else(|| Profile::User.key().to_owned());
        memberships.insert(key, json!({ "has_access": !multiple || profiles.contains_key(&id), "profile": profile }));
    }
    Ok(Value::Object(memberships))
}

/// PHP `assignableMemberships()`: the requested memberships narrowed to the tenants the administrator may assign.
async fn assignable_memberships(admin: &NoerdUser, user_id: Option<i64>, selected: i64, requested: Option<&Value>, creating: bool) -> laravel::Result<Memberships> {
    let multiple = crate::tenancy::multiple();
    let mut memberships = Memberships::new();
    for (id, _) in assignable_tenants(admin, user_id, Some(selected)).await? {
        let value = requested.and_then(|requested| requested.get(id.to_string())).filter(|value| value.is_object() || value.is_array());
        let value = match value {
            Some(value) => value.clone(),
            None if multiple || !creating => continue,
            None => json!({}),
        };
        let has_access = !multiple || truthy(value.get("has_access"));
        let profile = value.get("profile").map(text).unwrap_or_else(|| Profile::User.key().to_owned());
        memberships.insert(id, (has_access, profile));
    }
    Ok(memberships)
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        Value::Bool(flag) => if *flag { "1".into() } else { String::new() },
        other => other.to_string(),
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().unwrap_or_default() != 0.0,
        Some(Value::String(text)) => !text.is_empty() && text != "0",
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        _ => false,
    }
}

/// PHP `normalized()`: username only with username logins, trimmed and in lower case.
fn normalized(mut data: Record) -> Record {
    if !crate::config::username_login() {
        data.shift_remove("username");
    } else if let Some(Value::String(username)) = data.get("username") {
        let username = username.trim().to_lowercase();
        data.insert("username".into(), if username.is_empty() { Value::Null } else { json!(username) });
    }
    if let Some(Value::String(email)) = data.get("email") {
        let email = email.trim().to_owned();
        data.insert("email".into(), json!(email));
    }
    data
}

fn rules(list: &[&str]) -> Vec<Rule> {
    list.iter().filter_map(|rule| Rule::parse(rule)).collect()
}

/// The validation of an account: the rules the validator runs, then the lookups it cannot (`unique`, free as a
/// username), in the order of the attributes.
struct AccountValidation<'a> {
    call: &'a Call,
    rules: Vec<(String, Vec<Rule>)>,
    /// Columns whose value must be free in `noerd_users`, but for $ignore.
    unique: Vec<&'static str>,
    ignore: Option<i64>,
    attributes: HashMap<String, String>,
}

impl<'a> AccountValidation<'a> {
    fn new(call: &'a Call, ignore: Option<i64>) -> Self {
        Self { call, rules: Vec::new(), unique: Vec::new(), ignore, attributes: HashMap::new() }
    }

    /// PHP `identityRules()`.
    fn identity(mut self) -> Self {
        if crate::config::username_login() {
            self.rules.push(("email".into(), rules(&["nullable", "string", "email", "max:255"])));
            let mut username = rules(&["required", "string", &format!("max:{USERNAME_MAX_LENGTH}")]);
            username.push(Rule::Regex(USERNAME_PATTERN.into()));
            self.rules.push(("username".into(), username));
            self.unique = vec!["email", "username"];
        } else {
            self.rules.push(("email".into(), rules(&["required", "string", "email", "max:255"])));
            self.unique = vec!["email"];
        }
        self
    }

    /// PHP `membershipRules()`.
    fn memberships(mut self, memberships: &Memberships) -> Self {
        let keys: Vec<String> = crate::registry::profiles().all().into_iter().map(|(key, _)| key).collect();
        for (tenant, (has_access, _)) in memberships {
            if *has_access {
                self.rules.push((format!("memberships.{tenant}.profile"), vec![Rule::Required, Rule::In(keys.clone())]));
            }
        }
        self
    }

    fn rule(mut self, attribute: &str, list: Vec<Rule>) -> Self {
        self.rules.push((attribute.to_owned(), list));
        self
    }

    async fn validate(self, data: &Value, extra: ValidationErrors) -> Result<()> {
        let locale = self.call.ctx().locale.clone();
        let mut errors = crate::validation::validate(data, &self.rules, &HashMap::new(), &self.attributes, &locale).err().unwrap_or_default();
        for column in &self.unique {
            let Some(value) = data.get(*column).and_then(Value::as_str).filter(|value| !value.is_empty()) else { continue };
            let mut taken = db::table(TABLE).filter(col(*column).eq(value.to_owned()));
            if let Some(ignore) = self.ignore {
                taken = taken.filter(col("id").ne(ignore));
            }
            if taken.exists().await? {
                errors.entry((*column).to_owned()).or_default().push(crate::validation::line(&locale, "unique", column));
            }
            // PHP `FreeAsUsername`: without username logins an e-mail address must not be another account's username.
            if *column == "email" && !crate::config::username_login() {
                let mut taken = db::table(TABLE).filter(col("username").eq(value.trim().to_lowercase()));
                if let Some(ignore) = self.ignore {
                    taken = taken.filter(col("id").ne(ignore));
                }
                if taken.exists().await? {
                    errors.entry("email".to_owned()).or_default().push(crate::validation::line(&locale, "unique", "email"));
                }
            }
        }
        for (attribute, messages) in extra {
            errors.entry(attribute).or_default().extend(messages);
        }
        if errors.is_empty() {
            return Ok(());
        }
        let order: Vec<&String> = self.rules.iter().map(|(attribute, _)| attribute).collect();
        let mut ordered = ValidationErrors::new();
        for attribute in &order {
            if let Some(messages) = errors.shift_remove(*attribute) {
                ordered.insert((*attribute).clone(), messages);
            }
        }
        ordered.extend(errors);
        Err(ResourceError::Validation(ordered))
    }
}

/// PHP `NoerdTenant::wouldLoseLastAdmin()`.
async fn would_lose_last_admin(tenant_id: i64, user_id: i64, profile: Option<&str>) -> laravel::Result<bool> {
    if profile == Some(Profile::Admin.key()) {
        return Ok(false);
    }
    let admins: Vec<i64> = db::table(PIVOT).filter(col("tenant_id").eq(tenant_id) & col("profile_key").eq(Profile::Admin.key())).pluck("user_id").await?;
    Ok(admins.contains(&user_id) && admins.iter().all(|id| *id == user_id))
}

async fn tenant(id: i64) -> laravel::Result<Option<NoerdTenant>> {
    NoerdTenant::find(id).await
}

/// PHP `applyMemberships()`.
async fn apply_memberships(admin: &NoerdUser, user: &NoerdUser, selected: i64, memberships: &Memberships, remove_unchecked: bool) -> laravel::Result<()> {
    let assignable: Vec<i64> = assignable_tenants(admin, Some(user.id), Some(selected)).await?.into_iter().map(|(id, _)| id).collect();
    for (tenant_id, (has_access, profile)) in memberships {
        if !assignable.contains(tenant_id) {
            continue;
        }
        let Some(tenant) = tenant(*tenant_id).await? else { continue };
        if *has_access {
            if !tenant.add_member(user, Some(profile)).await? {
                tenant.set_member_profile(user, Some(profile)).await?;
            }
        } else if remove_unchecked && user.id != admin.id {
            tenant.remove_member(user).await?;
        }
    }
    Ok(())
}

impl NoerdUserResource {
    /// PHP `NoerdUserAccountService::create()`.
    async fn create(call: &Call, data: Record) -> Result<Record> {
        let admin = admin(call)?;
        let selected = call.tenant_id();
        let data = normalized(data);
        let existing = if crate::config::username_login() {
            NoerdUser::find_for_login(data.get("username").and_then(Value::as_str).unwrap_or_default()).await?
        } else {
            NoerdUser::find_by_email(data.get("email").and_then(Value::as_str).unwrap_or_default()).await?
        };
        if existing.as_ref().is_some_and(|user| user.super_admin) {
            return Err(ResourceError::Forbidden(String::new()));
        }
        let memberships = assignable_memberships(admin, existing.as_ref().map(|user| user.id), selected, data.get("memberships"), true).await?;

        let mut validation = AccountValidation::new(call, existing.as_ref().map(|user| user.id)).identity().memberships(&memberships).rule("access", rules(&["array", "min:1"]));
        validation.attributes.insert("access".into(), "tenant access".into());
        let languages: Vec<String> = match crate::picklists::options(crate::picklists::USER_LANGUAGES, crate::picklists::PicklistCall::new(call.ctx())).await? {
            Some(options) => options.iter().filter_map(|option| option.get("value")).map(text).collect(),
            None => Vec::new(),
        };
        if existing.is_none() {
            validation = validation
                .rule("name", rules(&["required", "string", "max:255"]))
                .rule("locale", vec![Rule::Required, Rule::In(languages)])
                .rule("format_locale", vec![Rule::Required, Rule::In(crate::formatting::SUPPORTED_LOCALES.iter().map(|locale| (*locale).to_owned()).collect())]);
        }
        let access: Vec<Value> = memberships.values().map(|(has_access, _)| json!(has_access)).collect();
        let mut extra = ValidationErrors::new();
        if !access.iter().any(|value| value == &json!(true)) {
            extra.insert("access".into(), vec![call.ctx().t_with("The :attribute must have at least one true value.", &[("attribute", call.t("tenant access"))])]);
        }
        let mut checked = data.clone();
        checked.insert("memberships".into(), memberships_json(&memberships));
        checked.insert("access".into(), Value::Array(access));
        validation.validate(&Value::Object(checked), extra).await?;

        if let Some(existing) = existing {
            apply_memberships(admin, &existing, selected, &memberships, false).await?;
            return Ok(user_row(existing.id).await?);
        }

        let email = data.get("email").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();
        let password = if email.is_empty() { laravel::str::random(12) } else { laravel::str::random(32) };
        let hash = laravel::hash::make(&password).await?.into_string();
        let now = laravel::now();
        let id = db::table(TABLE)
            .insert_get_id(values! {
                name: data.get("name").map(text).unwrap_or_default(),
                email: if email.is_empty() { None } else { Some(email.clone()) },
                username: data.get("username").and_then(Value::as_str).map(str::to_owned),
                password: hash,
                super_admin: false,
                created_at: &now,
                updated_at: &now,
            }, "id")
            .await? as i64;
        let user = find_user(id).await?.ok_or(ResourceError::NotFound)?;
        apply_memberships(admin, &user, selected, &memberships, false).await?;
        let locale = data.get("locale").map(text).unwrap_or_default();
        let format_locale = data.get("format_locale").map(text).filter(|locale| crate::formatting::is_supported(Some(locale)));
        let format_locale = match format_locale {
            Some(locale) => locale,
            None => crate::formatting::tenant_locale(Some(selected), &call.ctx().locale).await?,
        };
        user.settings().await?;
        db::table("noerd_user_settings").filter(col("user_id").eq(user.id)).update(values! { locale: locale, format_locale: format_locale, updated_at: laravel::now() }).await?;
        if email.is_empty() {
            call.answer(format!(
                "{} {}",
                call.t("This account has no e-mail address, so no link could be sent. Hand this password to the person — it is shown only once:"),
                password
            ));
        }
        // The reset link and the "added to tenant" notice need mail, which noerd-rust does not send yet.
        Ok(user_row(user.id).await?)
    }

    /// PHP `NoerdUserAccountService::update()`.
    async fn update(call: &Call, record: Record, data: Record) -> Result<Record> {
        let admin = admin(call)?;
        let selected = call.tenant_id();
        let user = find_user(record_id(&record)).await?.ok_or(ResourceError::NotFound)?;
        let data = normalized(data);
        let memberships = assignable_memberships(admin, Some(user.id), selected, data.get("memberships"), false).await?;
        let manages = can_manage_account(call, admin, Some(user.id));
        let mut validation = AccountValidation::new(call, Some(user.id)).memberships(&memberships);
        if manages {
            let membership_rules = std::mem::take(&mut validation.rules);
            validation = validation.identity();
            let identity = std::mem::take(&mut validation.rules);
            validation.rules = membership_rules.into_iter().chain(identity).collect();
            if data.contains_key("name") {
                validation = validation.rule("name", rules(&["required", "string", "max:255"]));
            }
        } else {
            validation.unique.clear();
        }
        let mut checked = data.clone();
        checked.insert("memberships".into(), memberships_json(&memberships));
        validation.validate(&Value::Object(checked), ValidationErrors::new()).await?;

        let mut messages = ValidationErrors::new();
        let assignable = assignable_tenants(admin, Some(user.id), Some(selected)).await?;
        for (tenant_id, (has_access, profile)) in &memberships {
            let Some((_, name)) = assignable.iter().find(|(id, _)| id == tenant_id) else { continue };
            if !*has_access && user.id == admin.id {
                continue;
            }
            if would_lose_last_admin(*tenant_id, user.id, has_access.then_some(profile.as_str())).await? {
                messages.insert(
                    format!("memberships.{tenant_id}.profile"),
                    vec![call.ctx().t_with("This is the only administrator of :tenant. Assign another administrator first.", &[("tenant", name.clone())])],
                );
            }
        }
        if !messages.is_empty() {
            return Err(ResourceError::Validation(messages));
        }

        if manages {
            let mut columns = vec!["name", "email"];
            if crate::config::username_login() {
                columns.push("username");
            }
            let mut changes = Map::new();
            for column in columns {
                if let Some(value) = data.get(column) {
                    changes.insert(column.to_owned(), value.clone());
                }
            }
            if !changes.is_empty() {
                changes.insert("updated_at".into(), json!(crate::resources::gateway::now()));
                db::table(TABLE).filter(col("id").eq(user.id)).update(crate::table::values(&changes)).await?;
            }
        }
        apply_memberships(admin, &user, selected, &memberships, true).await?;
        Ok(user_row(user.id).await?)
    }
}

fn memberships_json(memberships: &Memberships) -> Value {
    Value::Object(memberships.iter().map(|(id, (has_access, profile))| (id.to_string(), json!({ "has_access": has_access, "profile": profile }))).collect())
}

async fn user_row(id: i64) -> laravel::Result<Record> {
    Ok(crate::table::rows(&db::table(TABLE).filter(col("id").eq(id))).await?.into_iter().next().unwrap_or_default())
}

/// PHP `NoerdUserResource::tenantOptions()`: the picklist of the access filter.
async fn tenant_options(call: crate::picklists::PicklistCall) -> laravel::Result<Vec<Value>> {
    let Some(user) = &call.ctx.user else { return Ok(Vec::new()) };
    if !crate::tenancy::multiple() {
        if !user.super_admin {
            return Ok(Vec::new());
        }
        let ids: Vec<i64> = db::table("noerd_tenants").pluck("id").await?;
        let mut options: Vec<Value> = ids.into_iter().map(|id| json!({ "value": id, "label": call.ctx.t("With access") })).collect();
        options.push(json!({ "value": WITHOUT_TENANT, "label": call.ctx.t("Without access") }));
        return Ok(options);
    }
    let query = if user.super_admin {
        db::table("noerd_tenants").select(["id", "name"]).order_by("id")
    } else {
        db::table("noerd_tenants").select(["id", "name"]).filter(col("id").is_in(admin_tenant_ids(user.id).await?))
    };
    let mut options: Vec<Value> = crate::table::rows(&query).await?.into_iter().map(|row| json!({ "value": row.get("id"), "label": row.get("name") })).collect();
    if user.super_admin {
        options.push(json!({ "value": WITHOUT_TENANT, "label": call.ctx.t("Without tenant") }));
    }
    Ok(options)
}

pub fn register_picklists() {
    crate::picklists::register(TENANT_OPTIONS, tenant_options);
}

impl Resource for NoerdUserResource {
    fn key(&self) -> &'static str {
        "noerd_user"
    }

    fn model(&self) -> ModelSpec {
        ModelSpec::plain("Noerd\\Models\\NoerdUser", TABLE)
            .hidden(&["password", "remember_token"])
            .cast("email_verified_at", Cast::DateTime)
            .cast("super_admin", Cast::Bool)
    }

    fn list_yaml(&self) -> Option<&'static str> {
        Some("noerd::noerd-users-list")
    }

    fn detail_yaml(&self) -> Option<&'static str> {
        Some("noerd::noerd-user-detail")
    }

    fn contract(&self) -> Value {
        json!({
            "label": "user",
            "operations": ["list", "get", "create", "update", "delete"],
            "tenantColumn": null,
            "fields": {
                "name": { "type": "string", "nullable": true, "sortable": true, "max": 255 },
                "email": { "type": "string", "nullable": true, "sortable": true, "max": 255 },
                "username": { "type": "string", "nullable": true, "sortable": true, "max": USERNAME_MAX_LENGTH },
                "locale": { "type": "string", "nullable": true, "createOnly": true },
                "format_locale": { "type": "string", "nullable": true, "createOnly": true },
                "send_password_reset_mail": { "type": "boolean", "nullable": true, "createOnly": true },
                "memberships": { "type": "map", "nullable": true, "description": "Tenant id => {has_access, profile}: the memberships the administrator sets." },
                "profile_for_tenant": { "type": "mixed", "readOnly": true, "description": "The profile of the account in the tenant the administrator works in: {badge, text}." },
                "last_login_at": { "type": "datetime", "nullable": true, "readOnly": true, "sortable": true, "description": "When the person last signed in." },
            },
            "filters": {
                "tenant_id": { "type": "string", "nullable": true },
            },
        })
    }

    fn owns_model(&self) -> bool {
        false
    }

    fn related_columns(&self) -> Vec<(&'static str, Vec<&'static str>)> {
        vec![("latestLogin", vec!["created_at"])]
    }

    fn new_query(&self, call: &Call) -> laravel::db::Builder {
        let query = call.model.query(None);
        match &call.ctx().user {
            None => query.filter(col("noerd_users.id").is_in(Vec::<i64>::new())),
            Some(user) if user.super_admin => query,
            Some(user) => query.filter(col("noerd_users.super_admin").eq(false)).filter(
                col("noerd_users.id").is_in(
                    db::table(PIVOT).select(["user_id"]).filter(
                        col("tenant_id")
                            .is_in(db::table(PIVOT).select(["tenant_id"]).filter(col("user_id").eq(user.id) & col("profile_key").eq(Profile::Admin.key()))),
                    ),
                ),
            ),
        }
    }

    fn apply_filters(&self, call: &Call, mut query: laravel::db::Builder, filters: &Map<String, Value>) -> laravel::db::Builder {
        let tenant = filters.get("tenant_id").map(text).unwrap_or_default();
        if tenant == WITHOUT_TENANT {
            query = if call.ctx().user.as_ref().is_some_and(|user| user.super_admin) {
                query.filter(col("noerd_users.id").is_not_in(db::table(PIVOT).select(["user_id"])))
            } else {
                query.filter(col("noerd_users.id").is_in(Vec::<i64>::new()))
            };
        } else if let Ok(id) = tenant.trim().parse::<i64>()
            && id > 0
        {
            query = query.filter(col("noerd_users.id").is_in(db::table(PIVOT).select(["user_id"]).filter(col("tenant_id").eq(id))));
        }
        for filter in call.list_filters() {
            if filter.name == "tenant_id" {
                continue;
            }
            if let Some(value) = filters.get(&filter.name).filter(|value| !value.is_null()) {
                query = query.filter(col(call.model.qualify(&filter.name)).eq(scalar_value(value)));
            }
        }
        query
    }

    fn order(&self, call: &Call, query: laravel::db::Builder, sort: Option<&str>, direction: &str) -> laravel::db::Builder {
        if sort != Some("last_login_at") {
            return match sort.filter(|sort| call.resource_sort_columns().iter().any(|column| column == sort)) {
                Some(sort) => {
                    let column = call.model.qualify(sort);
                    let ordered = if direction == "desc" { query.order_by(col(column).desc()) } else { query.order_by(col(column).asc()) };
                    ordered.order_by(col(call.model.qualify("id")).asc())
                }
                None => query.order_by(col(call.model.qualify("id")).desc()),
            };
        }
        let latest = db::table("noerd_logins").select(["created_at"]).filter(col("user_id").eq(col("noerd_users.id"))).order_by(col("created_at").desc()).limit(1);
        let ordered = if direction == "desc" { query.order_by(expr(latest).desc()) } else { query.order_by(expr(latest).asc()) };
        ordered.order_by(col("noerd_users.id").asc())
    }

    fn hidden_values(&self) -> &'static [&'static str] {
        &WRITE_ONLY
    }

    fn load<'a>(&'a self, call: &'a Call, records: &'a mut [Record]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let Some(admin) = call.ctx().user.clone() else { return Ok(()) };
            for record in records.iter_mut() {
                let id = record_id(record);
                let profiles = profiles_of(id).await?;
                let login: Option<Value> = crate::table::rows(&db::table("noerd_logins").select(["created_at"]).filter(col("user_id").eq(id)).order_by(col("created_at").desc()).order_by(col("id").desc()).limit(1))
                    .await?
                    .into_iter()
                    .next()
                    .and_then(|row| row.get("created_at").cloned());
                let key = call.ctx().tenant_id().and_then(|tenant| profiles.get(&tenant).cloned().flatten());
                let label = key.as_deref().map(|key| profile_label(call, key)).unwrap_or_default();
                let super_admin = truthy(record.get("super_admin"));
                let profile = if super_admin { json!({ "badge": call.t("Super Admin"), "text": label }) } else { json!({ "badge": label, "text": "" }) };
                record.insert(LOADED_MEMBERSHIPS.into(), memberships_of(call, &admin, &profiles).await?);
                record.insert(LOADED_TENANTS.into(), json!(profiles.keys().collect::<Vec<_>>()));
                record.insert(LOADED_LOGIN.into(), login.unwrap_or(Value::Null));
                record.insert(LOADED_PROFILE.into(), profile);
            }
            Ok(())
        })
    }

    fn current_value(&self, _call: &Call, record: &Record, field: &str) -> Value {
        match field {
            "last_login_at" => record.get(LOADED_LOGIN).cloned().unwrap_or(Value::Null),
            "memberships" => record.get(LOADED_MEMBERSHIPS).cloned().unwrap_or(Value::Null),
            "profile_for_tenant" => record.get(LOADED_PROFILE).cloned().unwrap_or(Value::Null),
            field if WRITE_ONLY.contains(&field) => Value::Null,
            field => crate::link::data_get(&Value::Object(record.clone()), field).cloned().unwrap_or(Value::Null),
        }
    }

    fn defaults<'a>(&'a self, call: &'a Call, _given: &'a Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(async move {
            let admin = admin(call)?;
            let mut defaults = Record::new();
            defaults.insert("locale".into(), json!(crate::picklists::default_user_language(call.tenant_id()).await?));
            defaults.insert("format_locale".into(), json!(crate::formatting::tenant_locale(Some(call.tenant_id()), &call.ctx().locale).await?));
            defaults.insert("send_password_reset_mail".into(), json!(true));
            defaults.insert("memberships".into(), memberships_of(call, admin, &IndexMap::new()).await?);
            Ok(defaults)
        })
    }

    fn perform_create<'a>(&'a self, call: &'a Call, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(Self::create(call, data))
    }

    fn perform_update<'a>(&'a self, call: &'a Call, record: Record, data: Record) -> BoxFuture<'a, Result<Record>> {
        Box::pin(Self::update(call, record, data))
    }

    fn perform_delete<'a>(&'a self, call: &'a Call, record: &'a Record) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let admin = admin(call)?;
            let tenant = tenant(call.tenant_id()).await?.ok_or(ResourceError::NotFound)?;
            if !admin.is_admin_of(tenant.id).await? {
                return Err(ResourceError::Forbidden(String::new()));
            }
            let user = find_user(record_id(record)).await?.ok_or(ResourceError::NotFound)?;
            tenant.remove_member(&user).await?;
            call.answer(if crate::tenancy::multiple() { call.t("Removed from tenant") } else { call.t("Access removed") });
            Ok(())
        })
    }

    fn deletion_blocker<'a>(&'a self, call: &'a Call, record: &'a Record) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            let id = record_id(record);
            if call.ctx().user.as_ref().is_some_and(|user| user.id == id) {
                return Ok(Some(call.t("You cannot remove your own access.")));
            }
            let tenant = match call.ctx().tenant_id() {
                Some(tenant_id) => tenant(tenant_id).await?,
                None => None,
            };
            let Some(tenant) = tenant else {
                return Ok(Some(call.t("This account has no access to the selected tenant.")));
            };
            if !db::table(PIVOT).filter(col("user_id").eq(id) & col("tenant_id").eq(tenant.id)).exists().await? {
                return Ok(Some(call.t("This account has no access to the selected tenant.")));
            }
            if would_lose_last_admin(tenant.id, id, None).await? {
                return Ok(Some(call.ctx().t_with("This is the only administrator of :tenant. Assign another administrator first.", &[("tenant", tenant.name.clone())])));
            }
            Ok(None)
        })
    }

    fn actions(&self) -> Vec<crate::resources::ResourceAction> {
        vec![crate::resources::ResourceAction {
            name: "login_as_user",
            label: "Login as user",
            description: "Signs the administrator in as this account in the selected tenant, until they stop.",
            confirm: Some("Do you really want to log in as this user?"),
            needs_record: true,
            dialog: None,
            bulk: false,
            permission: Operation::Update,
            channels: &["screen"],
        }]
    }

    /// PHP `LoginAsUser`: sign the administrator in as the account, in the selected tenant, until they stop.
    fn run_action<'a>(&'a self, call: &'a Call, action: &'a str, record: Option<&'a Record>, step: &'a crate::resources::Step<'a>) -> BoxFuture<'a, Result<crate::resources::StepAnswer>> {
        Box::pin(async move {
            if action != "login_as_user" {
                return Err(ResourceError::NotFound);
            }
            let user = find_user(record.map(record_id).unwrap_or_default()).await?.ok_or(ResourceError::NotFound)?;
            if !user.super_admin && !user.is_member_of(call.tenant_id()).await? {
                return Ok(crate::resources::StepAnswer {
                    message: Some(call.t("This user does not belong to the selected tenant. Select one of their tenants to sign in as them.")),
                    ..Default::default()
                });
            }
            crate::impersonation::start(step.auth, step.request, &user).await?;
            Ok(crate::resources::StepAnswer { url: crate::link::url("noerd.apps", &Map::new()), ..Default::default() })
        })
    }

    fn permitted_for<'a>(&'a self, call: &'a Call, _operation: Operation) -> BoxFuture<'a, laravel::Result<Option<bool>>> {
        Box::pin(async move { Ok(Some(call.ctx().is_admin().await?)) })
    }

    fn detail_layout<'a>(&'a self, call: &'a Call, mut layout: Value, _query: &'a Map<String, Value>, model_id: Option<&'a str>) -> BoxFuture<'a, Result<Value>> {
        Box::pin(async move {
            let admin = admin(call)?;
            let user = match model_id.and_then(|id| id.parse::<i64>().ok()) {
                Some(id) => {
                    let found: Option<i64> = self.new_query(call).filter(col("noerd_users.id").eq(id)).value("noerd_users.id").await?;
                    match found {
                        Some(id) => find_user(id).await?,
                        None => None,
                    }
                }
                None => None,
            };
            let locked = user.as_ref().is_some_and(|user| !can_manage_account(call, admin, Some(user.id)));
            let mut drop: Vec<&str> = Vec::new();
            if !crate::config::username_login() {
                drop.push("username");
            }
            if user.is_some() {
                drop.extend(NEW_ACCOUNT_FIELDS);
            }
            let multiple = crate::tenancy::multiple();
            let tenants: Vec<Value> = assignable_tenants(admin, user.as_ref().map(|user| user.id), call.ctx().tenant_id())
                .await?
                .into_iter()
                .map(|(id, name)| json!({ "id": id, "name": name }))
                .collect();
            let profile_options: Vec<Value> = crate::registry::profiles().all().into_iter().map(|(key, label)| json!({ "value": key, "label": call.t(&label) })).collect();
            let fields: Vec<Value> = layout
                .get("fields")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|field| !field.get("field").and_then(Value::as_str).is_some_and(|name| drop.contains(&name)))
                .map(|mut field| {
                    let name = field.get("field").and_then(Value::as_str).unwrap_or_default().to_owned();
                    if locked && ACCOUNT_FIELDS.contains(&name.as_str()) {
                        field["readOnly"] = json!(true);
                    } else if field.get("type").and_then(Value::as_str) == Some("tenantAccess") {
                        if !multiple {
                            field["label"] = json!("Profile");
                            field["single"] = json!(true);
                        }
                        field["tenants"] = json!(tenants);
                        field["profileOptions"] = json!(profile_options);
                    }
                    field
                })
                .collect();
            let mut fields = fields;
            if locked {
                fields.insert(0, json!({ "type": "notice", "span": 12, "label": "Name, e-mail and username belong to the person — they change them in their profile." }));
            }
            layout["fields"] = Value::Array(fields);

            let may_set_password = match &user {
                Some(user) => can_set_password(call, admin, user.id).await?,
                None => false,
            };
            let tabs: Vec<Value> = layout
                .get("tabs")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|tab| tab.get("route").and_then(Value::as_str) != Some("noerd.user.password") || may_set_password)
                .collect();
            layout["tabs"] = if tabs.len() < 2 { json!([]) } else { Value::Array(tabs) };
            let may_delete = user.as_ref().is_some_and(|user| can_delete_account(admin, user));
            let actions: Vec<Value> = layout
                .get("actions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|action| action.get("route").and_then(Value::as_str) != Some("noerd.user.delete") || may_delete)
                .collect();
            layout["actions"] = Value::Array(actions);
            layout["deleteLabel"] = json!(if multiple { "Remove from tenant" } else { "Remove access" });
            layout["deleteMessage"] = json!(if multiple { "Remove this user from the tenant?" } else { "Remove this user's access?" });
            Ok(layout)
        })
    }
}
