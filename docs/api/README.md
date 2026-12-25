# Documentation de l'API

`openapi.json` décrit toutes les routes `/api/v1` en OpenAPI 3.1. Il s'ouvre dans Swagger UI, Redoc, Postman ou un générateur de clients. Il est écrit par `scripts/api/openapi.mjs` : on ne le modifie jamais à la main.

## Lire

| Élément | Où |
|---|---|
| Conventions communes (dates, montants, pagination, erreurs, idempotence) | `info.description`, reprise de [contrats-modules.md](../architecture/contrats-modules.md) § 2 |
| Droit exigé | `x-permission` : une seule de ces permissions suffit ; `x-permission-selon-le-cas` : exigée en plus dans certains cas |
| Contrôles | `x-controles` : `session`, `membre`, `partout` (rôle valable pour toute l'école), `perimetre`, `confirmation` (`X-Step-Up-Token`) |
| Description | Commentaire `///` de la fonction qui répond, à défaut la ligne de contrats-modules.md qui cite la route |
| Corps attendus | `components.schemas`, nommés d'après le code : `cash.encaissement.SaisiePaiement` |
| Réponses | Champs, types et valeurs nulles vus pendant les tests ; `x-non-observe` marque un contenu qu'aucun test n'a montré |

## Régénérer

Une route, un droit, un champ de corps, un paramètre ou un commentaire a changé (quelques secondes, sans compiler) :

```bash
node scripts/api/openapi.mjs
```

Une réponse a changé : rejouer les tests, avec PostgreSQL, en relevant la forme des réponses.

```bash
rm -rf /tmp/releve && mkdir /tmp/releve
(cd backend && OPENAPI_RELEVE=/tmp/releve cargo test --workspace -- --include-ignored)
node scripts/api/openapi.mjs --releve=/tmp/releve
```

Avec les tests d'un seul module, `--ajouter` complète les réponses connues au lieu de les remplacer. Relire ensuite les différences du fichier : ce sont celles du contrat.

## Ce qui est garanti

- La CI compare le fichier au code (`node scripts/api/openapi.mjs --verifier`) : une route, un droit, un paramètre ou un champ de corps qui diffère fait échouer la vérification et se lit dans son message.
- Pendant `cargo test`, chaque réponse de test est comparée au fichier. Un champ, un type ou un statut de succès qui n'y est pas fait échouer le test, avec la route et le champ.
- Le relevé ne contient que des noms de champs et des types, jamais une valeur.

## Ce qui ne l'est pas

- Un champ de corps est dit obligatoire quand le serveur ne peut pas lire la demande sans lui. Les règles métier ajoutent des exigences : elles répondent `422` avec le champ en cause.
- Un champ de réponse est dit obligatoire, ou jamais nul, parce que tous les tests l'ont montré ainsi. Un module peut ajouter des champs : un client ignore ceux qu'il ne connaît pas.
- Les codes d'erreur cités sont ceux que les tests ont provoqués ; d'autres sont possibles, dans la même enveloppe.

## État

<!-- GENERE : debut (scripts/api/openapi.mjs) -->

399 routes ; 0 ont au moins une réponse de succès observée.

Routes sans réponse de succès observée (399) :

- `PUT /api/v1/academics/class-subjects/{id}`
- `POST /api/v1/academics/class-subjects/{id}/deactivate`
- `GET /api/v1/academics/classes`
- `POST /api/v1/academics/classes`
- `GET /api/v1/academics/classes/{id}`
- `PUT /api/v1/academics/classes/{id}`
- `POST /api/v1/academics/classes/{id}/archive`
- `GET /api/v1/academics/classes/{id}/students`
- `GET /api/v1/academics/classes/{id}/subjects`
- `POST /api/v1/academics/classes/{id}/subjects`
- `POST /api/v1/academics/classes/{id}/subjects/apply-offering`
- `POST /api/v1/academics/cycles`
- `PUT /api/v1/academics/cycles/{id}`
- `POST /api/v1/academics/grades`
- `PUT /api/v1/academics/grades/{id}`
- `GET /api/v1/academics/offerings`
- `PUT /api/v1/academics/offerings`
- `POST /api/v1/academics/offerings/copy`
- `DELETE /api/v1/academics/periods/{id}`
- `PUT /api/v1/academics/periods/{id}`
- `POST /api/v1/academics/periods/{id}/status`
- `POST /api/v1/academics/sections`
- `PUT /api/v1/academics/sections/{id}`
- `GET /api/v1/academics/structure`
- `POST /api/v1/academics/structure/initialize`
- `GET /api/v1/academics/subjects`
- `POST /api/v1/academics/subjects`
- `PUT /api/v1/academics/subjects/{id}`
- `GET /api/v1/academics/years`
- `POST /api/v1/academics/years`
- `GET /api/v1/academics/years/{id}`
- `PUT /api/v1/academics/years/{id}`
- `POST /api/v1/academics/years/{id}/activate`
- `POST /api/v1/academics/years/{id}/close`
- `POST /api/v1/academics/years/{id}/periods`
- `POST /api/v1/academics/years/{id}/reopen`
- `GET /api/v1/academics/years/template`
- `GET /api/v1/assessment/appreciations`
- `PUT /api/v1/assessment/appreciations`
- `GET /api/v1/assessment/categories`
- `POST /api/v1/assessment/categories`
- `PUT /api/v1/assessment/categories/{id}`
- `GET /api/v1/assessment/courses`
- `GET /api/v1/assessment/courses/{id}`
- `GET /api/v1/assessment/decision-rules`
- `POST /api/v1/assessment/decision-rules`
- `PUT /api/v1/assessment/decision-rules/{id}`
- `GET /api/v1/assessment/evaluations`
- `POST /api/v1/assessment/evaluations`
- `DELETE /api/v1/assessment/evaluations/{id}`
- `GET /api/v1/assessment/evaluations/{id}`
- `PUT /api/v1/assessment/evaluations/{id}`
- `GET /api/v1/assessment/evaluations/{id}/marks`
- `PUT /api/v1/assessment/evaluations/{id}/marks`
- `POST /api/v1/assessment/evaluations/{id}/publish`
- `POST /api/v1/assessment/marks/{id}/correct`
- `GET /api/v1/assessment/marks/{id}/history`
- `GET /api/v1/assessment/results`
- `POST /api/v1/assessment/results/compute`
- `GET /api/v1/assessment/schemes`
- `POST /api/v1/assessment/schemes`
- `PUT /api/v1/assessment/schemes/{id}`
- `POST /api/v1/assessment/schemes/{id}/duplicate`
- `GET /api/v1/attendance/classes/{id}/summary`
- `GET /api/v1/attendance/justifications`
- `POST /api/v1/attendance/justifications`
- `POST /api/v1/attendance/justifications/{id}/review`
- `GET /api/v1/attendance/sessions`
- `POST /api/v1/attendance/sessions`
- `GET /api/v1/attendance/sessions/{id}`
- `POST /api/v1/attendance/sessions/{id}/lock`
- `PUT /api/v1/attendance/sessions/{id}/records`
- `POST /api/v1/attendance/sessions/{id}/submit`
- `GET /api/v1/attendance/students/{id}/history`
- `GET /api/v1/attendance/today`
- `GET /api/v1/audit/events`
- `GET /api/v1/audit/events/export`
- `POST /api/v1/auth/login`
- `POST /api/v1/auth/logout`
- `GET /api/v1/auth/mfa`
- `POST /api/v1/auth/mfa/confirm`
- `POST /api/v1/auth/mfa/enroll`
- `POST /api/v1/auth/mfa/verify`
- `POST /api/v1/auth/refresh`
- `POST /api/v1/auth/request-password-reset`
- `POST /api/v1/auth/resend-verification`
- `POST /api/v1/auth/reset-password`
- `POST /api/v1/auth/select-tenant`
- `GET /api/v1/auth/session`
- `GET /api/v1/auth/sessions`
- `DELETE /api/v1/auth/sessions/{session_id}`
- `POST /api/v1/auth/sessions/revoke-others`
- `POST /api/v1/auth/step-up`
- `POST /api/v1/auth/switch-tenant`
- `POST /api/v1/auth/verify-email`
- `GET /api/v1/documents`
- `POST /api/v1/documents`
- `DELETE /api/v1/documents/{id}`
- `GET /api/v1/documents/{id}`
- `POST /api/v1/documents/{id}/complete`
- `GET /api/v1/documents/{id}/download`
- `POST /api/v1/documents/{id}/scan`
- `GET /api/v1/documents/settings`
- `POST /api/v1/downloads`
- `GET /api/v1/downloads/{token}`
- `GET /api/v1/enrollments`
- `POST /api/v1/enrollments`
- `POST /api/v1/enrollments/{id}/change-class`
- `POST /api/v1/enrollments/{id}/complete`
- `GET /api/v1/enrollments/{id}/fees`
- `POST /api/v1/enrollments/{id}/transfer`
- `POST /api/v1/enrollments/{id}/withdraw`
- `POST /api/v1/enrollments/batch`
- `POST /api/v1/enrollments/batch/change-class`
- `POST /api/v1/enrollments/batch/complete`
- `GET /api/v1/family/children`
- `GET /api/v1/family/children/{id}/attendance`
- `GET /api/v1/family/children/{id}/finance`
- `GET /api/v1/family/children/{id}/marks`
- `GET /api/v1/family/children/{id}/report-cards`
- `GET /api/v1/family/children/{id}/timetable`
- `GET /api/v1/finance/balances`
- `GET /api/v1/finance/balances/overview`
- `GET /api/v1/finance/balances/students/{id}`
- `GET /api/v1/finance/cash-registers`
- `POST /api/v1/finance/cash-registers`
- `PUT /api/v1/finance/cash-registers/{id}`
- `GET /api/v1/finance/cash-registers/cashiers`
- `GET /api/v1/finance/cash-sessions`
- `GET /api/v1/finance/cash-sessions/{id}`
- `POST /api/v1/finance/cash-sessions/{id}/close`
- `GET /api/v1/finance/cash-sessions/current`
- `POST /api/v1/finance/cash-sessions/open`
- `GET /api/v1/finance/credit-notes/{id}/pdf`
- `GET /api/v1/finance/discounts`
- `POST /api/v1/finance/discounts`
- `POST /api/v1/finance/discounts/{id}/approve`
- `POST /api/v1/finance/discounts/{id}/reject`
- `GET /api/v1/finance/exchange-rates`
- `POST /api/v1/finance/exchange-rates`
- `PUT /api/v1/finance/exchange-rates/{id}`
- `POST /api/v1/finance/exchange-rates/{id}/validate`
- `GET /api/v1/finance/exchange-rates/current`
- `GET /api/v1/finance/expense-categories`
- `POST /api/v1/finance/expense-categories`
- `PUT /api/v1/finance/expense-categories/{id}`
- `GET /api/v1/finance/expenses`
- `POST /api/v1/finance/expenses`
- `GET /api/v1/finance/expenses/{id}`
- `PUT /api/v1/finance/expenses/{id}`
- `POST /api/v1/finance/expenses/{id}/approve`
- `POST /api/v1/finance/expenses/{id}/pay`
- `POST /api/v1/finance/expenses/{id}/reject`
- `POST /api/v1/finance/expenses/{id}/reverse`
- `POST /api/v1/finance/expenses/{id}/submit`
- `GET /api/v1/finance/fees`
- `POST /api/v1/finance/fees`
- `PUT /api/v1/finance/fees/{id}`
- `POST /api/v1/finance/fees/{id}/archive`
- `GET /api/v1/finance/fees/{id}/versions`
- `GET /api/v1/finance/invoices`
- `POST /api/v1/finance/invoices`
- `GET /api/v1/finance/invoices/{id}`
- `POST /api/v1/finance/invoices/{id}/credit-notes`
- `POST /api/v1/finance/invoices/{id}/issue`
- `DELETE /api/v1/finance/invoices/{id}/payment-plan`
- `POST /api/v1/finance/invoices/{id}/payment-plan`
- `GET /api/v1/finance/invoices/{id}/pdf`
- `POST /api/v1/finance/invoices/{id}/rebill`
- `POST /api/v1/finance/invoices/{id}/void`
- `POST /api/v1/finance/invoices/batch`
- `POST /api/v1/finance/invoices/batch/preview`
- `GET /api/v1/finance/payment-methods`
- `POST /api/v1/finance/payment-methods`
- `PUT /api/v1/finance/payment-methods/{id}`
- `GET /api/v1/finance/payments`
- `POST /api/v1/finance/payments`
- `GET /api/v1/finance/payments/{id}`
- `POST /api/v1/finance/payments/{id}/allocations`
- `POST /api/v1/finance/payments/{id}/reverse`
- `GET /api/v1/finance/payments/counter`
- `GET /api/v1/finance/payments/credits`
- `GET /api/v1/finance/receipts/{id}`
- `GET /api/v1/finance/receipts/{id}/pdf`
- `GET /api/v1/finance/refunds`
- `POST /api/v1/finance/refunds`
- `GET /api/v1/finance/refunds/{id}`
- `POST /api/v1/finance/refunds/{id}/approve`
- `POST /api/v1/finance/refunds/{id}/pay`
- `POST /api/v1/finance/refunds/{id}/reject`
- `GET /api/v1/guardians`
- `GET /api/v1/guardians/{id}`
- `PUT /api/v1/guardians/{id}`
- `POST /api/v1/guardians/{id}/account`
- `DELETE /api/v1/guardians/links/{id}`
- `PUT /api/v1/guardians/links/{id}`
- `POST /api/v1/guardians/links/{id}/verify`
- `GET /api/v1/invitations`
- `POST /api/v1/invitations`
- `POST /api/v1/invitations/accept`
- `GET /api/v1/me`
- `GET /api/v1/notifications`
- `GET /api/v1/notifications/{id}`
- `POST /api/v1/notifications/{id}/read`
- `GET /api/v1/notifications/announcements`
- `POST /api/v1/notifications/announcements`
- `POST /api/v1/notifications/announcements/preview`
- `GET /api/v1/notifications/announcements/targets`
- `GET /api/v1/notifications/count`
- `POST /api/v1/notifications/devices`
- `DELETE /api/v1/notifications/devices/{id}`
- `GET /api/v1/notifications/preferences`
- `PUT /api/v1/notifications/preferences`
- `POST /api/v1/notifications/read-all`
- `GET /api/v1/payroll/advances`
- `POST /api/v1/payroll/advances`
- `POST /api/v1/payroll/advances/{id}/approve`
- `POST /api/v1/payroll/advances/{id}/cancel`
- `POST /api/v1/payroll/advances/{id}/repay`
- `GET /api/v1/payroll/components`
- `POST /api/v1/payroll/components`
- `PUT /api/v1/payroll/components/{id}`
- `POST /api/v1/payroll/components/{id}/apply`
- `GET /api/v1/payroll/contracts/{id}/components`
- `POST /api/v1/payroll/contracts/{id}/components`
- `DELETE /api/v1/payroll/contracts/{id}/components/{rattachement}`
- `POST /api/v1/payroll/contracts/{id}/components/{rattachement}/end`
- `GET /api/v1/payroll/employees`
- `GET /api/v1/payroll/me/payslips`
- `GET /api/v1/payroll/payslips/{id}`
- `POST /api/v1/payroll/payslips/{id}/payment`
- `POST /api/v1/payroll/payslips/{id}/payment/fail`
- `GET /api/v1/payroll/payslips/{id}/pdf`
- `GET /api/v1/payroll/runs`
- `POST /api/v1/payroll/runs`
- `GET /api/v1/payroll/runs/{id}`
- `POST /api/v1/payroll/runs/{id}/approve`
- `POST /api/v1/payroll/runs/{id}/calculate`
- `POST /api/v1/payroll/runs/{id}/cancel`
- `POST /api/v1/payroll/runs/{id}/correct`
- `GET /api/v1/payroll/runs/{id}/items`
- `POST /api/v1/payroll/runs/{id}/pay`
- `GET /api/v1/payroll/variables`
- `POST /api/v1/payroll/variables`
- `DELETE /api/v1/payroll/variables/{id}`
- `PUT /api/v1/payroll/variables/{id}`
- `GET /api/v1/permissions`
- `GET /api/v1/platform/invoices`
- `POST /api/v1/platform/invoices`
- `GET /api/v1/platform/invoices/{id}`
- `POST /api/v1/platform/invoices/{id}/credit-notes`
- `POST /api/v1/platform/invoices/{id}/payments`
- `GET /api/v1/platform/invoices/exchange-rates`
- `POST /api/v1/platform/invoices/exchange-rates`
- `GET /api/v1/platform/plans`
- `POST /api/v1/platform/plans`
- `PUT /api/v1/platform/plans/{id}`
- `GET /api/v1/platform/subscriptions`
- `POST /api/v1/platform/subscriptions`
- `GET /api/v1/platform/subscriptions/{id}`
- `POST /api/v1/platform/subscriptions/{id}/{transition}`
- `PUT /api/v1/platform/subscriptions/{id}/modules`
- `PUT /api/v1/platform/subscriptions/{id}/plan`
- `POST /api/v1/platform/subscriptions/run-due`
- `GET /api/v1/platform/subscriptions/unsubscribed`
- `GET /api/v1/platform/support`
- `POST /api/v1/platform/support`
- `POST /api/v1/platform/support/{id}/close`
- `GET /api/v1/platform/support/{id}/diagnostic`
- `GET /api/v1/platform/tenants`
- `POST /api/v1/platform/tenants`
- `POST /api/v1/platform/tenants/{tenant_id}/activate`
- `POST /api/v1/platform/tenants/{tenant_id}/archive`
- `POST /api/v1/platform/tenants/{tenant_id}/reactivate`
- `POST /api/v1/platform/tenants/{tenant_id}/suspend`
- `GET /api/v1/report-cards`
- `GET /api/v1/report-cards/{id}`
- `POST /api/v1/report-cards/{id}/amend`
- `PUT /api/v1/report-cards/{id}/appraisal`
- `GET /api/v1/report-cards/{id}/pdf`
- `GET /api/v1/report-cards/annual`
- `GET /api/v1/report-cards/checks`
- `POST /api/v1/report-cards/generate`
- `GET /api/v1/report-cards/pdf`
- `POST /api/v1/report-cards/publish`
- `POST /api/v1/report-cards/review`
- `GET /api/v1/report-cards/template`
- `PUT /api/v1/report-cards/template`
- `GET /api/v1/reports/{report}`
- `GET /api/v1/reports/{report}/export`
- `POST /api/v1/reports/{report}/exports`
- `GET /api/v1/reports/dashboard`
- `GET /api/v1/reports/exports`
- `GET /api/v1/reports/exports/{id}/download`
- `GET /api/v1/roles`
- `GET /api/v1/roles/custom`
- `POST /api/v1/roles/custom`
- `DELETE /api/v1/roles/custom/{role_id}`
- `GET /api/v1/roles/custom/{role_id}`
- `PUT /api/v1/roles/custom/{role_id}`
- `POST /api/v1/roles/custom/{role_id}/activate`
- `POST /api/v1/roles/custom/{role_id}/deactivate`
- `GET /api/v1/school`
- `PUT /api/v1/school`
- `GET /api/v1/school/campuses`
- `POST /api/v1/school/campuses`
- `PUT /api/v1/school/campuses/{id}`
- `DELETE /api/v1/school/images/{genre}`
- `GET /api/v1/school/images/{genre}`
- `PUT /api/v1/school/images/{genre}`
- `GET /api/v1/school/numbering`
- `PUT /api/v1/school/numbering`
- `GET /api/v1/school/setup`
- `GET /api/v1/staff/accounts`
- `GET /api/v1/staff/assignments/courses`
- `POST /api/v1/staff/assignments/courses`
- `POST /api/v1/staff/assignments/courses/{id}/end`
- `GET /api/v1/staff/assignments/homeroom`
- `POST /api/v1/staff/assignments/homeroom`
- `POST /api/v1/staff/assignments/homeroom/{id}/end`
- `GET /api/v1/staff/assignments/overview`
- `GET /api/v1/staff/contract-types`
- `POST /api/v1/staff/contract-types`
- `PUT /api/v1/staff/contract-types/{id}`
- `GET /api/v1/staff/contracts/{id}`
- `PUT /api/v1/staff/contracts/{id}`
- `POST /api/v1/staff/contracts/{id}/activate`
- `POST /api/v1/staff/contracts/{id}/end`
- `GET /api/v1/staff/contracts/{id}/salary-revisions`
- `POST /api/v1/staff/contracts/{id}/salary-revisions`
- `GET /api/v1/staff/employees`
- `POST /api/v1/staff/employees`
- `GET /api/v1/staff/employees/{id}`
- `PUT /api/v1/staff/employees/{id}`
- `DELETE /api/v1/staff/employees/{id}/account`
- `POST /api/v1/staff/employees/{id}/account`
- `GET /api/v1/staff/employees/{id}/contracts`
- `POST /api/v1/staff/employees/{id}/contracts`
- `POST /api/v1/staff/employees/{id}/status`
- `GET /api/v1/staff/employees/{id}/status-impact`
- `GET /api/v1/staff/functions`
- `GET /api/v1/staff/me/workload`
- `GET /api/v1/staff/teachers`
- `POST /api/v1/staff/teachers`
- `GET /api/v1/staff/teachers/{id}`
- `PUT /api/v1/staff/teachers/{id}`
- `GET /api/v1/staff/teachers/{id}/workload`
- `GET /api/v1/students`
- `POST /api/v1/students`
- `GET /api/v1/students/{id}`
- `PUT /api/v1/students/{id}`
- `POST /api/v1/students/{id}/account`
- `POST /api/v1/students/{id}/archive`
- `POST /api/v1/students/{id}/guardians`
- `GET /api/v1/students/{id}/medical`
- `PUT /api/v1/students/{id}/medical`
- `POST /api/v1/students/{id}/restore`
- `GET /api/v1/students/categories`
- `POST /api/v1/students/categories`
- `GET /api/v1/subscriptions/current`
- `GET /api/v1/subscriptions/invoices`
- `GET /api/v1/subscriptions/modules`
- `GET /api/v1/subscriptions/support`
- `POST /api/v1/subscriptions/support/{id}/{decision}`
- `GET /api/v1/sync/pull`
- `POST /api/v1/sync/push`
- `GET /api/v1/tenant/education-levels`
- `PUT /api/v1/tenant/education-levels`
- `GET /api/v1/timetable/classes/{id}`
- `DELETE /api/v1/timetable/classes/{id}/draft`
- `POST /api/v1/timetable/classes/{id}/draft`
- `PUT /api/v1/timetable/classes/{id}/entries`
- `GET /api/v1/timetable/classes/{id}/history`
- `GET /api/v1/timetable/classes/{id}/options`
- `POST /api/v1/timetable/classes/{id}/publish`
- `GET /api/v1/timetable/classes/{id}/review`
- `DELETE /api/v1/timetable/entries/{id}`
- `GET /api/v1/timetable/me`
- `GET /api/v1/timetable/overview`
- `GET /api/v1/timetable/rooms`
- `POST /api/v1/timetable/rooms`
- `PUT /api/v1/timetable/rooms/{id}`
- `GET /api/v1/timetable/rooms/{id}/week`
- `GET /api/v1/timetable/slots`
- `POST /api/v1/timetable/slots`
- `DELETE /api/v1/timetable/slots/{id}`
- `PUT /api/v1/timetable/slots/{id}`
- `PUT /api/v1/timetable/slots/day`
- `POST /api/v1/timetable/slots/duplicate`
- `GET /api/v1/timetable/teachers/{id}`
- `GET /api/v1/users`
- `GET /api/v1/users/{user_id}`
- `POST /api/v1/users/{user_id}/archive`
- `POST /api/v1/users/{user_id}/deactivate`
- `GET /api/v1/users/{user_id}/roles`
- `POST /api/v1/users/{user_id}/roles`
- `DELETE /api/v1/users/{user_id}/roles/{assignment_id}`
- `GET /api/v1/users/{user_id}/sessions`
- `POST /api/v1/users/{user_id}/sessions/revoke`

<!-- GENERE : fin -->
