use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_logins", |table| {
            table.id();
            table.foreign_id("user_id").references("noerd_users").cascade_on_delete();
            table.foreign_id("impersonated_by_id").nullable().references("noerd_users").null_on_delete();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.boolean("remember").default(false);
            table.timestamp("created_at").nullable();

            table.index(["user_id", "created_at"]);
        })
        .await?;

    // PHP's schema has a MySQL `timestamp` column; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query("ALTER TABLE `noerd_logins` MODIFY `created_at` timestamp NULL")
            .statement()
            .await?;
    }

    Ok(())
}
