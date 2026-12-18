use crate::{
    db::TenantTx,
    error::AppError,
    modules::accounting::journal::dto::{
        JournalEntryDetail, JournalEntryRow, JournalLineItem, JournalLineJoinedRow, JournalQuery,
        NewJournalLine, TrialBalanceAccountRow,
    },
};
use std::collections::HashMap;
use uuid::Uuid;

pub struct JournalRepo;

impl JournalRepo {
    pub async fn create_entry(
        tx: &mut TenantTx<'_>,
        entry_number: &str,
        reference_type: &str,
        reference_id: Option<Uuid>,
        description: &str,
        created_by: Uuid,
        lines: &[NewJournalLine],
    ) -> Result<Uuid, AppError> {
        let tenant_id = tx.tenant_id();
        let entry_id = Uuid::now_v7();

        sqlx::query(
            "INSERT INTO journal_entries (id, tenant_id, entry_number, reference_type, reference_id, description, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(entry_id)
        .bind(tenant_id)
        .bind(entry_number)
        .bind(reference_type)
        .bind(reference_id)
        .bind(description)
        .bind(created_by)
        .execute(tx.conn())
        .await?;

        for line in lines {
            sqlx::query(
                "INSERT INTO journal_lines (id, tenant_id, journal_entry_id, account_id, debit, credit, description) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(entry_id)
            .bind(line.account_id)
            .bind(line.debit)
            .bind(line.credit)
            .bind(&line.description)
            .execute(tx.conn())
            .await?;
        }

        Ok(entry_id)
    }

    pub async fn list_entries(
        tx: &mut TenantTx<'_>,
        query: &JournalQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<JournalEntryDetail>, i64), AppError> {
        let ref_type = query.reference_type.as_deref().map(str::trim);

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM journal_entries \
             WHERE deleted_at IS NULL \
               AND ($1::text IS NULL OR reference_type = $1) \
               AND ($2::uuid IS NULL OR reference_id = $2)",
        )
        .bind(ref_type)
        .bind(query.reference_id)
        .fetch_one(tx.conn())
        .await?;

        let rows: Vec<JournalEntryRow> = sqlx::query_as(
            "SELECT id, entry_number, reference_type, reference_id, description, entry_date, created_by, created_at \
             FROM journal_entries \
             WHERE deleted_at IS NULL \
               AND ($1::text IS NULL OR reference_type = $1) \
               AND ($2::uuid IS NULL OR reference_id = $2) \
             ORDER BY entry_date DESC, created_at DESC LIMIT $3 OFFSET $4",
        )
        .bind(ref_type)
        .bind(query.reference_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        let ids: Vec<Uuid> = rows.iter().map(|e| e.id).collect();
        let mut line_map = fetch_lines_by_entry_ids(tx, &ids).await?;

        let items = rows
            .into_iter()
            .map(|e| JournalEntryDetail {
                lines: line_map.remove(&e.id).unwrap_or_default(),
                id: e.id,
                entry_number: e.entry_number,
                reference_type: e.reference_type,
                reference_id: e.reference_id,
                description: e.description,
                entry_date: e.entry_date,
                created_by: e.created_by,
                created_at: e.created_at,
            })
            .collect();

        Ok((items, total))
    }

    pub async fn find_entry_by_id(
        tx: &mut TenantTx<'_>,
        entry_id: Uuid,
    ) -> Result<JournalEntryDetail, AppError> {
        let row: Option<JournalEntryRow> = sqlx::query_as(
            "SELECT id, entry_number, reference_type, reference_id, description, entry_date, created_by, created_at \
             FROM journal_entries WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(entry_id)
        .fetch_optional(tx.conn())
        .await?;

        let entry =
            row.ok_or_else(|| AppError::NotFound("Entri jurnal tidak ditemukan.".to_string()))?;
        let mut line_map = fetch_lines_by_entry_ids(tx, &[entry.id]).await?;

        Ok(JournalEntryDetail {
            lines: line_map.remove(&entry.id).unwrap_or_default(),
            id: entry.id,
            entry_number: entry.entry_number,
            reference_type: entry.reference_type,
            reference_id: entry.reference_id,
            description: entry.description,
            entry_date: entry.entry_date,
            created_by: entry.created_by,
            created_at: entry.created_at,
        })
    }

    pub async fn trial_balance(
        tx: &mut TenantTx<'_>,
    ) -> Result<Vec<TrialBalanceAccountRow>, AppError> {
        let rows: Vec<TrialBalanceAccountRow> = sqlx::query_as(
            "SELECT a.id AS account_id, a.code, a.name, a.account_type, \
                    COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN jl.debit ELSE 0 END), 0)::bigint AS total_debit, \
                    COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN jl.credit ELSE 0 END), 0)::bigint AS total_credit, \
                    COALESCE(SUM(CASE WHEN je.id IS NOT NULL THEN jl.debit - jl.credit ELSE 0 END), 0)::bigint AS net_balance \
             FROM accounts a \
             LEFT JOIN journal_lines jl ON jl.account_id = a.id \
             LEFT JOIN journal_entries je ON je.id = jl.journal_entry_id AND je.deleted_at IS NULL \
             GROUP BY a.id, a.code, a.name, a.account_type \
             ORDER BY a.code ASC",
        )
        .fetch_all(tx.conn())
        .await?;

        Ok(rows)
    }
}

async fn fetch_lines_by_entry_ids(
    tx: &mut TenantTx<'_>,
    entry_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<JournalLineItem>>, AppError> {
    let mut map: HashMap<Uuid, Vec<JournalLineItem>> = HashMap::new();
    if entry_ids.is_empty() {
        return Ok(map);
    }

    let rows: Vec<JournalLineJoinedRow> = sqlx::query_as(
        "SELECT jl.journal_entry_id, jl.id, jl.account_id, a.code AS account_code, \
                a.name AS account_name, jl.debit, jl.credit, jl.description \
         FROM journal_lines jl \
         INNER JOIN accounts a ON a.id = jl.account_id \
         WHERE jl.journal_entry_id = ANY($1) \
         ORDER BY jl.created_at ASC, a.code ASC",
    )
    .bind(entry_ids)
    .fetch_all(tx.conn())
    .await?;

    for row in rows {
        map.entry(row.journal_entry_id)
            .or_default()
            .push(JournalLineItem {
                id: row.id,
                account_id: row.account_id,
                account_code: row.account_code,
                account_name: row.account_name,
                debit: row.debit,
                credit: row.credit,
                description: row.description,
            });
    }
    Ok(map)
}
