use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_user_settings", |table| {
            table.id();
            table.foreign_id("user_id").unique().references("noerd_users").cascade_on_delete();
            table.foreign_id("selected_tenant_id").nullable().references("tenants").null_on_delete();
            table.string("locale").length(5).default("en");
            table.string("format_locale").length(10).nullable();
            table.timestamps();
        })
        .await
}
