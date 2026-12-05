use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::PreventRequestForgery;

use crate::screens::{self, Screens};
use crate::tenancy::{ensure_tenant_membership, noerd_authenticate, redirect_if_noerd_authenticated};

/// Registers noerd with an application: its migrations, screens, routes and assets.
///
/// The application keeps two things for itself: the session guard of
/// [`NoerdUser`](crate::NoerdUser) (`auth.session::<model::Users<noerd::NoerdUser>>()`)
/// and [`shared_props`](crate::shared_props) in its `HandleInertiaRequests`.
pub struct NoerdServiceProvider;

impl ServiceProvider for NoerdServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.migrations().add(laravel::db::migrations!("database/migrations"));
        app.routing().assets("noerd", laravel::embed!("public"));

        crate::app_config::add_root(concat!(env!("CARGO_MANIFEST_DIR"), "/app-configs"));
        crate::i18n::add("de", include_str!("../resources/lang/de.json"));
        crate::i18n::add("de", include_str!("../resources/modal/lang/de.json"));

        crate::auth::register();
        crate::shell::register();
        crate::screens::register("noerd::noerd-relation-field", crate::fields::RelationField);
        crate::screens::register("noerd::relation-box", crate::relation_box::RelationBox);
        crate::setup::register();

        app.routing().web(|route| {
            route.middleware(redirect_if_noerd_authenticated).group(|route| {
                Screens::new(route).page("noerd.login", crate::LOGIN_PATH, "noerd::auth.login");
            });

            route
                .middleware(noerd_authenticate)
                .middleware(ensure_tenant_membership)
                .group(|route| {
                    Screens::new(route).page("noerd-apps", crate::HOME_PATH, "noerd::noerd-apps");
                    crate::setup::routes(route);

                    route.get("/noerd/screen/{name}", screens::render_frame);
                    route.post("/noerd/screen/{name}/_action/{method}", screens::run_frame_action);
                    route.post("/noerd-modal/open", crate::modal::open);
                    route.post("/noerd-modal/fullscreen", crate::modal::fullscreen);
                });

            route
                .get("/noerd", async || laravel::http::Redirect::to(crate::HOME_PATH))
                .without_middleware::<PreventRequestForgery>();
        });
    }
}
