//! Storage adapter for spending::refund_links.
//!
//! A refund's link is the id list under `metadata.refund_of` on the refund.
//! What the refund inherits from its purchases (spending category or split
//! lines, and event) is written onto the refund's own rows, so every reader —
//! totals, budget, reports, exports, sync — sees it with no special case.
//! `refresh_refund_links_tx` keeps that true: the writes that change a
//! purchase's category, splits or event, an activity's type or amount, or
//! delete an activity, call it in their transaction. It holds each link to
//! the shared rule (`wealthfolio_spending::refund_links::linked_purchase_ids`):
//! purchases that are gone or no longer purchases leave their refunds, an
//! activity that is no longer a refund loses its link, and what is left
//! applies the inheritance again.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use anyhow::Result;
use async_trait::async_trait;
use diesel::prelude::*;
use diesel::sqlite::SqliteConnection;
use rust_decimal::Decimal;
use serde_json::Value;

use crate::activities::ActivityDB;
use crate::db::{write_actor::DbWriteTx, WriteHandle};
use crate::errors::StorageError;
use crate::schema::{
    accounts, activities, activity_taxonomy_assignments, spending_activity_events,
    spending_activity_splits,
};
use crate::spending::activity_assignments::{
    ActivityTaxonomyAssignmentDB, NewActivityTaxonomyAssignmentDB,
};
use crate::spending::activity_events::set_activity_event_tx;
use crate::spending::activity_splits::{
    clear_assignment_for_taxonomy_tx, replace_splits_for_activity_tx,
};
use crate::spending::activity_sync::should_sync_activity_local_id_outbox;
use crate::spending::deterministic_ids::activity_taxonomy_assignment_id;
use crate::sync::should_sync_outbox_for_activity;
use wealthfolio_core::activities::Activity;
use wealthfolio_core::errors::{DatabaseError, Error};
use wealthfolio_spending::activity_splits::NewActivitySplit;
use wealthfolio_spending::refund_links::{
    inherit, linked_purchase_ids, metadata_with_refund_of, refund_ids_in_metadata,
    refund_original_ids, InheritedCategory, InheritedEvent, PurchaseShare,
    RefundLinkRepositoryTrait, REFUND_OF_METADATA_KEY,
};

const SPENDING_TAXONOMY: &str = "spending_categories";

pub struct RefundLinkRepository {
    writer: WriteHandle,
}

impl RefundLinkRepository {
    pub fn new(writer: WriteHandle) -> Self {
        Self { writer }
    }
}

#[async_trait]
impl RefundLinkRepositoryTrait for RefundLinkRepository {
    async fn set_refund_originals(&self, refund_id: &str, original_ids: Vec<String>) -> Result<()> {
        let refund_id = refund_id.to_string();
        self.writer
            .exec_tx(move |tx| {
                let metadata = activities::table
                    .find(&refund_id)
                    .select(activities::metadata)
                    .first::<Option<String>>(tx.conn())
                    .optional()
                    .map_err(StorageError::from)?
                    .ok_or_else(|| {
                        Error::Database(DatabaseError::NotFound(
                            "Refund activity not found".to_string(),
                        ))
                    })?;
                write_refund_of_tx(tx, &refund_id, metadata.as_deref(), &original_ids)?;
                if !original_ids.is_empty() {
                    inherit_from_purchases_tx(tx, &refund_id, &original_ids)?;
                }
                Ok(())
            })
            .await
            .map_err(|e| anyhow::anyhow!(e))
    }
}

fn parse_metadata(metadata: Option<&str>) -> Option<Value> {
    metadata.and_then(|text| serde_json::from_str::<Value>(text).ok())
}

fn load_activity(
    conn: &mut SqliteConnection,
    activity_id: &str,
) -> wealthfolio_core::Result<Option<Activity>> {
    Ok(activities::table
        .find(activity_id)
        .select(ActivityDB::as_select())
        .first::<ActivityDB>(conn)
        .optional()
        .map_err(StorageError::from)?
        .map(Activity::from))
}

/// The purchases `refund` is linked to, by the shared rule, as stored now.
fn linked_purchases(
    conn: &mut SqliteConnection,
    refund: &Activity,
) -> wealthfolio_core::Result<Vec<String>> {
    let ids = refund_original_ids(refund);
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let purchases: Vec<Activity> = activities::table
        .filter(activities::id.eq_any(&ids))
        .select(ActivityDB::as_select())
        .load::<ActivityDB>(conn)
        .map_err(StorageError::from)?
        .into_iter()
        .map(Activity::from)
        .collect();
    let mut account_ids: Vec<&str> = purchases.iter().map(|p| p.account_id.as_str()).collect();
    account_ids.push(refund.account_id.as_str());
    let account_types: HashMap<String, String> = accounts::table
        .filter(accounts::id.eq_any(account_ids))
        .select((accounts::id, accounts::account_type))
        .load::<(String, String)>(conn)
        .map_err(StorageError::from)?
        .into_iter()
        .collect();
    let Some(refund_type) = account_types.get(&refund.account_id) else {
        return Ok(Vec::new());
    };
    let purchases: Vec<(&Activity, &str)> = purchases
        .iter()
        .filter_map(|p| {
            account_types
                .get(&p.account_id)
                .map(|kind| (p, kind.as_str()))
        })
        .collect();
    Ok(linked_purchase_ids(refund, refund_type, &purchases))
}

