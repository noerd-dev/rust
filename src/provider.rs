use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::route;
use crate::middleware::{ensure_tenant_membership, follow_tenant_selection, noerd_authenticate, redirect_if_noerd_authenticated};

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers noerd with an application: its migrations, routes, translations and assets.
///
/// The application keeps two things for itself: the session guard of
/// [`NoerdUser`](crate::NoerdUser) (`auth.session::<model::Users<noerd::NoerdUser>>()`)
/// and [`shared_props`](crate::shared_props) / [`root_view`](crate::root_view)
/// in its `HandleInertiaRequests`.
pub struct NoerdServiceProvider;

impl ServiceProvider for NoerdServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.migrations().add(migrations());
        app.routing().assets("noerd", laravel::embed!("public"));

        crate::app_configs::loader::add_module_root(concat!(env!("CARGO_MANIFEST_DIR"), "/app-configs"));
        crate::i18n::add("noerd/noerd-php", "de", include_str!("../resources/lang/de.json"));
        crate::i18n::add("noerd/noerd-php", "es", include_str!("../resources/lang/es.json"));
        crate::i18n::add("noerd/noerd-php", "fr", include_str!("../resources/lang/fr.json"));

        crate::setup::register();

        app.routing().web(|router| {
            route!(router, get, "noerd.brand.css", "/noerd/brand.css", crate::shared::brand_css);

            router.without_middleware::<laravel::http::middleware::PreventRequestForgery>().group(|router| {
                let base = crate::api::BASE;
                route!(router, get, "noerd.resources.index", &format!("{base}/{{plural}}"), crate::api::index);
                route!(router, post, "noerd.resources.store", &format!("{base}/{{plural}}"), crate::api::store);
                route!(router, get, "noerd.resources.schema", &format!("{base}/{{plural}}/schema"), crate::api::schema);
                route!(router, get, "noerd.resources.options", &format!("{base}/{{plural}}/options/{{field}}"), crate::api::options);
                route!(router, post, "noerd.resources.preview", &format!("{base}/{{plural}}/preview/{{field}}"), crate::api::preview);
                route!(router, get, "noerd.resources.show", &format!("{base}/{{plural}}/{{id}}"), crate::api::show);
                route!(router, put, "noerd.resources.update", &format!("{base}/{{plural}}/{{id}}"), crate::api::update);
                router.patch(&format!("{base}/{{plural}}/{{id}}"), crate::api::update);
                route!(router, delete, "noerd.resources.destroy", &format!("{base}/{{plural}}/{{id}}"), crate::api::destroy);
                route!(router, post, "noerd.resources.action", &format!("{base}/{{plural}}/{{id}}/actions/{{action}}"), crate::api::act);
                route!(router, post, "noerd.resources.action.type", &format!("{base}/{{plural}}/actions/{{action}}"), crate::api::act);
                route!(router, post, "noerd.resources.dialog", &format!("{base}/{{plural}}/{{id}}/dialogs/{{dialog}}"), crate::api::act);
                route!(router, post, "noerd.resources.dialog.type", &format!("{base}/{{plural}}/dialogs/{{dialog}}"), crate::api::act);
                route!(router, get, "noerd.resources.lookup", &format!("{base}/{{plural}}/{{id}}/lookups/{{lookup}}"), crate::api::look_up);
                route!(router, get, "noerd.resources.lookup.type", &format!("{base}/{{plural}}/lookups/{{lookup}}"), crate::api::look_up);
                crate::custom_pages::api_routes(router);
            });

            router.middleware(redirect_if_noerd_authenticated).group(|router| {
                route!(router, get, "noerd.login", "/noerd/login", crate::auth::login_page);
                route!(router, post, "noerd.login.store", "/noerd/login", crate::auth::login);
                route!(router, get, "noerd.password.request", "/noerd/forgot-password", crate::auth::forgot_password_page);
                route!(router, post, "noerd.password.email", "/noerd/forgot-password", crate::auth::forgot_password);
                route!(router, get, "noerd.password.reset", "/noerd/reset-password/{token}", crate::auth::reset_password_page);
                route!(router, post, "noerd.password.update", "/noerd/reset-password", crate::auth::reset_password);
            });

            router.middleware(noerd_authenticate).group(|router| {
                route!(router, post, "noerd.logout", "/noerd/logout", crate::auth::logout);
                route!(router, get, "noerd.no-tenant", "/noerd/no-tenant", crate::home::no_tenant);
            });

            router.middleware(noerd_authenticate).middleware(ensure_tenant_membership).group(|router| {
                route!(router, post, "noerd.tenant.switch", "/noerd/tenant", crate::home::switch_tenant);

                router.middleware(follow_tenant_selection).group(|router| {
                    route!(router, get, "noerd.apps", "/noerd/apps", crate::home::apps);
                    route!(router, post, "noerd.apps.open", "/noerd/apps/{app}", crate::home::open);
                    route!(router, post, "noerd.shell.state", "/noerd/shell/state", crate::home::shell_state);
                    crate::screens::saved_filter_routes(router);
                    route!(router, post, "noerd.impersonation.stop", "/noerd/impersonation/stop", crate::impersonation::stop_route);
                    router.middleware(crate::middleware::setup).group(|router| {
                        route!(router, get, "noerd.setup", "/noerd/setup", crate::setup::user_pages::to_users);
                        route!(router, get, "noerd.user.password", "/noerd/setup/users/{modelId}/password", crate::setup::user_pages::password_page);
                        route!(router, put, "noerd.user.password.update", "/noerd/setup/users/{modelId}/password", crate::setup::user_pages::update_password);
                        route!(router, get, "noerd.user.delete", "/noerd/setup/users/{modelId}/delete", crate::setup::user_pages::delete_page);
                        route!(router, delete, "noerd.user.delete.destroy", "/noerd/setup/users/{modelId}/delete", crate::setup::user_pages::destroy);
                        route!(router, get, "noerd.tenant-apps", "/noerd/setup/tenant-apps", crate::setup::tenant_apps::show);
                        route!(router, post, "noerd.tenant-apps.hidden", "/noerd/setup/tenant-apps/hidden", crate::setup::tenant_apps::hidden);
                        route!(router, post, "noerd.tenant-apps.order", "/noerd/setup/tenant-apps/order", crate::setup::tenant_apps::order);
                        route!(router, get, "noerd.system-settings", "/noerd/setup/system-settings", crate::setup::system_settings::show);
                        route!(router, post, "noerd.system-settings.update", "/noerd/setup/system-settings", crate::setup::system_settings::update);
                    });
                    crate::screens::noerd("/noerd/setup/users", "noerd_user").name("noerd.users").register(router);
                    crate::screens::noerd("/noerd/setup/tenants", "noerd_tenant").name("noerd.tenants").except(&["create", "store", "destroy"]).register(router);
                    crate::screens::noerd("/noerd/setup/languages", "noerd_language").name("noerd.languages").register(router);
                    route!(router, post, "noerd.language.select", "/noerd/setup/languages/select", crate::setup::language_switch::select);
                    crate::screens::noerd("/noerd/setup/collections", "noerd_collection_entry").name("noerd.collections").register(router);
                    router.middleware(crate::profile::profile).group(|router| {
                        use laravel::http::middleware::Throttle;
                        route!(router, get, "noerd.profile", "/noerd/user", crate::profile::show);
                        route!(router, put, "noerd.profile.update", "/noerd/user", crate::profile::update);
                        route!(router, put, "noerd.profile.password", "/noerd/user/password", crate::profile::password).middleware(Throttle::per_minute(6));
                        route!(router, post, "noerd.profile.verification", "/noerd/user/email-verification", crate::profile::send_verification).middleware(Throttle::per_minute(6));
                        route!(router, get, "noerd.profile.language", "/noerd/user/language", crate::profile::language);
                        route!(router, put, "noerd.profile.language.update", "/noerd/user/language", crate::profile::update_language);
                        route!(router, put, "noerd.profile.locale.update", "/noerd/user/locale", crate::profile::update_locale);
                        route!(router, get, "noerd.profile.tenants", "/noerd/user/tenants", crate::profile::tenants);
                        route!(router, get, "noerd.profile.delete", "/noerd/user/delete-account", crate::profile::delete_page);
                        route!(router, delete, "noerd.profile.destroy", "/noerd/user/delete-account", crate::profile::destroy).middleware(Throttle::per_minute(6));
                    });
                });
            });
        });
    }
}
