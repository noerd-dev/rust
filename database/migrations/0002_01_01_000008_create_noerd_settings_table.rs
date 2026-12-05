use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_settings", |table| {
            table.id();
            table.foreign_id("tenant_id").unique().references("tenants").cascade_on_delete();
            table.string("currency").length(3).default("EUR");
            table.string("locale").length(10).nullable();
            table.string("default_language").length(10).nullable();
            table.string("detail_theme").nullable();
            table.boolean("detail_theme_enforced").default(false);
            table.timestamps();
        })
        .await
}