/// Whether the activity is a refund linked to a purchase, by the shared
/// rule. Rules leave such a refund alone: its category comes from them.
pub(crate) fn is_linked_refund(
    conn: &mut SqliteConnection,
    activity_id: &str,
) -> wealthfolio_core::Result<bool> {
    let Some(activity) = load_activity(conn, activity_id)? else {
        return Ok(false);
    };
    Ok(!linked_purchases(conn, &activity)?.is_empty())
}

/// Stores the refund's purchases (none: unlinks), keeping its other
/// metadata, and queues the activity for sync as any activity edit is.
/// Linking is the user's change to the row, as linking a transfer is: the
/// row is marked user-modified so a provider refresh does not write its
/// metadata, and with it the link, over.
fn write_refund_of_tx(
    tx: &mut DbWriteTx<'_>,
    refund_id: &str,
    stored: Option<&str>,
    original_ids: &[String],
) -> wealthfolio_core::Result<()> {
    let current = parse_metadata(stored);
    let next = metadata_with_refund_of(current.as_ref(), original_ids);
    let now = chrono::Utc::now().to_rfc3339();
    let target = activities::table.find(refund_id);
    let row = if next != current && original_ids.is_empty() {
        diesel::update(target)
            .set((
                activities::metadata.eq(next.map(|value| value.to_string())),
                activities::updated_at.eq(now),
            ))
            .get_result::<ActivityDB>(tx.conn())
    } else if next != current {
        diesel::update(target)
            .set((
                activities::metadata.eq(next.map(|value| value.to_string())),
                activities::is_user_modified.eq(1),
                activities::updated_at.eq(now),
            ))
            .get_result::<ActivityDB>(tx.conn())
    } else if !original_ids.is_empty() {
        // Linked again to the same purchases: only the mark can be missing.
        match diesel::update(target.filter(activities::is_user_modified.eq(0)))
            .set((
                activities::is_user_modified.eq(1),
                activities::updated_at.eq(now),
            ))
            .get_result::<ActivityDB>(tx.conn())
            .optional()
            .map_err(StorageError::from)?
        {
            Some(row) => Ok(row),
            None => return Ok(()),
        }
    } else {
        return Ok(());
    }
    .map_err(StorageError::from)?;
    if should_sync_outbox_for_activity(
        row.source_system.as_deref(),
        row.is_user_modified != 0,
        row.import_run_id.as_deref(),
        row.source_record_id.as_deref(),
    ) {
        tx.update(&row)?;
    }
    Ok(())
}

/// Keeps linked refunds in step after a write. `touched` names the activities
/// the write changed (`None`: any, as after an account deletion); a refund is
/// refreshed when it or one of its purchases is among them. The link is held
/// to the shared rule: purchases that are gone, or no longer purchases in the
/// refund's currency, leave its list — the last one leaving unlinks it, and
/// it keeps what it inherited — and an activity that is no longer a refund
/// loses its link. The refund then takes its category and event from the
/// purchases that remain.
pub(crate) fn refresh_refund_links_tx(
    tx: &mut DbWriteTx<'_>,
    touched: Option<&[String]>,
) -> wealthfolio_core::Result<()> {
    if touched.is_some_and(<[String]>::is_empty) {
        return Ok(());
    }
    // Only the refunds' own rows carry the key; the scan reads no other
    // column than the metadata of the rows it matches.
    let pattern = format!("%\"{REFUND_OF_METADATA_KEY}\"%");
    let candidates: Vec<(String, Option<String>)> = activities::table
        .filter(activities::metadata.like(pattern))
        .select((activities::id, activities::metadata))
        .load(tx.conn())
        .map_err(StorageError::from)?;
    if candidates.is_empty() {
        return Ok(());
    }
    let touched: Option<HashSet<&str>> =
        touched.map(|ids| ids.iter().map(String::as_str).collect());
    for (refund_id, metadata) in candidates {
        let ids = refund_ids_in_metadata(parse_metadata(metadata.as_deref()).as_ref());
        if ids.is_empty() {
            continue;
        }
        if let Some(touched) = &touched {
            if !touched.contains(refund_id.as_str())
                && !ids.iter().any(|id| touched.contains(id.as_str()))
            {
                continue;
            }
        }
        let Some(refund) = load_activity(tx.conn(), &refund_id)? else {
            continue;
        };
        let kept = linked_purchases(tx.conn(), &refund)?;
        if kept != ids {
            write_refund_of_tx(tx, &refund_id, metadata.as_deref(), &kept)?;
        }
        if !kept.is_empty() {
            inherit_from_purchases_tx(tx, &refund_id, &kept)?;
        }
    }
    Ok(())
}

fn abs_amount(amount: Option<&str>) -> Decimal {
    amount
        .and_then(|text| Decimal::from_str(text).ok())
        .map(|value| value.abs())
        .unwrap_or(Decimal::ZERO)
}

