//! Inventaire de la matrice d'isolation croisée (US-04-03, architecture
//! § 6.6 et PRD § 10).
//!
//! Toute table métier de `public` doit être déclarée dans [`MODULES_EXPOSES`]
//! (contrôlé en CI par `verifier_modules_isoles` dans
//! `backend/crates/worker/tests/migrations_integration.rs`) et le rapport
//! [`docs/security/isolation-coverage.md`] doit référencer chaque module et
//! chaque vecteur (test unitaire ci-dessous). Ajouter un module sans ses tests
//! d'accès par identifiant d'un autre tenant ou sans mettre à jour le rapport
//! fait donc échouer la CI.

/// Module exposé recensé dans la matrice d'isolation croisée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleExpose {
    /// Code stable du module dans le rapport de couverture.
    pub code: &'static str,
    /// Table métier PostgreSQL qui porte les données du module.
    pub table: &'static str,
    /// Fichiers de tests d'isolation qui couvrent le module.
    pub tests: &'static str,
}

/// Modules exposés à ce jour. Toute nouvelle table métier doit y être ajoutée.
pub const MODULES_EXPOSES: &[ModuleExpose] = &[
    ModuleExpose {
        code: "iam.appartenances",
        table: "tenant_memberships",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/isolation_tests.rs",
    },
    ModuleExpose {
        code: "iam.invitations",
        table: "tenant_invitations",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/iam_tests.rs",
    },
    ModuleExpose {
        code: "audit.journal",
        table: "audit_events",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/iam_tests.rs",
    },
    ModuleExpose {
        code: "iam.roles_personnalises",
        table: "custom_roles",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/roles_personnalises_tests.rs",
    },
    ModuleExpose {
        code: "iam.permissions_roles_personnalises",
        table: "custom_role_permissions",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/roles_personnalises_tests.rs",
    },
    ModuleExpose {
        code: "iam.portees_roles_personnalises",
        table: "custom_role_scopes",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/roles_personnalises_tests.rs",
    },
    ModuleExpose {
        code: "iam.niveaux_education",
        table: "tenant_education_levels",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/attributions_roles_tests.rs",
    },
    ModuleExpose {
        code: "iam.attributions_roles",
        table: "membership_role_assignments",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/attributions_roles_tests.rs",
    },
    ModuleExpose {
        code: "iam.portees_attributions_roles",
        table: "membership_role_scopes",
        tests: "backend/crates/tenant-db/tests/cross_tenant_isolation.rs ; backend/crates/socle/src/attributions_roles_tests.rs",
    },
    ModuleExpose {
        code: "transverse.idempotency_keys",
        table: "idempotency_keys",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs",
    },
    ModuleExpose {
        code: "tenant.schools",
        table: "schools",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "tenant.campuses",
        table: "campuses",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "tenant.academic_years",
        table: "academic_years",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "tenant.academic_periods",
        table: "academic_periods",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "tenant.numbering_rules",
        table: "numbering_rules",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "tenant.document_sequences",
        table: "document_sequences",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.cycles",
        table: "cycles",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.grades",
        table: "grades",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.sections",
        table: "sections",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.grade_sections",
        table: "grade_sections",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.classes",
        table: "classes",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.class_settings",
        table: "class_settings",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.subjects",
        table: "subjects",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.subject_offerings",
        table: "subject_offerings",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "academic.class_subjects",
        table: "class_subjects",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-academic/tests/api.rs",
    },
    ModuleExpose {
        code: "people.persons",
        table: "persons",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.students",
        table: "students",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.student_categories",
        table: "student_categories",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.student_medical_info",
        table: "student_medical_info",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.guardians",
        table: "guardians",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.guardian_students",
        table: "guardian_students",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.enrollments",
        table: "enrollments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "people.enrollment_class_history",
        table: "enrollment_class_history",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.employees",
        table: "employees",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.teachers",
        table: "teachers",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.contract_types",
        table: "contract_types",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.contracts",
        table: "contracts",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.salary_revisions",
        table: "salary_revisions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.homeroom_assignments",
        table: "homeroom_assignments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.teaching_assignments",
        table: "teaching_assignments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "staff.assignment_replacements",
        table: "assignment_replacements",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-staff/tests/api.rs",
    },
    ModuleExpose {
        code: "timetable.rooms",
        table: "rooms",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-timetable/tests/api.rs",
    },
    ModuleExpose {
        code: "timetable.time_slots",
        table: "time_slots",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-timetable/tests/api.rs",
    },
    ModuleExpose {
        code: "timetable.timetables",
        table: "timetables",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-timetable/tests/api.rs",
    },
    ModuleExpose {
        code: "timetable.timetable_settings",
        table: "timetable_settings",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-timetable/tests/api/heures.rs",
    },
    ModuleExpose {
        code: "timetable.timetable_entries",
        table: "timetable_entries",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-timetable/tests/api.rs",
    },
    ModuleExpose {
        code: "attendance.attendance_sessions",
        table: "attendance_sessions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-attendance/tests/api.rs",
    },
    ModuleExpose {
        code: "attendance.attendance_records",
        table: "attendance_records",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-attendance/tests/api.rs",
    },
    ModuleExpose {
        code: "attendance.absence_justifications",
        table: "absence_justifications",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-attendance/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.evaluation_categories",
        table: "evaluation_categories",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.assessment_schemes",
        table: "assessment_schemes",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.category_weights",
        table: "category_weights",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.category_period_maxima",
        table: "category_period_maxima",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.appreciation_scales",
        table: "appreciation_scales",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.decision_rules",
        table: "decision_rules",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.evaluations",
        table: "evaluations",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.marks",
        table: "marks",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.mark_revisions",
        table: "mark_revisions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "assessment.subject_results",
        table: "subject_results",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-assessment/tests/api.rs",
    },
    ModuleExpose {
        code: "reportcard.report_card_templates",
        table: "report_card_templates",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-reportcard/tests/api.rs",
    },
    ModuleExpose {
        code: "reportcard.report_cards",
        table: "report_cards",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-reportcard/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.exchange_rates",
        table: "exchange_rates",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.fees",
        table: "fees",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.fee_applicabilities",
        table: "fee_applicabilities",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.fee_installments",
        table: "fee_installments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.discounts",
        table: "discounts",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.invoices",
        table: "invoices",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.invoice_lines",
        table: "invoice_lines",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.invoice_installments",
        table: "invoice_installments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.payment_methods",
        table: "payment_methods",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.cash_registers",
        table: "cash_registers",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.cash_register_cashiers",
        table: "cash_register_cashiers",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.cash_sessions",
        table: "cash_sessions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.payments",
        table: "payments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.payment_allocations",
        table: "payment_allocations",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.student_credits",
        table: "student_credits",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.receipts",
        table: "receipts",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.refunds",
        table: "refunds",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.expense_categories",
        table: "expense_categories",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "cash.expenses",
        table: "expenses",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.salary_components",
        table: "salary_components",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.contract_salary_components",
        table: "contract_salary_components",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.employee_advances",
        table: "employee_advances",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_runs",
        table: "payroll_runs",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_items",
        table: "payroll_items",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_item_details",
        table: "payroll_item_details",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_payments",
        table: "payroll_payments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payslips",
        table: "payslips",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "document.documents",
        table: "documents",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-document/tests/api.rs",
    },
    ModuleExpose {
        code: "notification.notifications",
        table: "notifications",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-notification/tests/api.rs",
    },
    ModuleExpose {
        code: "notification.notification_preferences",
        table: "notification_preferences",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-notification/tests/api.rs",
    },
    ModuleExpose {
        code: "reporting.export_jobs",
        table: "export_jobs",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-reporting/tests/api.rs",
    },
    ModuleExpose {
        code: "reporting.school_exports",
        table: "school_exports",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-reporting/tests/ecole.rs",
    },
    ModuleExpose {
        code: "reporting.school_export_files",
        table: "school_export_files",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-reporting/tests/ecole.rs",
    },
    ModuleExpose {
        code: "finance.invoice_line_discounts",
        table: "invoice_line_discounts",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.credit_notes",
        table: "credit_notes",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.fee_versions",
        table: "fee_versions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api.rs",
    },
    ModuleExpose {
        code: "finance.payment_plans",
        table: "payment_plans",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api/echeanciers.rs",
    },
    ModuleExpose {
        code: "finance.finance_settings",
        table: "finance_settings",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api/reglages.rs",
    },
    ModuleExpose {
        code: "finance.invoice_reminders",
        table: "invoice_reminders",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api/relances.rs",
    },
    ModuleExpose {
        code: "cash.refund_receipts",
        table: "refund_receipts",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-cash/tests/api/remboursements.rs",
    },
    ModuleExpose {
        code: "finance.payment_plan_installments",
        table: "payment_plan_installments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-finance/tests/api/echeanciers.rs",
    },
    ModuleExpose {
        code: "people.student_imports",
        table: "student_imports",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api/import.rs",
    },
    ModuleExpose {
        code: "people.student_import_rows",
        table: "student_import_rows",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api/import.rs",
    },
    ModuleExpose {
        code: "people.student_duplicate_dismissals",
        table: "student_duplicate_dismissals",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api/doublons.rs",
    },
    ModuleExpose {
        code: "people.student_photos",
        table: "student_photos",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-people/tests/api.rs",
    },
    ModuleExpose {
        code: "tenant.school_images",
        table: "school_images",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-tenant/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payslip_payments",
        table: "payslip_payments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.employee_advance_repayments",
        table: "employee_advance_repayments",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_variables",
        table: "payroll_variables",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_run_inclusions",
        table: "payroll_run_inclusions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "payroll.payroll_run_exclusions",
        table: "payroll_run_exclusions",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-payroll/tests/api.rs",
    },
    ModuleExpose {
        code: "notification.announcements",
        table: "announcements",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-notification/tests/api.rs",
    },
    ModuleExpose {
        code: "notification.notification_deliveries",
        table: "notification_deliveries",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-notification/tests/api.rs",
    },
    ModuleExpose {
        code: "notification.device_tokens",
        table: "device_tokens",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-notification/tests/api/appareils.rs",
    },
    ModuleExpose {
        code: "notification.push_deliveries",
        table: "push_deliveries",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/module-notification/tests/api/telephones.rs",
    },
    ModuleExpose {
        code: "notification.deadline_notices",
        table: "deadline_notices",
        tests: "backend/crates/socle/src/isolation_modules_tests.rs ; backend/crates/socle/src/notifier_tests.rs",
    },
];

