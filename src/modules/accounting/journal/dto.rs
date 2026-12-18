use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Clone)]
pub struct NewJournalLine {
    pub account_id: Uuid,
    pub debit: i64,
    pub credit: i64,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct JournalLineItem {
    pub id: Uuid,
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub debit: i64,
    pub credit: i64,
    pub description: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct JournalLineJoinedRow {
    pub journal_entry_id: Uuid,
    pub id: Uuid,
    pub account_id: Uuid,
    pub account_code: String,
    pub account_name: String,
    pub debit: i64,
    pub credit: i64,
    pub description: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct JournalEntryRow {
    pub id: Uuid,
    pub entry_number: String,
    pub reference_type: String,
    pub reference_id: Option<Uuid>,
    pub description: String,
    pub entry_date: DateTime<Utc>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntryDetail {
    pub id: Uuid,
    pub entry_number: String,
    pub reference_type: String,
    pub reference_id: Option<Uuid>,
    pub description: String,
    pub entry_date: DateTime<Utc>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub lines: Vec<JournalLineItem>,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct JournalQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalanceAccountRow {
    pub account_id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub total_debit: i64,
    pub total_credit: i64,
    pub net_balance: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialBalanceReport {
    pub accounts: Vec<TrialBalanceAccountRow>,
    pub grand_total_debit: i64,
    pub grand_total_credit: i64,
    pub is_balanced: bool,
}