/// Gives the refund the spending category (or split lines) and the event it
/// inherits from these purchases, writing only what differs.
fn inherit_from_purchases_tx(
    tx: &mut DbWriteTx<'_>,
    refund_id: &str,
    purchase_ids: &[String],
) -> wealthfolio_core::Result<()> {
    let Some(refund_amount) = activities::table
        .find(refund_id)
        .select(activities::amount)
        .first::<Option<String>>(tx.conn())
        .optional()
        .map_err(StorageError::from)?
        .map(|amount| abs_amount(amount.as_deref()))
    else {
        return Ok(());
    };

    let amounts: HashMap<String, Decimal> = activities::table
        .filter(activities::id.eq_any(purchase_ids))
        .select((activities::id, activities::amount))
        .load::<(String, Option<String>)>(tx.conn())
        .map_err(StorageError::from)?
        .into_iter()
        .map(|(id, amount)| (id, abs_amount(amount.as_deref())))
        .collect();
    let mut split_lines: HashMap<String, Vec<(String, Decimal)>> = HashMap::new();
    for (activity_id, category_id, amount) in spending_activity_splits::table
        .filter(spending_activity_splits::activity_id.eq_any(purchase_ids))
        .filter(spending_activity_splits::taxonomy_id.eq(SPENDING_TAXONOMY))
        .order((
            spending_activity_splits::activity_id.asc(),
            spending_activity_splits::sort_order.asc(),
            spending_activity_splits::id.asc(),
        ))
        .select((
            spending_activity_splits::activity_id,
            spending_activity_splits::category_id,
            spending_activity_splits::amount,
        ))
        .load::<(String, String, String)>(tx.conn())
        .map_err(StorageError::from)?
    {
        split_lines
            .entry(activity_id)
            .or_default()
            .push((category_id, abs_amount(Some(&amount))));
    }
    let categories: HashMap<String, String> = activity_taxonomy_assignments::table
        .filter(activity_taxonomy_assignments::activity_id.eq_any(purchase_ids))
        .filter(activity_taxonomy_assignments::taxonomy_id.eq(SPENDING_TAXONOMY))
        .select((
            activity_taxonomy_assignments::activity_id,
            activity_taxonomy_assignments::category_id,
        ))
        .load::<(String, String)>(tx.conn())
        .map_err(StorageError::from)?
        .into_iter()
        .collect();
    let events: HashMap<String, String> = spending_activity_events::table
        .filter(spending_activity_events::activity_id.eq_any(purchase_ids))
        .select((
            spending_activity_events::activity_id,
            spending_activity_events::event_id,
        ))
        .load::<(String, String)>(tx.conn())
        .map_err(StorageError::from)?
        .into_iter()
        .collect();

    let purchases: Vec<PurchaseShare> = purchase_ids
        .iter()
        .filter_map(|id| {
            let amount = *amounts.get(id)?;
            let allocations = match split_lines.remove(id) {
                Some(lines) => lines,
                None => categories
                    .get(id)
                    .map(|category_id| vec![(category_id.clone(), amount)])
                    .unwrap_or_default(),
            };
            Some(PurchaseShare {
                amount,
                allocations,
                event_id: events.get(id).cloned(),
            })
        })
        .collect();
    if purchases.is_empty() {
        return Ok(());
    }
    let inherited = inherit(refund_amount, &purchases);
    apply_category_tx(tx, refund_id, inherited.category)?;

    if let InheritedEvent::Set(event_id) = inherited.event {
        let current_event = spending_activity_events::table
            .find(refund_id)
            .select(spending_activity_events::event_id)
            .first::<String>(tx.conn())
            .optional()
            .map_err(StorageError::from)?;
        if current_event != event_id {
            set_activity_event_tx(tx, refund_id, event_id.as_deref())?;
        }
    }
    Ok(())
}

fn apply_category_tx(
    tx: &mut DbWriteTx<'_>,
    refund_id: &str,
    category: InheritedCategory,
) -> wealthfolio_core::Result<()> {
    if category == InheritedCategory::Keep {
        return Ok(());
    }
    let current_splits: Vec<(String, Decimal)> = spending_activity_splits::table
        .filter(spending_activity_splits::activity_id.eq(refund_id))
        .order((
            spending_activity_splits::sort_order.asc(),
            spending_activity_splits::id.asc(),
        ))
        .select((
            spending_activity_splits::category_id,
            spending_activity_splits::amount,
        ))
        .load::<(String, String)>(tx.conn())
        .map_err(StorageError::from)?
        .into_iter()
        .map(|(category_id, amount)| (category_id, abs_amount(Some(&amount))))
        .collect();
    let current_category = activity_taxonomy_assignments::table
        .filter(activity_taxonomy_assignments::activity_id.eq(refund_id))
        .filter(activity_taxonomy_assignments::taxonomy_id.eq(SPENDING_TAXONOMY))
        .select(activity_taxonomy_assignments::category_id)
        .first::<String>(tx.conn())
        .optional()
        .map_err(StorageError::from)?;
    let now = chrono::Utc::now().to_rfc3339();

    match category {
        InheritedCategory::Keep => {}
        InheritedCategory::Single(category_id) => {
            if !current_splits.is_empty() {
                replace_splits_for_activity_tx(tx, refund_id, Vec::new(), &now)?;
            }
            if current_category.as_deref() != Some(category_id.as_str()) {
                assign_category_tx(tx, refund_id, &category_id, &now)?;
            }
        }
        InheritedCategory::Splits(lines) => {
            if current_category.is_some() {
                clear_assignment_for_taxonomy_tx(tx, refund_id, SPENDING_TAXONOMY)?;
            }
            if current_splits != lines {
                let splits = lines
                    .into_iter()
                    .enumerate()
                    .map(|(index, (category_id, amount))| NewActivitySplit {
                        taxonomy_id: SPENDING_TAXONOMY.to_string(),
                        category_id,
                        amount,
                        note: None,
                        sort_order: Some(index as i32),
                    })
                    .collect();
                replace_splits_for_activity_tx(tx, refund_id, splits, &now)?;
            }
        }
    }
    Ok(())
}