/// Vecteurs d'attaque couverts par la suite d'isolation (architecture § 6.6) :
/// `(code, libellé)`.
pub const VECTEURS_ISOLATION: &[(&str, &str)] = &[
    ("identifiant", "Accès par identifiant d'un autre tenant"),
    ("path", "Accès par changement de paramètre ou de chemin"),
    ("payload", "Ajout d'un tenant_id forgé dans un payload"),
    ("cache", "Lecture via le mauvais cache Redis"),
    ("stockage", "Accès à une URL S3 signée d'un autre tenant"),
    ("job", "Exécution d'un job avec un tenant forgé"),
    ("contexte_db", "Oubli du contexte SET LOCAL"),
    ("role_db", "Rôle DB applicatif sans politique RLS"),
];

#[cfg(test)]
mod tests {
    use super::*;

    const RAPPORT_MD: &str = include_str!("../../../../docs/security/isolation-coverage.md");

    #[test]
    fn le_rapport_de_couverture_reference_chaque_module_et_vecteur() {
        for module in MODULES_EXPOSES {
            assert!(
                !module.code.is_empty() && RAPPORT_MD.contains(module.code),
                "module exposé absent du rapport de couverture : {}",
                module.code
            );
        }
        for (code, _libelle) in VECTEURS_ISOLATION {
            assert!(
                RAPPORT_MD.contains(code),
                "vecteur d'isolation absent du rapport de couverture : {code}"
            );
        }
    }
}
