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

        crate::setup::register();

        app.routing().web(|router| {
            route!(router, get, "noerd.brand.css", "/noerd/brand.css", crate::shared::brand_css);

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
                    router.middleware(crate::middleware::setup).group(|router| {
                        route!(router, get, "noerd.setup", "/noerd/setup", crate::setup::user_pages::to_users);
                        route!(router, get, "noerd.user.password", "/noerd/setup/users/{modelId}/password", crate::setup::user_pages::password_page);
                        route!(router, put, "noerd.user.password.update", "/noerd/setup/users/{modelId}/password", crate::setup::user_pages::update_password);
                        route!(router, get, "noerd.user.delete", "/noerd/setup/users/{modelId}/delete", crate::setup::user_pages::delete_page);
                        route!(router, delete, "noerd.user.delete.destroy", "/noerd/setup/users/{modelId}/delete", crate::setup::user_pages::destroy);
                    });
                    crate::screens::noerd("/noerd/setup/users", "noerd_user").name("noerd.users").register(router);
                    crate::screens::noerd("/noerd/setup/tenants", "noerd_tenant").name("noerd.tenants").except(&["create", "store", "destroy"]).register(router);
                    crate::screens::noerd("/noerd/setup/languages", "noerd_language").name("noerd.languages").register(router);
                    route!(router, post, "noerd.language.select", "/noerd/setup/languages/select", crate::setup::language_switch::select);
                    crate::screens::noerd("/noerd/setup/collections", "noerd_collection_entry").name("noerd.collections").register(router);
                });
            });
        });
    }
}