/// The refund's single spending category, written as a manual choice so
/// rules leave it alone.
fn assign_category_tx(
    tx: &mut DbWriteTx<'_>,
    refund_id: &str,
    category_id: &str,
    now: &str,
) -> wealthfolio_core::Result<()> {
    let existed = activity_taxonomy_assignments::table
        .filter(activity_taxonomy_assignments::activity_id.eq(refund_id))
        .filter(activity_taxonomy_assignments::taxonomy_id.eq(SPENDING_TAXONOMY))
        .count()
        .get_result::<i64>(tx.conn())
        .map_err(StorageError::from)?
        > 0;
    let row = NewActivityTaxonomyAssignmentDB {
        id: activity_taxonomy_assignment_id(refund_id, SPENDING_TAXONOMY),
        activity_id: refund_id.to_string(),
        taxonomy_id: SPENDING_TAXONOMY.to_string(),
        category_id: category_id.to_string(),
        weight: 10_000,
        source: "manual".to_string(),
        created_at: now.to_string(),
        updated_at: now.to_string(),
    };
    let written = diesel::insert_into(activity_taxonomy_assignments::table)
        .values(&row)
        .on_conflict((
            activity_taxonomy_assignments::activity_id,
            activity_taxonomy_assignments::taxonomy_id,
        ))
        .do_update()
        .set((
            activity_taxonomy_assignments::category_id.eq(&row.category_id),
            activity_taxonomy_assignments::weight.eq(&row.weight),
            activity_taxonomy_assignments::source.eq(&row.source),
            activity_taxonomy_assignments::updated_at.eq(&row.updated_at),
        ))
        .returning(ActivityTaxonomyAssignmentDB::as_returning())
        .get_result::<ActivityTaxonomyAssignmentDB>(tx.conn())
        .map_err(StorageError::from)?;
    if should_sync_activity_local_id_outbox(tx.conn(), refund_id)? {
        if existed {
            tx.update(&written)?;
        } else {
            tx.insert(&written)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::AccountRepository;
    use crate::activities::ActivityRepository;
    use crate::db::{
        create_pool, get_connection, init, run_migrations, write_actor::spawn_writer, DbPool,
        TestDir,
    };
    use crate::spending::activity_assignments::ActivityTaxonomyAssignmentRepository;
    use crate::spending::activity_events::ActivityEventsRepository;
    use crate::spending::activity_splits::ActivitySplitRepository;
    use std::sync::Arc;
    use wealthfolio_core::accounts::AccountRepositoryTrait;
    use wealthfolio_core::activities::ActivityRepositoryTrait;
    use wealthfolio_spending::activity_assignments::{
        ActivityTaxonomyAssignmentRepositoryTrait, NewActivityTaxonomyAssignment,
    };
    use wealthfolio_spending::activity_events::ActivityEventsRepositoryTrait;
    use wealthfolio_spending::activity_splits::ActivitySplitRepositoryTrait;
    use wealthfolio_spending::refund_links::RefundLinkRepositoryTrait;

    const TAXONOMY: &str = "spending_categories";
    const FOOD: &str = "cat_food";
    const GROCERIES: &str = "cat_groceries";

    struct Fixture {
        pool: Arc<DbPool>,
        writer: WriteHandle,
        repo: RefundLinkRepository,
        _dir: TestDir,
    }

    fn setup() -> Fixture {
        std::env::set_var("CONNECT_API_URL", "http://test.local");
        let dir = TestDir::new();
        let app_data = dir.path().to_string_lossy().to_string();
        let db_path = init(&app_data).expect("init db");
        run_migrations(&db_path).expect("migrate db");
        let pool = create_pool(&db_path).expect("create pool");
        let writer = spawn_writer(pool.as_ref().clone()).expect("spawn writer");
        let mut conn = get_connection(&pool).expect("conn");
        for (account, kind) in [
            ("card", "CREDIT_CARD"),
            ("other-card", "CREDIT_CARD"),
            ("cash", "CASH"),
            ("savings", "CASH"),
        ] {
            diesel::sql_query(format!(
                "INSERT INTO accounts \
                 (id, name, account_type, `group`, currency, is_default, is_active, created_at, \
                  updated_at, platform_id, account_number, meta, provider, provider_account_id, \
                  is_archived, tracking_mode) \
                 VALUES ('{account}', '{account}', '{kind}', NULL, 'EUR', 0, 1, \
                         CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, NULL, NULL, NULL, NULL, NULL, 0, \
                         'portfolio')"
            ))
            .execute(&mut conn)
            .expect("insert account");
        }
        Fixture {
            repo: RefundLinkRepository::new(writer.clone()),
            pool,
            writer,
            _dir: dir,
        }
    }

    impl Fixture {
        fn conn(
            &self,
        ) -> diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<SqliteConnection>>
        {
            get_connection(&self.pool).expect("conn")
        }

        fn activity(&self, id: &str, account: &str, activity_type: &str, amount: &str) {
            diesel::sql_query(format!(
                "INSERT INTO activities \
                 (id, account_id, asset_id, activity_type, activity_type_override, source_type, \
                  subtype, status, activity_date, settlement_date, quantity, unit_price, amount, \
                  fee, currency, fx_rate, notes, metadata, source_system, source_record_id, \
                  source_group_id, idempotency_key, import_run_id, is_user_modified, needs_review, \
                  created_at, updated_at) \
                 VALUES ('{id}', '{account}', NULL, '{activity_type}', NULL, NULL, NULL, \
                         'POSTED', '2026-03-01T00:00:00Z', NULL, NULL, NULL, '{amount}', NULL, \
                         'EUR', NULL, '{id}', NULL, 'MANUAL', '{id}-record', NULL, NULL, NULL, 0, \
                         0, '2026-03-01T00:00:00Z', '2026-03-01T00:00:00Z')"
            ))
            .execute(&mut self.conn())
            .expect("insert activity");
        }

        fn purchase(&self, id: &str, amount: &str, category: Option<&str>) {
            self.purchase_on("card", id, amount, category);
        }

        fn purchase_on(&self, account: &str, id: &str, amount: &str, category: Option<&str>) {
            self.activity(id, account, "WITHDRAWAL", amount);
            if let Some(category) = category {
                diesel::sql_query(format!(
                    "INSERT INTO activity_taxonomy_assignments \
                     (id, activity_id, taxonomy_id, category_id, weight, source, created_at, \
                      updated_at) \
                     VALUES ('{}', '{id}', '{TAXONOMY}', '{category}', 10000, 'manual', \
                             '2026-03-01T00:00:00Z', '2026-03-01T00:00:00Z')",
                    activity_taxonomy_assignment_id(id, TAXONOMY)
                ))
                .execute(&mut self.conn())
                .expect("insert assignment");
            }
        }

        /// A refund on the card: a credit, which reduces its spending.
        fn refund(&self, id: &str, amount: &str) {
            self.activity(id, "card", "CREDIT", amount);
        }

        fn sql(&self, query: &str) {
            diesel::sql_query(query)
                .execute(&mut self.conn())
                .expect("sql");
        }

        fn user_modified(&self, id: &str) -> i32 {
            activities::table
                .find(id)
                .select(activities::is_user_modified)
                .first::<i32>(&mut self.conn())
                .expect("is_user_modified")
        }

        /// What a write touching `ids` runs in its transaction.
        async fn refresh(&self, ids: &[&str]) {
            let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            self.writer
                .exec_tx(move |tx| refresh_refund_links_tx(tx, Some(&ids)))
                .await
                .expect("refresh");
        }

        fn assign(&self, id: &str, category: &str) {
            self.sql(&format!(
                "INSERT INTO activity_taxonomy_assignments \
                 (id, activity_id, taxonomy_id, category_id, weight, source, created_at, \
                  updated_at) \
                 VALUES ('{}', '{id}', '{TAXONOMY}', '{category}', 10000, 'manual', \
                         '2026-03-01T00:00:00Z', '2026-03-01T00:00:00Z')",
                activity_taxonomy_assignment_id(id, TAXONOMY)
            ));
        }

        fn event(&self, id: &str) {
            let mut conn = self.conn();
            diesel::sql_query(format!(
                "INSERT INTO spending_event_types (id, key, name, color, created_at, updated_at) \
                 VALUES ('type-{id}', NULL, 'Type', '#000000', '2026-01-01T00:00:00Z', \
                         '2026-01-01T00:00:00Z')"
            ))
            .execute(&mut conn)
            .expect("insert event type");
            diesel::sql_query(format!(
                "INSERT INTO spending_events \
                 (id, name, description, event_type_id, start_date, end_date, created_at, \
                  updated_at) \
                 VALUES ('{id}', 'Event', NULL, 'type-{id}', '2026-01-01', '2026-12-31', \
                         '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')"
            ))
            .execute(&mut conn)
            .expect("insert event");
        }

        fn tag(&self, activity_id: &str, event_id: &str) {
            diesel::sql_query(format!(
                "INSERT INTO spending_activity_events (activity_id, event_id, created_at, \
                 updated_at) VALUES ('{activity_id}', '{event_id}', '2026-03-01T00:00:00Z', \
                 '2026-03-01T00:00:00Z')"
            ))
            .execute(&mut self.conn())
            .expect("tag activity");
        }

        fn refund_of(&self, id: &str) -> Vec<String> {
            let metadata = activities::table
                .find(id)
                .select(activities::metadata)
                .first::<Option<String>>(&mut self.conn())
                .expect("metadata");
            refund_ids_in_metadata(parse_metadata(metadata.as_deref()).as_ref())
        }

        fn category(&self, id: &str) -> Option<(String, String)> {
            activity_taxonomy_assignments::table
                .filter(activity_taxonomy_assignments::activity_id.eq(id))
                .filter(activity_taxonomy_assignments::taxonomy_id.eq(TAXONOMY))
                .select((
                    activity_taxonomy_assignments::category_id,
                    activity_taxonomy_assignments::source,
                ))
                .first::<(String, String)>(&mut self.conn())
                .optional()
                .expect("assignment")
        }

        fn splits(&self, id: &str) -> Vec<(String, String)> {
            let mut rows = spending_activity_splits::table
                .filter(spending_activity_splits::activity_id.eq(id))
                .select((
                    spending_activity_splits::category_id,
                    spending_activity_splits::amount,
                ))
                .load::<(String, String)>(&mut self.conn())
                .expect("splits");
            rows.sort();
            rows
        }

        fn event_of(&self, id: &str) -> Option<String> {
            spending_activity_events::table
                .filter(spending_activity_events::activity_id.eq(id))
                .select(spending_activity_events::event_id)
                .first::<String>(&mut self.conn())
                .optional()
                .expect("event")
        }

        async fn link(&self, refund: &str, originals: &[&str]) {
            self.repo
                .set_refund_originals(refund, originals.iter().map(|s| s.to_string()).collect())
                .await
                .expect("link refund");
        }
    }

    fn amount(value: &str) -> String {
        Decimal::from_str(value)
            .expect("decimal")
            .normalize()
            .to_string()
    }

    #[tokio::test]
    async fn a_refund_takes_its_purchase_category_and_event() {
        let f = setup();
        f.event("trip");
        f.purchase("purchase", "80", Some(FOOD));
        f.tag("purchase", "trip");
        f.refund("refund", "56");

        f.link("refund", &["purchase"]).await;

        assert_eq!(f.refund_of("refund"), vec!["purchase".to_string()]);
        assert_eq!(f.category("refund"), Some((FOOD.into(), "manual".into())));
        assert_eq!(f.event_of("refund"), Some("trip".into()));
        assert!(is_linked_refund(&mut f.conn(), "refund").expect("linked"));
        assert!(!is_linked_refund(&mut f.conn(), "purchase").expect("not linked"));
    }

    #[tokio::test]
    async fn purchases_in_two_categories_split_the_refund_in_proportion() {
        let f = setup();
        f.purchase("food", "60", Some(FOOD));
        f.purchase("groceries", "30", Some(GROCERIES));
        f.refund("refund", "30");

        f.link("refund", &["food", "groceries"]).await;

        let splits: Vec<(String, String)> = f
            .splits("refund")
            .into_iter()
            .map(|(category, value)| (category, amount(&value)))
            .collect();
        assert_eq!(
            splits,
            vec![(FOOD.into(), "20".into()), (GROCERIES.into(), "10".into())]
        );
        assert_eq!(f.category("refund"), None);
    }

    #[tokio::test]
    async fn the_refund_follows_its_purchase_when_it_is_recategorised() {
        let f = setup();
        f.purchase("purchase", "80", Some(FOOD));
        f.refund("refund", "56");
        f.link("refund", &["purchase"]).await;

        let assignments =
            ActivityTaxonomyAssignmentRepository::new(f.pool.clone(), f.writer.clone());
        assignments
            .upsert(NewActivityTaxonomyAssignment {
                id: None,
                activity_id: "purchase".into(),
                taxonomy_id: TAXONOMY.into(),
                category_id: GROCERIES.into(),
                weight: 10000,
                source: "manual".into(),
            })
            .await
            .expect("recategorise");
        assert_eq!(
            f.category("refund"),
            Some((GROCERIES.into(), "manual".into()))
        );

        // Split lines on the purchase reach the refund too.
        let splits = ActivitySplitRepository::new(f.pool.clone(), f.writer.clone());
        splits
            .replace_for_activity_clearing_assignment(
                "purchase",
                TAXONOMY,
                vec![
                    NewActivitySplit {
                        taxonomy_id: TAXONOMY.into(),
                        category_id: FOOD.into(),
                        amount: Decimal::new(60, 0),
                        note: None,
                        sort_order: None,
                    },
                    NewActivitySplit {
                        taxonomy_id: TAXONOMY.into(),
                        category_id: GROCERIES.into(),
                        amount: Decimal::new(20, 0),
                        note: None,
                        sort_order: None,
                    },
                ],
            )
            .await
            .expect("split purchase");
        let refund_splits: Vec<(String, String)> = f
            .splits("refund")
            .into_iter()
            .map(|(category, value)| (category, amount(&value)))
            .collect();
        assert_eq!(
            refund_splits,
            vec![(FOOD.into(), "42".into()), (GROCERIES.into(), "14".into())]
        );
        assert_eq!(f.category("refund"), None);
    }

    #[tokio::test]
    async fn the_refund_follows_its_purchase_event() {
        let f = setup();
        f.event("trip");
        f.purchase("purchase", "80", Some(FOOD));
        f.refund("refund", "56");
        f.link("refund", &["purchase"]).await;
        assert_eq!(f.event_of("refund"), None);

        let events = ActivityEventsRepository::new(f.pool.clone(), f.writer.clone());
        events
            .set_activity_event_tag("purchase", Some("trip".into()))
            .await
            .expect("tag purchase");
        assert_eq!(f.event_of("refund"), Some("trip".into()));

        events
            .delete_by_event("trip")
            .await
            .expect("delete event tags");
        assert_eq!(f.event_of("refund"), None);
    }

    #[tokio::test]
    async fn deleting_a_purchase_leaves_no_dangling_link() {
        let f = setup();
        f.purchase("kept", "60", Some(FOOD));
        f.purchase("deleted", "30", Some(GROCERIES));
        f.refund("refund", "30");
        f.link("refund", &["kept", "deleted"]).await;

        let activities = ActivityRepository::new(f.pool.clone(), f.writer.clone());
        activities
            .delete_activity("deleted".into())
            .await
            .expect("delete purchase");

        assert_eq!(f.refund_of("refund"), vec!["kept".to_string()]);
        // The one purchase left gives the whole refund its category.
        assert_eq!(f.category("refund"), Some((FOOD.into(), "manual".into())));
        assert!(f.splits("refund").is_empty());

        activities
            .delete_activity("kept".into())
            .await
            .expect("delete last purchase");
        assert!(f.refund_of("refund").is_empty());
        assert!(!is_linked_refund(&mut f.conn(), "refund").expect("unlinked"));
        // What it inherited last stays, as after an unlink.
        assert_eq!(f.category("refund"), Some((FOOD.into(), "manual".into())));
    }

    #[tokio::test]
    async fn deleting_the_purchase_account_drops_its_purchases_from_the_link() {
        let f = setup();
        f.purchase("here", "60", Some(FOOD));
        f.purchase_on("other-card", "there", "30", Some(GROCERIES));
        f.refund("refund", "30");
        f.link("refund", &["here", "there"]).await;

        let accounts = AccountRepository::new(f.pool.clone(), f.writer.clone());
        accounts.delete("other-card").await.expect("delete account");

        assert_eq!(f.refund_of("refund"), vec!["here".to_string()]);
        assert_eq!(f.category("refund"), Some((FOOD.into(), "manual".into())));
    }

    #[tokio::test]
    async fn deleting_the_refund_takes_its_link_with_it() {
        let f = setup();
        f.purchase("purchase", "80", Some(FOOD));
        f.refund("refund", "56");
        f.link("refund", &["purchase"]).await;

        let activities = ActivityRepository::new(f.pool.clone(), f.writer.clone());
        activities
            .delete_activity("refund".into())
            .await
            .expect("delete refund");

        let mut conn = f.conn();
        let left = activities::table
            .filter(activities::metadata.like("%\"refund_of\"%"))
            .count()
            .get_result::<i64>(&mut conn)
            .expect("count links");
        assert_eq!(left, 0);
        assert_eq!(f.category("purchase"), Some((FOOD.into(), "manual".into())));
    }

    #[tokio::test]
    async fn unlinking_keeps_what_the_refund_inherited() {
        let f = setup();
        f.event("trip");
        f.purchase("purchase", "80", Some(FOOD));
        f.tag("purchase", "trip");
        f.refund("refund", "56");
        f.link("refund", &["purchase"]).await;

        f.link("refund", &[]).await;

        assert!(f.refund_of("refund").is_empty());
        assert_eq!(f.category("refund"), Some((FOOD.into(), "manual".into())));
        assert_eq!(f.event_of("refund"), Some("trip".into()));

        // Unlinked, it no longer follows the purchase.
        let assignments =
            ActivityTaxonomyAssignmentRepository::new(f.pool.clone(), f.writer.clone());
        assignments
            .upsert(NewActivityTaxonomyAssignment {
                id: None,
                activity_id: "purchase".into(),
                taxonomy_id: TAXONOMY.into(),
                category_id: GROCERIES.into(),
                weight: 10000,
                source: "manual".into(),
            })
            .await
            .expect("recategorise");
        assert_eq!(f.category("refund"), Some((FOOD.into(), "manual".into())));
    }

    #[tokio::test]
    async fn linking_a_missing_refund_fails() {
        let f = setup();
        f.purchase("purchase", "80", Some(FOOD));
        assert!(f
            .repo
            .set_refund_originals("missing", vec!["purchase".into()])
            .await
            .is_err());
    }
    #[tokio::test]
    async fn what_is_no_longer_a_refund_loses_its_link() {
        let f = setup();
        f.purchase("purchase", "80", Some(FOOD));
        f.refund("refund", "56");
        f.link("refund", &["purchase"]).await;

        // Edited into a charge: the edit keeps `refund_of` (only the link
        // action writes it), so the refresh after it unlinks.
        f.sql("UPDATE activities SET activity_type = 'WITHDRAWAL' WHERE id = 'refund'");
        assert!(!is_linked_refund(&mut f.conn(), "refund").expect("rule"));
        f.refresh(&["refund"]).await;
        assert!(f.refund_of("refund").is_empty());

        // It is a purchase now, and another refund can pay it back without
        // any chain: it follows it as any purchase.
        f.refund("second", "10");
        f.link("second", &["refund"]).await;
        assert_eq!(f.category("second"), Some((FOOD.into(), "manual".into())));
    }

    #[tokio::test]
    async fn a_purchase_made_a_transfer_leaves_its_refund() {
        let f = setup();
        f.activity("out", "cash", "TRANSFER_OUT", "40");
        f.activity("in", "savings", "TRANSFER_IN", "40");
        f.assign("out", FOOD);
        f.activity("refund", "cash", "CREDIT", "15");
        f.sql("UPDATE activities SET subtype = 'REFUND' WHERE id = 'refund'");
        // An unpaired transfer out of a cash account is spending.
        f.link("refund", &["out"]).await;
        assert_eq!(f.refund_of("refund"), vec!["out".to_string()]);

        let activities = ActivityRepository::new(f.pool.clone(), f.writer.clone());
        activities
            .link_transfer_activities("out".into(), "in".into())
            .await
            .expect("pair the transfer");

        assert!(f.refund_of("refund").is_empty());
    }

    #[tokio::test]
    async fn a_purchase_in_another_currency_or_on_another_kind_of_account_is_not_linked() {
        let f = setup();
        f.purchase("purchase", "80", Some(FOOD));
        f.refund("refund", "56");
        f.link("refund", &["purchase"]).await;

        f.sql("UPDATE activities SET currency = 'USD' WHERE id = 'purchase'");
        assert!(!is_linked_refund(&mut f.conn(), "refund").expect("rule"));
        f.refresh(&["purchase"]).await;
        assert!(f.refund_of("refund").is_empty());
    }

    #[tokio::test]
    async fn deleting_an_event_moves_the_refund_with_the_majority() {
        let f = setup();
        f.event("trip");
        f.event("party");
        f.purchase("trip-purchase", "30", Some(FOOD));
        f.tag("trip-purchase", "trip");
        f.purchase("plain", "20", Some(FOOD));
        f.purchase("party-purchase", "15", Some(FOOD));
        f.tag("party-purchase", "party");
        f.refund("refund", "10");
        f.link("refund", &["trip-purchase", "plain", "party-purchase"])
            .await;
        // trip 30, no event 20, party 15.
        assert_eq!(f.event_of("refund"), Some("trip".into()));

        use wealthfolio_spending::events::EventsRepositoryTrait;
        crate::spending::events::EventsRepository::new(f.pool.clone(), f.writer.clone())
            .delete("party")
            .await
            .expect("delete event");

        // no event 35 now outweighs trip 30.
        assert_eq!(f.event_of("refund"), None);
    }

    #[tokio::test]
    async fn linking_keeps_the_refund_own_category_and_event_when_its_purchases_have_none() {
        let f = setup();
        f.event("trip");
        f.purchase("purchase", "80", None);
        f.refund("refund", "56");
        f.assign("refund", GROCERIES);
        f.tag("refund", "trip");

        f.link("refund", &["purchase"]).await;

        assert_eq!(
            f.category("refund"),
            Some((GROCERIES.into(), "manual".into()))
        );
        assert_eq!(f.event_of("refund"), Some("trip".into()));
    }

    #[tokio::test]
    async fn an_uncategorized_purchase_keeps_the_refund_out_of_the_other_categories() {
        let f = setup();
        f.purchase("unsorted", "30", None);
        f.purchase("books", "10", Some(FOOD));
        f.refund("refund", "12");

        f.link("refund", &["unsorted", "books"]).await;
        // Before: all 12 went to the one category (it netted to -2).
        assert_eq!(f.category("refund"), None);
        assert!(f.splits("refund").is_empty());

        // Once the other purchase is sorted, the refund splits by amount.
        f.assign("unsorted", GROCERIES);
        f.refresh(&["unsorted"]).await;
        let splits: Vec<(String, String)> = f
            .splits("refund")
            .into_iter()
            .map(|(category, value)| (category, amount(&value)))
            .collect();
        assert_eq!(
            splits,
            vec![(FOOD.into(), "3".into()), (GROCERIES.into(), "9".into())]
        );
    }

    fn provider_refresh(id: &str, amount: &str) -> wealthfolio_core::activities::ActivityUpsert {
        wealthfolio_core::activities::ActivityUpsert {
            id: id.to_string(),
            account_id: "card".to_string(),
            asset_id: None,
            activity_type: if id == "refund" {
                "CREDIT"
            } else {
                "WITHDRAWAL"
            }
            .to_string(),
            subtype: None,
            activity_date: "2026-03-01".to_string(),
            quantity: None,
            unit_price: None,
            currency: "EUR".to_string(),
            fee: None,
            tax: None,
            amount: Some(Decimal::from_str(amount).expect("amount")),
            status: None,
            notes: Some(id.to_string()),
            fx_rate: None,
            metadata: None,
            needs_review: None,
            source_system: Some("MANUAL".to_string()),
            source_record_id: Some(format!("{id}-record")),
            source_group_id: None,
            idempotency_key: None,
            import_run_id: None,
        }
    }

    #[tokio::test]
    async fn a_provider_refresh_keeps_the_link_and_moves_the_shares() {
        let f = setup();
        f.purchase("food", "60", Some(FOOD));
        f.purchase("groceries", "30", Some(GROCERIES));
        f.refund("refund", "30");
        assert_eq!(f.user_modified("refund"), 0);
        f.link("refund", &["food", "groceries"]).await;
        // Linking is the user's change to the row.
        assert_eq!(f.user_modified("refund"), 1);

        let activities = ActivityRepository::new(f.pool.clone(), f.writer.clone());
        activities
            .bulk_upsert(vec![
                provider_refresh("refund", "30"),
                provider_refresh("groceries", "60"),
            ])
            .await
            .expect("provider refresh");

        // The refund was left alone, its link with it.
        assert_eq!(
            f.refund_of("refund"),
            vec!["food".to_string(), "groceries".to_string()]
        );
        // The purchase's new amount moved the shares: 60 and 60 now.
        let splits: Vec<(String, String)> = f
            .splits("refund")
            .into_iter()
            .map(|(category, value)| (category, amount(&value)))
            .collect();
        assert_eq!(
            splits,
            vec![(FOOD.into(), "15".into()), (GROCERIES.into(), "15".into())]
        );
    }
}
