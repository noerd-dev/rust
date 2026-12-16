use laravel::db::{AnyTransaction, Driver};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("noerd_users", |table| {
            table.id();
            table.string("name");
            table.string("email").nullable().unique();
            table.string("username").nullable().unique();
            table.timestamp("email_verified_at").nullable();
            table.string("password");
            table.boolean("super_admin").default(false);
            table.remember_token();
            table.timestamps();
        })
        .await?;

    // PHP's schema has MySQL `timestamp` columns; the schema builder writes `datetime` there.
    if matches!(tx.driver(), Driver::MySql | Driver::MariaDb) {
        tx.query(
            "ALTER TABLE `noerd_users` MODIFY `email_verified_at` timestamp NULL, \
             MODIFY `created_at` timestamp NULL, MODIFY `updated_at` timestamp NULL",
        )
        .statement()
        .await?;
    }

    Ok(())
}
