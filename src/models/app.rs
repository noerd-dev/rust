use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// An app of the installation (`CUSTOMER`, `SETUP`, …): one entry of the
/// app bar (`noerd_apps`).
#[model]
pub struct NoerdApp {
    pub id: i64,
    pub title: String,
    pub name: String,
    pub icon: Option<String>,
    pub route: Option<String>,
    #[default]
    pub is_active: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl NoerdApp {
    /// The app's module is installed here: its route is registered (PHP `isInstalled`).
    pub fn is_installed(&self) -> bool {
        self.route.as_deref().is_some_and(|route| !route.is_empty() && crate::routes::has(route))
    }

    /// The app named $name, compared trimmed and case-insensitively (PHP `namedAny`).
    pub async fn named(name: &str) -> laravel::Result<Option<Self>> {
        let wanted = name.trim().to_lowercase();
        Ok(Self::query().order_by("id").get().await?.into_iter().find(|app| app.name.trim().to_lowercase() == wanted))
    }

    /// The apps named $names, in the order of $names; unknown names are left out.
    pub async fn named_any(names: &[String]) -> laravel::Result<Vec<Self>> {
        let apps = Self::query().order_by("id").get().await?;
        Ok(names
            .iter()
            .filter_map(|name| {
                let wanted = name.trim().to_lowercase();
                apps.iter().find(|app| app.name.trim().to_lowercase() == wanted).cloned()
            })
            .collect())
    }

    /// The app named $name, created in its canonical shape when it is missing.
    pub async fn ensure(name: &str, title: &str, icon: &str, route: &str) -> laravel::Result<Self> {
        if let Some(app) = Self::named(name).await? {
            return Ok(app);
        }

        create!(NoerdApp { name, title, icon, route, is_active: true }).await
    }
}

#[factory(NoerdApp)]
pub struct NoerdAppFactory;

impl NoerdAppFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<NoerdApp> {
        let name = fake.unique().word().to_uppercase();

        create!(NoerdApp {
            title: name.clone(),
            name,
            icon: "noerd::icons.app",
            route: "noerd.apps",
            is_active: true,
        })
    }
}
