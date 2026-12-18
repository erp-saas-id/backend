use crate::{
    db::TenantTx,
    error::AppError,
    modules::accounting::journal::{
        dto::{JournalEntryDetail, JournalQuery, NewJournalLine, TrialBalanceReport},
        repo::JournalRepo,
    },
    state::AppState,
};
use uuid::Uuid;

pub struct JournalService;

impl JournalService {
    pub async fn list_entries(
        state: &AppState,
        tenant_id: Uuid,
        query: &JournalQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<JournalEntryDetail>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = JournalRepo::list_entries(&mut tx, query, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get_entry(
        state: &AppState,
        tenant_id: Uuid,
        entry_id: Uuid,
    ) -> Result<JournalEntryDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let detail = JournalRepo::find_entry_by_id(&mut tx, entry_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn trial_balance(
        state: &AppState,
        tenant_id: Uuid,
    ) -> Result<TrialBalanceReport, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let accounts = JournalRepo::trial_balance(&mut tx).await?;
        tx.commit().await?;

        let mut grand_debit: i64 = 0;
        let mut grand_credit: i64 = 0;
        for row in &accounts {
            grand_debit = grand_debit
                .checked_add(row.total_debit)
                .ok_or_else(|| AppError::Internal("trial balance debit overflow".to_string()))?;
            grand_credit = grand_credit
                .checked_add(row.total_credit)
                .ok_or_else(|| AppError::Internal("trial balance credit overflow".to_string()))?;
        }

        Ok(TrialBalanceReport {
            accounts,
            grand_total_debit: grand_debit,
            grand_total_credit: grand_credit,
            is_balanced: grand_debit == grand_credit,
        })
    }
}

pub fn validate_balanced_lines(lines: &[NewJournalLine]) -> Result<i64, AppError> {
    if lines.len() < 2 {
        return Err(AppError::BadRequest(
            "Entri jurnal minimal memiliki dua baris debit dan kredit.".to_string(),
        ));
    }

    let mut total_debit: i64 = 0;
    let mut total_credit: i64 = 0;

    for line in lines {
        let valid_side =
            (line.debit > 0 && line.credit == 0) || (line.credit > 0 && line.debit == 0);
        if !valid_side {
            return Err(AppError::BadRequest(
                "Setiap baris jurnal wajib mengisi tepat satu sisi debit atau kredit bernilai positif.".to_string(),
            ));
        }
        total_debit = total_debit.checked_add(line.debit).ok_or_else(|| {
            AppError::BadRequest("Total debit jurnal melebihi batas.".to_string())
        })?;
        total_credit = total_credit.checked_add(line.credit).ok_or_else(|| {
            AppError::BadRequest("Total kredit jurnal melebihi batas.".to_string())
        })?;
    }

    if total_debit == 0 || total_debit != total_credit {
        return Err(AppError::BadRequest(
            "Total debit dan kredit jurnal wajib seimbang serta bernilai positif.".to_string(),
        ));
    }

    Ok(total_debit)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn validates_double_entry_balance_and_rejects_imbalance() {
        let acc1 = Uuid::now_v7();
        let acc2 = Uuid::now_v7();

        let valid = vec![
            NewJournalLine {
                account_id: acc1,
                debit: 50_000,
                credit: 0,
                description: "Kas".to_string(),
            },
            NewJournalLine {
                account_id: acc2,
                debit: 0,
                credit: 50_000,
                description: "Pendapatan".to_string(),
            },
        ];
        assert_eq!(validate_balanced_lines(&valid).unwrap(), 50_000);

        let unbalanced = vec![
            NewJournalLine {
                account_id: acc1,
                debit: 50_000,
                credit: 0,
                description: "Kas".to_string(),
            },
            NewJournalLine {
                account_id: acc2,
                debit: 0,
                credit: 40_000,
                description: "Pendapatan".to_string(),
            },
        ];
        assert!(matches!(
            validate_balanced_lines(&unbalanced),
            Err(AppError::BadRequest(_))
        ));

        let both_sides = vec![
            NewJournalLine {
                account_id: acc1,
                debit: 100,
                credit: 100,
                description: "Invalid".to_string(),
            },
            NewJournalLine {
                account_id: acc2,
                debit: 100,
                credit: 100,
                description: "Invalid".to_string(),
            },
        ];
        assert!(matches!(
            validate_balanced_lines(&both_sides),
            Err(AppError::BadRequest(_))
        ));
    }
}
