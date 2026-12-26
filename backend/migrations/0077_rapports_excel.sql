-- Migration 0077 (FR-RPT-006, FR-PAY-009) : un rapport s'exporte aussi en
-- classeur Excel. Les traces d'exports déjà inscrites ne changent pas.
ALTER TABLE export_jobs
    DROP CONSTRAINT export_jobs_format_check,
    ADD CONSTRAINT export_jobs_format_check CHECK (format IN ('csv', 'xlsx', 'pdf'));
