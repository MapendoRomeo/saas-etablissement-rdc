-- Migration 0066 (FR-SAAS-006 à 008, 010 à 012, FR-SBS-003, FR-AUD-005, UX-PLT-04,
-- UX-TNT-10) : la plateforme se pilote.
--
-- Mêmes règles qu'en 0029 : ces tables appartiennent à la plateforme, `app_rw` n'y a
-- aucun privilège et passe par des fonctions SECURITY DEFINER qui revérifient en base la
-- permission `saas.*` de l'acteur ; un refus métier est une exception de classe `SA`.
--
--   * `saas_settings`  : réglages de la plateforme, une seule ligne ;
--   * `saas_expenses`  : ses dépenses, corrigées par une contre-écriture ;
--   * `saas_messages`  : ce qu'elle a écrit aux écoles, et à lesquelles.
--
-- Les données existantes ne changent pas. Les fonctions de 0019 et 0029 refaites ici
-- gardent leur signature : l'API en service pendant la mise à jour les appelle encore.

-- ---------------------------------------------------------------------------
-- 1. Droits
-- ---------------------------------------------------------------------------

-- Le super-administrateur lit la facturation sans la modifier ; le super-comptable lit le
-- tableau de bord, qui porte les échéances et les impayés (UC-SAS-009).
INSERT INTO saas_role_permissions (role_code, permission_code) VALUES
    ('SUPER_ADMIN', 'saas.billing.read'),
    ('SUPER_COMPTABLE', 'saas.stats.read')
ON CONFLICT DO NOTHING;

CREATE FUNCTION saas_peut(p_acteur uuid, p_permission text)
RETURNS boolean
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM iam_permissions_globales_utilisateur(p_acteur) p
                    WHERE p.permission_code = p_permission);
$$;

-- ---------------------------------------------------------------------------
-- 2. L'espace technique n'est pas une école
-- ---------------------------------------------------------------------------

-- Une session appartient toujours à un établissement : `plateforme` accueille les comptes
-- de la plateforme (programme `compte-plateforme`). Il ne se compte pas, ne s'abonne pas
-- et ne se suspend pas depuis une liste.
CREATE FUNCTION saas_est_une_ecole(p_code text)
RETURNS boolean
LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path = public, pg_temp AS $$
    SELECT p_code <> 'plateforme';
$$;

CREATE OR REPLACE FUNCTION iam_lister_tenants_plateforme(p_actor_user_id uuid)
RETURNS TABLE (
    tenant_id uuid,
    code text,
    name text,
    status text,
    establishment_type text,
    country text,
    domain text,
    activated_at text,
    suspended_at text,
    archived_at text,
    created_at text,
    updated_at text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT t.id,
           t.code,
           t.name,
           t.status,
           t.establishment_type,
           t.country,
           t.domain,
           CASE WHEN t.activated_at IS NULL THEN NULL
                ELSE to_char(t.activated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           CASE WHEN t.suspended_at IS NULL THEN NULL
                ELSE to_char(t.suspended_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           CASE WHEN t.archived_at IS NULL THEN NULL
                ELSE to_char(t.archived_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
           END,
           to_char(t.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
           to_char(t.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"')
    FROM public.tenants t
    WHERE public.saas_est_une_ecole(t.code)
      AND EXISTS (
        SELECT 1
        FROM public.users u
        JOIN public.global_role_assignments gra ON gra.user_id = u.id
        JOIN public.saas_role_permissions srp ON srp.role_code = gra.role_code
        WHERE u.id = p_actor_user_id
          AND u.status = 'active'
          AND srp.permission_code = 'saas.tenant.read'
    )
    ORDER BY t.created_at DESC, t.id;
$$;

CREATE OR REPLACE FUNCTION saas_etablissements_sans_abonnement(p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage');
    RETURN jsonb_build_object('items', (
        SELECT coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'code', t.code, 'name', t.name,
                                                     'status', t.status) ORDER BY t.name), '[]'::jsonb)
          FROM tenants t
         WHERE t.status <> 'archived' AND saas_est_une_ecole(t.code) AND NOT EXISTS (
            SELECT 1 FROM saas_subscriptions a
             WHERE a.tenant_id = t.id AND a.status NOT IN ('cancelled', 'expired'))));
END;
$$;

-- `p_tri` : `tenant`, `plan`, `students`, `period_end`, précédé de `-` pour décroître. Nul :
-- les abonnements en cours d'abord, échéance la plus proche en tête, comme avant.
CREATE FUNCTION saas_lister_abonnements(
    p_acteur uuid, p_statut text, p_alerte text, p_recherche text, p_tri text, p_limite bigint,
    p_decalage bigint
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage');
    RETURN (
        WITH retenus AS (
            SELECT a, t.name AS nom, p.name AS offre
              FROM saas_subscriptions a
              JOIN tenants t ON t.id = a.tenant_id
              JOIN saas_plans p ON p.id = a.plan_id
             WHERE (CASE coalesce(p_statut, 'open')
                        WHEN 'all' THEN true
                        WHEN 'open' THEN a.status NOT IN ('cancelled', 'expired')
                        ELSE a.status = p_statut END)
               AND (p_alerte IS DISTINCT FROM 'due_soon' OR (a.status IN ('trial', 'active')
                    AND a.current_period_end - v_jour <= a.reminder_days))
               AND (p_recherche IS NULL OR strpos(saas_sans_accents(t.name || ' ' || t.code),
                                                  saas_sans_accents(p_recherche)) > 0)),
        ranges AS (
            SELECT r.a, row_number() OVER (ORDER BY
                       CASE WHEN p_tri IS NULL THEN (r.a).status IN ('cancelled', 'expired') END,
                       CASE p_tri WHEN 'tenant' THEN saas_sans_accents(r.nom)
                                  WHEN 'plan' THEN saas_sans_accents(r.offre) END,
                       CASE p_tri WHEN '-tenant' THEN saas_sans_accents(r.nom)
                                  WHEN '-plan' THEN saas_sans_accents(r.offre) END DESC,
                       CASE WHEN p_tri = 'students' THEN (r.a).student_count END NULLS FIRST,
                       CASE WHEN p_tri = '-students' THEN (r.a).student_count END DESC NULLS LAST,
                       CASE WHEN p_tri = '-period_end' THEN (r.a).current_period_end END DESC,
                       (r.a).current_period_end, r.nom, (r.a).id) AS rang
              FROM retenus r),
        filtres AS (SELECT * FROM ranges ORDER BY rang LIMIT p_limite OFFSET p_decalage)
        SELECT jsonb_build_object(
            'items', coalesce((SELECT jsonb_agg(saas_abonnement_json(f.a) ORDER BY f.rang)
                                 FROM filtres f), '[]'::jsonb),
            'total', (SELECT count(*) FROM retenus),
            'summary', (SELECT jsonb_build_object(
                    'open', count(*) FILTER (WHERE s.status NOT IN ('cancelled', 'expired')),
                    'trial', count(*) FILTER (WHERE s.status = 'trial'),
                    'past_due', count(*) FILTER (WHERE s.status = 'past_due'),
                    'suspended', count(*) FILTER (WHERE s.status = 'suspended'),
                    'due_soon', count(*) FILTER (WHERE s.status IN ('trial', 'active')
                                                 AND s.current_period_end - v_jour <= s.reminder_days),
                    'without_subscription', (SELECT count(*) FROM tenants t
                        WHERE t.status <> 'archived' AND saas_est_une_ecole(t.code)
                          AND NOT EXISTS (SELECT 1 FROM saas_subscriptions x
                            WHERE x.tenant_id = t.id AND x.status NOT IN ('cancelled', 'expired'))))
                  FROM saas_subscriptions s)));
END;
$$;

CREATE OR REPLACE FUNCTION saas_lister_abonnements(
    p_acteur uuid, p_statut text, p_alerte text, p_recherche text, p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT saas_lister_abonnements(p_acteur, p_statut, p_alerte, p_recherche, NULL, p_limite, p_decalage);
$$;

-- Une facture se cherche par son numéro ou par l'école ; l'historique d'un abonnement dit
-- maintenant qui a décidé, et plus seulement « la plateforme ».
CREATE OR REPLACE FUNCTION saas_lire_abonnement(p_acteur uuid, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    a saas_subscriptions;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage');
    SELECT * INTO a FROM saas_subscriptions WHERE id = p_id;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet abonnement est introuvable.'); END IF;
    RETURN saas_abonnement_json(a) || jsonb_build_object('events', (
        SELECT coalesce(jsonb_agg(jsonb_build_object(
                   'id', e.id, 'type', e.event_type, 'from_status', e.from_status,
                   'to_status', e.to_status, 'reason', e.reason, 'details', e.details,
                   'automatic', e.actor_user_id IS NULL, 'actor', u.email,
                   'created_at', e.created_at)
                 ORDER BY e.created_at DESC, e.id), '[]'::jsonb)
          FROM saas_subscription_events e LEFT JOIN users u ON u.id = e.actor_user_id
         WHERE e.subscription_id = a.id));
END;
$$;

-- Le rappel d'échéance dit si l'accès se ferme ensuite : essai non converti, abonnement
-- sans renouvellement ou résiliation programmée.
CREATE FUNCTION saas_ferme_a_l_echeance(p_abonnement uuid)
RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT coalesce((
        SELECT a.status = 'trial' OR NOT a.auto_renew OR a.cancellation_requested_at IS NOT NULL
          FROM saas_subscriptions a
         WHERE a.id = p_abonnement
           AND a.tenant_id = nullif(current_setting('app.tenant_id', true), '')::uuid), false);
$$;

-- ---------------------------------------------------------------------------
-- 3. Réglages (FR-SAAS-006)
-- ---------------------------------------------------------------------------

-- Seulement ce que le logiciel applique : l'identité imprimée sur les factures et les
-- reçus, l'adresse donnée aux écoles, les délais proposés à la création d'une offre et la
-- durée au-delà de laquelle un accès de support ne se demande pas.
CREATE TABLE saas_settings (
    singleton           boolean     PRIMARY KEY DEFAULT true,
    publisher_name      text        NOT NULL,
    publisher_details   text,
    support_email       text,
    default_trial_days  integer     NOT NULL,
    default_grace_days  integer     NOT NULL,
    support_max_minutes integer     NOT NULL,
    updated_by          uuid        REFERENCES users (id),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    version             bigint      NOT NULL DEFAULT 1,
    CONSTRAINT saas_settings_une_ligne CHECK (singleton),
    CONSTRAINT saas_settings_publisher_check CHECK (
        char_length(btrim(publisher_name)) BETWEEN 2 AND 120
        AND (publisher_details IS NULL OR char_length(publisher_details) BETWEEN 1 AND 500)),
    CONSTRAINT saas_settings_email_check
        CHECK (support_email IS NULL OR char_length(support_email) BETWEEN 5 AND 254),
    CONSTRAINT saas_settings_days_check
        CHECK (default_trial_days BETWEEN 0 AND 365 AND default_grace_days BETWEEN 0 AND 180),
    -- Bornes de `support_access_grants_duration_check` (0029).
    CONSTRAINT saas_settings_support_check CHECK (support_max_minutes BETWEEN 15 AND 480)
);
INSERT INTO saas_settings (publisher_name, default_trial_days, default_grace_days, support_max_minutes)
VALUES ('Administration de la plateforme', 30, 15, 480);

-- Rien de confidentiel : ce nom et cette adresse sont écrits sur les factures. Sans acteur,
-- car le worker s'en sert aussi pour ses messages.
CREATE FUNCTION saas_parametres()
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'publisher_name', s.publisher_name, 'publisher_details', s.publisher_details,
        'support_email', s.support_email, 'default_trial_days', s.default_trial_days,
        'default_grace_days', s.default_grace_days, 'support_max_minutes', s.support_max_minutes,
        'updated_at', s.updated_at, 'version', s.version)
      FROM saas_settings s;
$$;

CREATE FUNCTION saas_enregistrer_parametres(
    p_acteur uuid, p_version bigint, p_nom text, p_mentions text, p_contact text, p_essai integer,
    p_grace integer, p_support integer
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_avant jsonb;
    v_version bigint;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.settings.manage');
    SELECT version INTO STRICT v_version FROM saas_settings FOR UPDATE;
    IF v_version IS DISTINCT FROM p_version THEN PERFORM saas_version_perimee(); END IF;
    v_avant := saas_parametres();
    UPDATE saas_settings
       SET publisher_name = p_nom, publisher_details = p_mentions, support_email = p_contact,
           default_trial_days = p_essai, default_grace_days = p_grace, support_max_minutes = p_support,
           updated_by = p_acteur, updated_at = now(), version = version + 1;
    RETURN jsonb_build_object('before', v_avant, 'settings', saas_parametres());
END;
$$;

-- ---------------------------------------------------------------------------
-- 4. Dépenses et résultat (FR-SAAS-007)
-- ---------------------------------------------------------------------------

-- Une dépense enregistrée ne change plus. Une erreur se corrige par une écriture inverse,
-- datée du jour de la correction : le rapport d'un mois déjà remis reste vrai.
CREATE TABLE saas_expenses (
    id                  uuid        PRIMARY KEY,
    number              text        NOT NULL,
    category            text        NOT NULL,
    beneficiary         text        NOT NULL,
    -- Négatif pour une contre-écriture : une somme suffit à tout rapport.
    amount_minor        bigint      NOT NULL,
    currency            text        NOT NULL,
    spent_on            date        NOT NULL,
    reference           text,
    reason              text        NOT NULL,
    reverses_expense_id uuid        REFERENCES saas_expenses (id),
    idempotency_key     text        NOT NULL,
    recorded_by         uuid        NOT NULL REFERENCES users (id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT saas_expenses_number_unique UNIQUE (number),
    CONSTRAINT saas_expenses_key_unique UNIQUE (idempotency_key),
    -- Une dépense ne s'annule qu'une fois.
    CONSTRAINT saas_expenses_reversal_unique UNIQUE (reverses_expense_id),
    CONSTRAINT saas_expenses_category_check CHECK (category IN (
        'hosting', 'messaging', 'staff', 'services', 'communication', 'travel', 'equipment',
        'bank_fees', 'taxes', 'other')),
    CONSTRAINT saas_expenses_beneficiary_check
        CHECK (char_length(btrim(beneficiary)) BETWEEN 2 AND 150),
    CONSTRAINT saas_expenses_amount_check
        CHECK (amount_minor <> 0 AND (amount_minor < 0) = (reverses_expense_id IS NOT NULL)),
    CONSTRAINT saas_expenses_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT saas_expenses_reference_check
        CHECK (reference IS NULL OR char_length(reference) BETWEEN 1 AND 120),
    CONSTRAINT saas_expenses_reason_check CHECK (char_length(btrim(reason)) BETWEEN 5 AND 500)
);
CREATE INDEX saas_expenses_date_idx ON saas_expenses (spent_on DESC, number DESC);
CREATE TRIGGER saas_expenses_ajout_seul BEFORE UPDATE OR DELETE ON saas_expenses
    FOR EACH ROW EXECUTE FUNCTION saas_refuser_alteration();

-- Même numérotation qu'en 0029, avec les dépenses (`DS`).
CREATE OR REPLACE FUNCTION saas_prochain_numero(p_type text, p_annee integer)
RETURNS text
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_numero bigint;
BEGIN
    INSERT INTO saas_document_sequences (document_type, year, last_number)
    VALUES (p_type, p_annee, 1)
    ON CONFLICT (document_type, year)
    DO UPDATE SET last_number = saas_document_sequences.last_number + 1
    RETURNING last_number INTO v_numero;
    RETURN concat_ws('-', CASE p_type WHEN 'invoice' THEN 'FS' WHEN 'credit_note' THEN 'AS'
                                      WHEN 'receipt' THEN 'RS' WHEN 'expense' THEN 'DS' END,
                     p_annee, lpad(v_numero::text, greatest(5, length(v_numero::text)), '0'));
END;
$$;

CREATE FUNCTION saas_depense_json(d saas_expenses)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', d.id, 'number', d.number, 'category', d.category, 'beneficiary', d.beneficiary,
        'amount_minor', d.amount_minor, 'currency', d.currency, 'spent_on', d.spent_on,
        'reference', d.reference, 'reason', d.reason,
        'reverses', (SELECT jsonb_build_object('id', o.id, 'number', o.number)
                       FROM saas_expenses o WHERE o.id = d.reverses_expense_id),
        'reversed_by', (SELECT jsonb_build_object('id', c.id, 'number', c.number,
                               'spent_on', c.spent_on, 'reason', c.reason)
                          FROM saas_expenses c WHERE c.reverses_expense_id = d.id),
        'recorded_by', (SELECT u.email FROM users u WHERE u.id = d.recorded_by),
        'created_at', d.created_at);
$$;

-- `p_tri` : `spent_on`, `beneficiary` ou `amount`, précédé de `-` pour décroître.
CREATE FUNCTION saas_lister_depenses(
    p_acteur uuid, p_categorie text, p_devise text, p_du date, p_au date, p_recherche text,
    p_tri text, p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.expense.manage');
    RETURN (
        WITH retenues AS (
            SELECT d FROM saas_expenses d
             WHERE (p_categorie IS NULL OR d.category = p_categorie)
               AND (p_devise IS NULL OR d.currency = p_devise)
               AND (p_du IS NULL OR d.spent_on >= p_du) AND (p_au IS NULL OR d.spent_on <= p_au)
               AND (p_recherche IS NULL OR strpos(
                        saas_sans_accents(concat_ws(' ', d.number, d.beneficiary, d.reference, d.reason)),
                        saas_sans_accents(p_recherche)) > 0)),
        ranges AS (
            SELECT r.d, row_number() OVER (ORDER BY
                       CASE WHEN p_tri = 'beneficiary' THEN saas_sans_accents((r.d).beneficiary) END,
                       CASE WHEN p_tri = '-beneficiary' THEN saas_sans_accents((r.d).beneficiary) END DESC,
                       -- Des dollars et des francs ne se comparent pas : une devise après l'autre.
                       CASE WHEN p_tri IN ('amount', '-amount') THEN (r.d).currency END DESC,
                       CASE WHEN p_tri = 'amount' THEN (r.d).amount_minor END,
                       CASE WHEN p_tri = '-amount' THEN (r.d).amount_minor END DESC,
                       CASE WHEN p_tri = 'spent_on' THEN (r.d).spent_on END,
                       (r.d).spent_on DESC, (r.d).created_at DESC, (r.d).id) AS rang
              FROM retenues r)
        SELECT jsonb_build_object(
            'items', coalesce((SELECT jsonb_agg(saas_depense_json(x.d) ORDER BY x.rang)
                                 FROM (SELECT * FROM ranges ORDER BY rang
                                        LIMIT p_limite OFFSET p_decalage) x), '[]'::jsonb),
            'total', (SELECT count(*) FROM retenues)));
END;
$$;

CREATE FUNCTION saas_enregistrer_depense(
    p_acteur uuid, p_categorie text, p_beneficiaire text, p_montant bigint, p_devise text, p_date date,
    p_reference text, p_motif text, p_cle text
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
    d      saas_expenses;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.expense.manage');
    -- Deux envois de la même saisie s'attendent : le second relit le premier.
    PERFORM pg_advisory_xact_lock(hashtextextended('saas_expenses:' || p_cle, 0));
    SELECT * INTO d FROM saas_expenses WHERE idempotency_key = p_cle;
    IF FOUND THEN
        IF (d.category, d.beneficiary, d.amount_minor, d.currency, d.spent_on, d.reason, d.recorded_by)
               = (p_categorie, p_beneficiaire, p_montant, p_devise, p_date, p_motif, p_acteur)
           AND d.reference IS NOT DISTINCT FROM p_reference AND d.reverses_expense_id IS NULL THEN
            RETURN jsonb_build_object('replayed', true, 'expense', saas_depense_json(d));
        END IF;
        PERFORM saas_refuser('SA409', 'IDEMPOTENCY_KEY_REUSED',
            'Cette clé d''idempotence a déjà servi à une autre opération.');
    END IF;
    IF p_date > v_jour THEN
        PERFORM saas_refuser('SA422', 'EXPENSE_DATE_INVALID', 'La date de la dépense ne peut pas être future.');
    END IF;
    INSERT INTO saas_expenses (id, number, category, beneficiary, amount_minor, currency, spent_on,
                               reference, reason, idempotency_key, recorded_by)
    VALUES (gen_random_uuid(), saas_prochain_numero('expense', extract(year FROM v_jour)::integer),
            p_categorie, p_beneficiaire, p_montant, p_devise, p_date, p_reference, p_motif, p_cle, p_acteur)
    RETURNING * INTO d;
    RETURN jsonb_build_object('replayed', false, 'expense', saas_depense_json(d));
END;
$$;

CREATE FUNCTION saas_annuler_depense(p_acteur uuid, p_id uuid, p_motif text, p_cle text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
    d      saas_expenses;
    c      saas_expenses;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.expense.manage');
    SELECT * INTO d FROM saas_expenses WHERE id = p_id FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cette dépense est introuvable.'); END IF;
    SELECT * INTO c FROM saas_expenses WHERE idempotency_key = p_cle;
    IF FOUND THEN
        IF (c.reverses_expense_id, c.reason, c.recorded_by) = (p_id, p_motif, p_acteur) THEN
            RETURN jsonb_build_object('replayed', true, 'expense', saas_depense_json(d),
                                      'reversal', saas_depense_json(c));
        END IF;
        PERFORM saas_refuser('SA409', 'IDEMPOTENCY_KEY_REUSED',
            'Cette clé d''idempotence a déjà servi à une autre opération.');
    END IF;
    IF d.reverses_expense_id IS NOT NULL THEN
        PERFORM saas_refuser('SA409', 'EXPENSE_IS_REVERSAL',
            'Cette écriture annule déjà une dépense. Enregistrez la dépense de nouveau.');
    END IF;
    IF EXISTS (SELECT 1 FROM saas_expenses x WHERE x.reverses_expense_id = d.id) THEN
        PERFORM saas_refuser('SA409', 'EXPENSE_ALREADY_REVERSED', 'Cette dépense est déjà annulée.');
    END IF;
    INSERT INTO saas_expenses (id, number, category, beneficiary, amount_minor, currency, spent_on,
                               reference, reason, reverses_expense_id, idempotency_key, recorded_by)
    VALUES (gen_random_uuid(), saas_prochain_numero('expense', extract(year FROM v_jour)::integer),
            d.category, d.beneficiary, -d.amount_minor, d.currency, v_jour, d.number, p_motif, d.id,
            p_cle, p_acteur)
    RETURNING * INTO c;
    RETURN jsonb_build_object('replayed', false, 'expense', saas_depense_json(d),
                              'reversal', saas_depense_json(c));
END;
$$;

-- Mois par mois et par devise, jamais d'addition entre dollars et francs. Facturé : factures
-- émises moins avoirs. Encaissé : dans la devise reçue, à la date du règlement. Le résultat
-- compare ce qui est entré à ce qui est sorti.
CREATE FUNCTION saas_resultat(p_acteur uuid, p_du date, p_au date)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.expense.manage', 'saas.report.export');
    RETURN jsonb_build_object('from', p_du, 'to', p_au, 'currencies', (
        WITH mouvements AS (
            SELECT f.currency, f.issue_date AS jour, f.amount_minor AS facture, 0::bigint AS encaisse,
                   0::bigint AS depense
              FROM saas_invoices f WHERE f.issue_date BETWEEN p_du AND p_au
            UNION ALL
            SELECT c.currency, (c.created_at AT TIME ZONE 'Africa/Kinshasa')::date, -c.amount_minor, 0, 0
              FROM saas_credit_notes c
             WHERE (c.created_at AT TIME ZONE 'Africa/Kinshasa')::date BETWEEN p_du AND p_au
            UNION ALL
            SELECT p.currency, p.paid_on, 0, p.amount_minor, 0
              FROM saas_payments p WHERE p.paid_on BETWEEN p_du AND p_au
            UNION ALL
            SELECT d.currency, d.spent_on, 0, 0, d.amount_minor
              FROM saas_expenses d WHERE d.spent_on BETWEEN p_du AND p_au),
        mois AS (SELECT generate_series(date_trunc('month', p_du::timestamp), p_au::timestamp,
                                        interval '1 month')::date AS debut),
        lignes AS (
            SELECT d.currency, m.debut, coalesce(sum(x.facture), 0)::bigint AS facture,
                   coalesce(sum(x.encaisse), 0)::bigint AS encaisse,
                   coalesce(sum(x.depense), 0)::bigint AS depense
              FROM (SELECT DISTINCT currency FROM mouvements) d
             CROSS JOIN mois m
              LEFT JOIN mouvements x ON x.currency = d.currency
                   AND x.jour >= m.debut AND x.jour < (m.debut + interval '1 month')::date
             GROUP BY d.currency, m.debut)
        SELECT coalesce(jsonb_agg(jsonb_build_object(
                   'currency', t.currency, 'invoiced_minor', t.facture, 'collected_minor', t.encaisse,
                   'spent_minor', t.depense, 'result_minor', t.encaisse - t.depense, 'months', t.mois,
                   'spent_by_category', (
                       SELECT coalesce(jsonb_agg(jsonb_build_object('category', k.category,
                                                                    'amount_minor', k.montant)
                                                 ORDER BY k.montant DESC, k.category), '[]'::jsonb)
                         FROM (SELECT d.category, sum(d.amount_minor)::bigint AS montant
                                 FROM saas_expenses d
                                WHERE d.currency = t.currency AND d.spent_on BETWEEN p_du AND p_au
                                GROUP BY d.category HAVING sum(d.amount_minor) <> 0) k))
                 -- Le dollar d'abord : c'est la devise des factures.
                 ORDER BY t.currency DESC), '[]'::jsonb)
          FROM (SELECT l.currency, sum(l.facture)::bigint AS facture, sum(l.encaisse)::bigint AS encaisse,
                       sum(l.depense)::bigint AS depense,
                       jsonb_agg(jsonb_build_object('month', to_char(l.debut, 'YYYY-MM'),
                           'invoiced_minor', l.facture, 'collected_minor', l.encaisse,
                           'spent_minor', l.depense, 'result_minor', l.encaisse - l.depense)
                         ORDER BY l.debut) AS mois
                  FROM lignes l GROUP BY l.currency) t));
END;
$$;

-- ---------------------------------------------------------------------------
-- 5. Factures : tri, encaissé, impression
-- ---------------------------------------------------------------------------

-- `p_tri` : `number`, `tenant`, `due_date`, `amount` ou `balance`, précédé de `-` pour
-- décroître. `collected` : ce qui est entré depuis le premier du mois, par devise reçue.
CREATE FUNCTION saas_lister_factures(
    p_acteur uuid, p_statut text, p_retard boolean, p_etablissement uuid, p_recherche text,
    p_tri text, p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.read', 'saas.billing.manage');
    RETURN (
        WITH retenues AS (
            SELECT f FROM saas_invoices f
             WHERE (p_statut IS NULL OR f.status = p_statut)
               AND (NOT coalesce(p_retard, false) OR (f.status IN ('issued', 'partially_paid')
                                                      AND f.due_date < v_jour))
               AND (p_etablissement IS NULL OR f.tenant_id = p_etablissement)
               AND (p_recherche IS NULL OR strpos(saas_sans_accents(f.number || ' ' || f.customer_name),
                                                  saas_sans_accents(p_recherche)) > 0)),
        rangees AS (
            SELECT r.f, row_number() OVER (ORDER BY
                       CASE WHEN p_tri = 'number' THEN (r.f).number END,
                       CASE WHEN p_tri = '-number' THEN (r.f).number END DESC,
                       CASE WHEN p_tri = 'tenant' THEN saas_sans_accents((r.f).customer_name) END,
                       CASE WHEN p_tri = '-tenant' THEN saas_sans_accents((r.f).customer_name) END DESC,
                       CASE WHEN p_tri = 'due_date' THEN (r.f).due_date END,
                       CASE WHEN p_tri = '-due_date' THEN (r.f).due_date END DESC,
                       CASE WHEN p_tri IN ('amount', '-amount', 'balance', '-balance')
                            THEN (r.f).currency END DESC,
                       CASE p_tri WHEN 'amount' THEN (r.f).amount_minor
                                  WHEN 'balance' THEN (r.f).balance_minor END,
                       CASE p_tri WHEN '-amount' THEN (r.f).amount_minor
                                  WHEN '-balance' THEN (r.f).balance_minor END DESC,
                       (r.f).issue_date DESC, (r.f).number DESC) AS rang
              FROM retenues r)
        SELECT jsonb_build_object(
            'items', coalesce((SELECT jsonb_agg(saas_facture_json(x.f) ORDER BY x.rang)
                                 FROM (SELECT * FROM rangees ORDER BY rang
                                        LIMIT p_limite OFFSET p_decalage) x), '[]'::jsonb),
            'total', (SELECT count(*) FROM retenues),
            'currency_totals', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                    'currency', d.currency, 'outstanding_minor', d.du, 'overdue_minor', d.retard)
                    ORDER BY d.currency), '[]'::jsonb)
                  FROM (SELECT s.currency, sum(s.balance_minor)::bigint AS du,
                               coalesce(sum(s.balance_minor) FILTER (WHERE s.due_date < v_jour), 0)::bigint AS retard
                          FROM saas_invoices s WHERE s.status IN ('issued', 'partially_paid')
                         GROUP BY s.currency) d),
            'collected', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                    'currency', e.currency, 'amount_minor', e.montant) ORDER BY e.currency DESC), '[]'::jsonb)
                  FROM (SELECT p.currency, sum(p.amount_minor)::bigint AS montant FROM saas_payments p
                         WHERE p.paid_on >= date_trunc('month', v_jour::timestamp)::date
                         GROUP BY p.currency) e)));
END;
$$;

CREATE OR REPLACE FUNCTION saas_lister_factures(
    p_acteur uuid, p_statut text, p_retard boolean, p_etablissement uuid, p_recherche text,
    p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT saas_lister_factures(p_acteur, p_statut, p_retard, p_etablissement, p_recherche, NULL,
                                p_limite, p_decalage);
$$;

-- Ce qu'il faut pour imprimer une facture, ou un reçu si `p_reglement` est donné : la pièce
-- telle qu'elle est enregistrée et l'identité de qui l'émet.
CREATE FUNCTION saas_piece_a_imprimer(f saas_invoices, p_reglement uuid)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'invoice', saas_facture_complete(f),
        'created_at', f.created_at,
        'payment', (SELECT saas_reglement_json(p) FROM saas_payments p
                     WHERE p.id = p_reglement AND p.invoice_id = f.id),
        'publisher', saas_parametres());
$$;

-- Côté plateforme. `p_type` : `invoice` ou `receipt` ; `p_id` : la facture ou le règlement.
CREATE FUNCTION saas_imprimer(p_acteur uuid, p_type text, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    f saas_invoices;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.read', 'saas.billing.manage');
    SELECT x.* INTO f FROM saas_invoices x
     WHERE x.id = CASE p_type WHEN 'invoice' THEN p_id
                              WHEN 'receipt' THEN (SELECT invoice_id FROM saas_payments WHERE id = p_id) END;
    IF NOT FOUND THEN PERFORM saas_introuvable('Ce document est introuvable.'); END IF;
    PERFORM saas_exiger_contexte(f.tenant_id);
    RETURN saas_piece_a_imprimer(f, CASE p_type WHEN 'receipt' THEN p_id END);
END;
$$;

-- Côté école : ses pièces seulement, dans le contexte de la session.
CREATE FUNCTION saas_imprimer_etablissement(p_type text, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    f saas_invoices;
BEGIN
    SELECT x.* INTO f FROM saas_invoices x
     WHERE x.tenant_id = current_setting('app.tenant_id')::uuid
       AND x.id = CASE p_type WHEN 'invoice' THEN p_id
                              WHEN 'receipt' THEN (SELECT invoice_id FROM saas_payments WHERE id = p_id) END;
    IF NOT FOUND THEN PERFORM saas_introuvable('Ce document est introuvable.'); END IF;
    RETURN saas_piece_a_imprimer(f, CASE p_type WHEN 'receipt' THEN p_id END);
END;
$$;

-- Le règlement désigne sa facture, donc l'école dont la transaction ouvre le contexte ; un
-- super-administrateur lit aussi la fiche d'une école et ses accès.
CREATE OR REPLACE FUNCTION saas_etablissement_concerne(p_acteur uuid, p_type text, p_id uuid)
RETURNS uuid
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_etablissement uuid;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage',
                        'saas.billing.read', 'saas.billing.manage', 'saas.support.access',
                        'saas.tenant.read');
    v_etablissement := CASE p_type
        WHEN 'tenant' THEN (SELECT id FROM tenants WHERE id = p_id)
        WHEN 'subscription' THEN (SELECT tenant_id FROM saas_subscriptions WHERE id = p_id)
        WHEN 'invoice' THEN (SELECT tenant_id FROM saas_invoices WHERE id = p_id)
        WHEN 'payment' THEN (SELECT tenant_id FROM saas_payments WHERE id = p_id)
        WHEN 'support' THEN (SELECT tenant_id FROM support_access_grants
                              WHERE id = p_id AND agent_user_id = p_acteur) END;
    IF v_etablissement IS NULL THEN
        PERFORM saas_introuvable(CASE p_type
            WHEN 'tenant' THEN 'Cet établissement est introuvable.'
            WHEN 'subscription' THEN 'Cet abonnement est introuvable.'
            WHEN 'invoice' THEN 'Cette facture est introuvable.'
            WHEN 'payment' THEN 'Ce reçu est introuvable.'
            ELSE 'Cet accès support est introuvable.' END);
    END IF;
    RETURN v_etablissement;
END;
$$;

-- ---------------------------------------------------------------------------
-- 6. Messages aux écoles (FR-SAAS-010)
-- ---------------------------------------------------------------------------

CREATE TABLE saas_messages (
    id              uuid        PRIMARY KEY,
    title           text        NOT NULL,
    body            text        NOT NULL,
    -- Vrai : toutes les écoles joignables au moment de l'envoi.
    to_all          boolean     NOT NULL,
    idempotency_key text        NOT NULL,
    sent_by         uuid        NOT NULL REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT saas_messages_key_unique UNIQUE (idempotency_key),
    CONSTRAINT saas_messages_title_check CHECK (char_length(btrim(title)) BETWEEN 3 AND 120),
    CONSTRAINT saas_messages_body_check CHECK (char_length(btrim(body)) BETWEEN 5 AND 1000)
);
CREATE INDEX saas_messages_recents_idx ON saas_messages (created_at DESC);

-- Une ligne par école visée. `recipients` se remplit dans la transaction qui dépose le
-- message chez elle : un envoi interrompu reprend où il s'est arrêté, sans doublon.
CREATE TABLE saas_message_schools (
    message_id uuid    NOT NULL REFERENCES saas_messages (id),
    tenant_id  uuid    NOT NULL REFERENCES tenants (id),
    recipients integer,
    PRIMARY KEY (message_id, tenant_id),
    CONSTRAINT saas_message_schools_recipients_check CHECK (recipients IS NULL OR recipients >= 0)
);

CREATE FUNCTION saas_message_json(m saas_messages)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', m.id, 'title', m.title, 'body', m.body, 'to_all', m.to_all,
        'sent_by', (SELECT u.email FROM users u WHERE u.id = m.sent_by), 'created_at', m.created_at,
        'school_count', count(e.tenant_id),
        'recipient_count', coalesce(sum(e.recipients), 0),
        -- Visées mais pas encore atteintes, et atteintes sans personne à prévenir.
        'pending_count', count(e.tenant_id) FILTER (WHERE e.recipients IS NULL),
        'without_recipient', count(e.tenant_id) FILTER (WHERE e.recipients = 0),
        'schools', CASE WHEN m.to_all THEN '[]'::jsonb
                        ELSE coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'name', t.name)
                                                ORDER BY t.name), '[]'::jsonb) END)
      FROM saas_message_schools e JOIN tenants t ON t.id = e.tenant_id
     WHERE e.message_id = m.id;
$$;

-- Un message et les écoles qu'il doit encore atteindre.
CREATE FUNCTION saas_message_a_remettre(m saas_messages)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object('id', m.id, 'title', m.title, 'body', m.body, 'pending', (
        SELECT coalesce(jsonb_agg(e.tenant_id ORDER BY e.tenant_id), '[]'::jsonb)
          FROM saas_message_schools e WHERE e.message_id = m.id AND e.recipients IS NULL));
$$;

-- Ce qui reste à faire d'un envoi interrompu.
CREATE FUNCTION saas_reprendre_message(p_acteur uuid, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    m saas_messages;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.settings.manage');
    SELECT * INTO m FROM saas_messages WHERE id = p_id;
    IF NOT FOUND THEN PERFORM saas_introuvable('Ce message est introuvable.'); END IF;
    RETURN saas_message_a_remettre(m);
END;
$$;

-- Garde le message et les écoles visées (`p_etablissements` nul : toutes). Rend celles qui
-- restent à atteindre : aucune si le même envoi est rejoué après avoir abouti.
CREATE FUNCTION saas_preparer_message(
    p_acteur uuid, p_titre text, p_corps text, p_etablissements uuid[], p_cle text
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    m saas_messages;
    v_replique boolean := false;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.settings.manage');
    PERFORM pg_advisory_xact_lock(hashtextextended('saas_messages:' || p_cle, 0));
    SELECT * INTO m FROM saas_messages WHERE idempotency_key = p_cle;
    IF FOUND THEN
        v_replique := true;
        -- D'autres écoles, c'est un autre message : elles passeraient sinon pour prévenues.
        IF (m.title, m.body, m.to_all, m.sent_by)
               <> (p_titre, p_corps, p_etablissements IS NULL, p_acteur)
           OR (p_etablissements IS NOT NULL
               AND ARRAY(SELECT DISTINCT v.id FROM unnest(p_etablissements) v (id) ORDER BY v.id)
                   <> ARRAY(SELECT e.tenant_id FROM saas_message_schools e
                             WHERE e.message_id = m.id ORDER BY e.tenant_id)) THEN
            PERFORM saas_refuser('SA409', 'IDEMPOTENCY_KEY_REUSED',
                'Cette clé d''idempotence a déjà servi à une autre opération.');
        END IF;
    ELSE
        INSERT INTO saas_messages (id, title, body, to_all, idempotency_key, sent_by)
        VALUES (gen_random_uuid(), p_titre, p_corps, p_etablissements IS NULL, p_cle, p_acteur)
        RETURNING * INTO m;
        -- Une école suspendue reçoit le message par e-mail ; une école pas encore ouverte
        -- ou archivée n'a personne à prévenir.
        INSERT INTO saas_message_schools (message_id, tenant_id)
        SELECT m.id, t.id FROM tenants t
         WHERE t.status IN ('active', 'past_due', 'suspended') AND saas_est_une_ecole(t.code)
           AND (p_etablissements IS NULL OR t.id = ANY (p_etablissements));
        IF NOT FOUND THEN
            PERFORM saas_refuser('SA422', 'NO_SCHOOL_TO_NOTIFY', 'Aucune école ouverte ne peut recevoir ce message.');
        END IF;
        IF p_etablissements IS NOT NULL AND EXISTS (
            SELECT 1 FROM unnest(p_etablissements) v (id)
             WHERE NOT EXISTS (SELECT 1 FROM saas_message_schools e
                                WHERE e.message_id = m.id AND e.tenant_id = v.id)) THEN
            PERFORM saas_refuser('SA422', 'SCHOOL_NOT_REACHABLE',
                'Une des écoles choisies n''est pas ouverte : personne ne lirait ce message.');
        END IF;
    END IF;
    RETURN saas_message_a_remettre(m) || jsonb_build_object('replayed', v_replique);
END;
$$;

-- Dans la transaction qui dépose le message chez l'école. `false` : un autre envoi l'a déjà
-- fait, il ne faut rien déposer.
CREATE FUNCTION saas_message_remis(p_acteur uuid, p_message uuid, p_destinataires integer)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.settings.manage');
    UPDATE saas_message_schools SET recipients = p_destinataires
     WHERE message_id = p_message AND recipients IS NULL
       AND tenant_id = current_setting('app.tenant_id')::uuid;
    RETURN FOUND;
END;
$$;

CREATE FUNCTION saas_lister_messages(p_acteur uuid, p_id uuid, p_limite bigint, p_decalage bigint)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.settings.manage');
    RETURN jsonb_build_object(
        'items', coalesce((SELECT jsonb_agg(saas_message_json(m) ORDER BY m.created_at DESC, m.id)
                             FROM (SELECT * FROM saas_messages x WHERE p_id IS NULL OR x.id = p_id
                                    ORDER BY x.created_at DESC, x.id
                                    LIMIT p_limite OFFSET p_decalage) m), '[]'::jsonb),
        'total', (SELECT count(*) FROM saas_messages x WHERE p_id IS NULL OR x.id = p_id));
END;
$$;

-- ---------------------------------------------------------------------------
-- 7. Vue d'ensemble (FR-SAAS-008 et 012)
-- ---------------------------------------------------------------------------

-- Des totaux. Une école n'y est nommée que par ce que la plateforme gère déjà : son nom et
-- son abonnement.
CREATE FUNCTION saas_vue_d_ensemble(p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.stats.read');
    RETURN jsonb_build_object(
        'schools', (
            SELECT jsonb_build_object(
                'total', count(*),
                'active', count(*) FILTER (WHERE t.status IN ('active', 'past_due')),
                'configuration', count(*) FILTER (WHERE t.status IN ('configuration', 'pending')),
                'suspended', count(*) FILTER (WHERE t.status = 'suspended'),
                'archived', count(*) FILTER (WHERE t.status = 'archived'))
              FROM tenants t WHERE saas_est_une_ecole(t.code)),
        -- Inscriptions actives de l'année en cours, dans les écoles ouvertes.
        'active_students', (
            SELECT count(*) FROM enrollments e
              JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
              JOIN tenants t ON t.id = e.tenant_id
             WHERE e.status = 'active' AND y.status = 'active' AND t.status IN ('active', 'past_due')
               AND saas_est_une_ecole(t.code)),
        -- Une personne qui travaille dans deux écoles compte une fois.
        'accounts', (
            SELECT jsonb_build_object(
                'active', count(*),
                'seen_30_days', count(*) FILTER (WHERE u.last_login_at >= now() - interval '30 days'))
              FROM users u
             WHERE u.status = 'active' AND EXISTS (
                SELECT 1 FROM tenant_memberships m JOIN tenants t ON t.id = m.tenant_id
                 WHERE m.user_id = u.id AND m.status = 'active' AND t.status IN ('active', 'past_due')
                   AND saas_est_une_ecole(t.code))),
        'subscriptions', (
            SELECT jsonb_build_object(
                'trial', count(*) FILTER (WHERE a.status = 'trial'),
                'active', count(*) FILTER (WHERE a.status = 'active'),
                'past_due', count(*) FILTER (WHERE a.status = 'past_due'),
                'suspended', count(*) FILTER (WHERE a.status = 'suspended'),
                'without', (SELECT count(*) FROM tenants t
                             WHERE t.status <> 'archived' AND saas_est_une_ecole(t.code)
                               AND NOT EXISTS (SELECT 1 FROM saas_subscriptions x
                                     WHERE x.tenant_id = t.id AND x.status NOT IN ('cancelled', 'expired'))))
              FROM saas_subscriptions a),
        'due_30_days', (
            SELECT jsonb_build_object(
                'total', count(*),
                'items', coalesce(jsonb_agg(d.ligne ORDER BY d.fin, d.nom) FILTER (WHERE d.rang <= 8),
                                  '[]'::jsonb))
              FROM (SELECT e.fin, t.name AS nom,
                           row_number() OVER (ORDER BY e.fin, t.name, a.id) AS rang,
                           jsonb_build_object(
                               'subscription_id', a.id,
                               'tenant', jsonb_build_object('id', t.id, 'name', t.name),
                               'plan', p.name, 'status', a.status, 'due_on', e.fin,
                               'days_left', e.fin - v_jour,
                               -- L'accès se ferme si personne ne fait rien.
                               'closes', a.status IN ('trial', 'past_due') OR NOT a.auto_renew
                                         OR a.cancellation_requested_at IS NOT NULL) AS ligne
                      FROM saas_subscriptions a
                      JOIN tenants t ON t.id = a.tenant_id
                      JOIN saas_plans p ON p.id = a.plan_id
                     -- En retard de paiement, l'accès se ferme à la fin du délai de grâce, même
                     -- quand la période se renouvelle ou court encore des mois.
                     CROSS JOIN LATERAL (SELECT CASE
                         WHEN a.status <> 'past_due' THEN a.current_period_end
                         WHEN a.auto_renew AND a.cancellation_requested_at IS NULL THEN a.grace_until
                         ELSE least(a.current_period_end, a.grace_until) END AS fin) e
                     WHERE a.status IN ('trial', 'active', 'past_due') AND e.fin <= v_jour + 30) d),
        'receivables', (
            SELECT coalesce(jsonb_agg(jsonb_build_object(
                       'currency', d.currency, 'outstanding_minor', d.du, 'overdue_minor', d.retard,
                       'overdue_count', d.nombre) ORDER BY d.currency DESC), '[]'::jsonb)
              FROM (SELECT f.currency, sum(f.balance_minor)::bigint AS du,
                           coalesce(sum(f.balance_minor) FILTER (WHERE f.due_date < v_jour), 0)::bigint AS retard,
                           count(*) FILTER (WHERE f.due_date < v_jour) AS nombre
                      FROM saas_invoices f WHERE f.status IN ('issued', 'partially_paid')
                     GROUP BY f.currency) d),
        'recent_schools', (
            SELECT coalesce(jsonb_agg(jsonb_build_object('id', r.id, 'name', r.name, 'status', r.status,
                                                         'created_at', r.created_at)
                                      ORDER BY r.created_at DESC, r.id), '[]'::jsonb)
              FROM (SELECT * FROM tenants t WHERE saas_est_une_ecole(t.code)
                     ORDER BY t.created_at DESC, t.id LIMIT 5) r),
        -- Travaux de fond abandonnés (e-mails, analyses, exports) et silence du programme qui
        -- les exécute : ce qu'un exploitant doit savoir avant qu'une école ne l'appelle. Les
        -- abandons restent dans la file : au-delà de sept jours, ils ne sont plus un incident.
        'incidents', jsonb_build_object(
            'abandoned_tasks', (SELECT count(*) FROM outbox_events o
                                 WHERE o.status = 'dead' AND o.available_at > now() - interval '7 days'),
            'worker_silent_seconds', (SELECT extract(epoch FROM now() - h.beat_at)::bigint
                                        FROM worker_heartbeat h),
            'last_message', (SELECT jsonb_build_object('id', m.id, 'title', m.title,
                                                       'created_at', m.created_at)
                               FROM saas_messages m ORDER BY m.created_at DESC, m.id LIMIT 1)));
END;
$$;

-- ---------------------------------------------------------------------------
-- 8. Fiche d'une école (UX-PLT-04)
-- ---------------------------------------------------------------------------

-- Ce que la plateforme gère, au même endroit : identité, responsables, effectif, abonnement,
-- factures et suite des états. Aucune donnée d'élève, de note ni de caisse.
CREATE FUNCTION saas_fiche_etablissement(p_acteur uuid, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    t tenants;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.tenant.read');
    PERFORM saas_exiger_contexte(p_id);
    SELECT * INTO t FROM tenants x WHERE x.id = p_id AND saas_est_une_ecole(x.code);
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet établissement est introuvable.'); END IF;
    RETURN jsonb_build_object(
        'id', t.id, 'code', t.code, 'name', t.name, 'status', t.status,
        'establishment_type', t.establishment_type, 'country', t.country, 'domain', t.domain,
        'activated_at', t.activated_at, 'suspended_at', t.suspended_at, 'archived_at', t.archived_at,
        'created_at', t.created_at, 'updated_at', t.updated_at,
        'student_count', saas_compter_eleves(t.id),
        'account_count', (SELECT count(*) FROM tenant_memberships m
                           WHERE m.tenant_id = t.id AND m.status = 'active'),
        'first_invitation', (
            SELECT jsonb_build_object('status', i.statut, 'email', i.email, 'expires_at', i.expire_le,
                                      'owner_active', i.owned)
              FROM iam_premieres_invitations(p_acteur, ARRAY[t.id]) i),
        'owners', (SELECT coalesce(jsonb_agg(u.email ORDER BY m.joined_at, u.email), '[]'::jsonb)
                     FROM tenant_memberships m JOIN users u ON u.id = m.user_id
                    WHERE m.tenant_id = t.id AND m.is_owner AND m.status = 'active'),
        -- La personne qui a déposé la demande, tant que celle-ci n'est pas effacée (0065).
        'application_contact', (
            SELECT jsonb_build_object('name', d.contact_name, 'role', d.contact_role,
                                      'email', d.contact_email, 'phone', d.contact_phone,
                                      'city', d.city, 'province', d.province)
              FROM school_applications d WHERE d.tenant_id = t.id
             ORDER BY d.created_at DESC LIMIT 1)
    ) || jsonb_build_object(
        'subscription', (
            SELECT saas_abonnement_json(a) FROM saas_subscriptions a WHERE a.tenant_id = t.id
             ORDER BY (a.status IN ('cancelled', 'expired')), a.created_at DESC LIMIT 1),
        'invoices', CASE WHEN saas_peut(p_acteur, 'saas.billing.read') THEN (
            SELECT jsonb_build_object(
                'total', count(*),
                'items', coalesce(jsonb_agg(saas_facture_json(f.f) ORDER BY f.rang) FILTER (WHERE f.rang <= 5),
                                  '[]'::jsonb))
              FROM (SELECT x AS f, row_number() OVER (ORDER BY x.issue_date DESC, x.number DESC) AS rang
                      FROM saas_invoices x WHERE x.tenant_id = t.id) f) END,
        -- Écrit par la plateforme et par les échéances dans le journal de l'école ; seules
        -- ces actions y sont lues.
        'history', (
            SELECT coalesce(jsonb_agg(jsonb_build_object(
                       'id', e.id, 'action', e.action,
                       'reason', coalesce(e.metadata ->> 'reason', e.after_data ->> 'reason'),
                       'cause', e.after_data ->> 'cause',
                       'actor', u.email,
                       -- Une échéance reste automatique quand une personne a lancé le traitement.
                       'automatic', coalesce((e.after_data ->> 'automatic')::boolean,
                                             e.actor_user_id IS NULL),
                       'created_at', e.created_at)
                     ORDER BY e.created_at DESC, e.id DESC), '[]'::jsonb)
              FROM audit_events e LEFT JOIN users u ON u.id = e.actor_user_id
             WHERE e.tenant_id = t.id AND e.action IN (
                'tenant.application_accepted', 'tenant.provisioned', 'tenant.activated',
                'tenant.suspended', 'tenant.reactivated', 'tenant.archived')));
END;
$$;

-- ---------------------------------------------------------------------------
-- 9. Comptes de la plateforme (FR-SAAS-011)
-- ---------------------------------------------------------------------------

CREATE FUNCTION saas_compte_json(p_compte uuid, p_acteur uuid)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'user_id', u.id, 'email', u.email, 'status', u.status,
        'mfa_enabled', u.mfa_enabled,
        'last_login_at', u.last_login_at, 'mine', u.id = p_acteur,
        'roles', (SELECT coalesce(jsonb_agg(jsonb_build_object('code', g.role_code,
                                                               'granted_at', g.granted_at,
                                                               'granted_by', d.email)
                                            ORDER BY g.role_code), '[]'::jsonb)
                    FROM global_role_assignments g LEFT JOIN users d ON d.id = g.granted_by
                   WHERE g.user_id = u.id))
      FROM users u WHERE u.id = p_compte;
$$;

CREATE FUNCTION saas_lister_comptes(p_acteur uuid, p_limite bigint, p_decalage bigint)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.admin.manage');
    RETURN jsonb_build_object(
        'items', coalesce((
            SELECT jsonb_agg(saas_compte_json(c.id, p_acteur) ORDER BY c.email)
              FROM (SELECT u.id, u.email FROM users u
                     WHERE EXISTS (SELECT 1 FROM global_role_assignments g WHERE g.user_id = u.id)
                     ORDER BY u.email LIMIT p_limite OFFSET p_decalage) c), '[]'::jsonb),
        'total', (SELECT count(DISTINCT user_id) FROM global_role_assignments));
END;
$$;

-- Les écritures sur ces rôles passent une par une : sans cela, deux administrateurs qui se
-- retirent l'un l'autre au même instant laisseraient la plateforme sans personne. La
-- permission se vérifie après l'attente.
CREATE FUNCTION saas_verrouiller_comptes(p_acteur uuid)
RETURNS void
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('saas_comptes', 0));
    PERFORM saas_exiger(p_acteur, 'saas.admin.manage');
END;
$$;

-- Espace technique qui accueille ces comptes, créé par `compte-plateforme` ; nul avant. Ce
-- que la plateforme fait pour elle-même s'y audite : le journal d'une école ne porte pas
-- les dépenses de l'éditeur, même quand la session de l'agent passe par elle.
CREATE FUNCTION saas_espace_plateforme()
RETURNS uuid
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT id FROM tenants WHERE NOT saas_est_une_ecole(code) AND status = 'active';
$$;

CREATE FUNCTION saas_exiger_espace()
RETURNS uuid
LANGUAGE plpgsql STABLE SET search_path = public, pg_temp AS $$
DECLARE
    v_espace uuid := saas_espace_plateforme();
BEGIN
    IF v_espace IS NULL THEN
        PERFORM saas_refuser('SA409', 'PLATFORM_SPACE_MISSING',
            'L''espace de la plateforme n''existe pas encore : l''exploitation doit le créer.');
    END IF;
    PERFORM saas_exiger_contexte(v_espace);
    RETURN v_espace;
END;
$$;

-- Donne un rôle. Un compte inconnu est créé avec un mot de passe que personne ne connaît
-- (`p_mot_de_passe` : son hachage) ; la personne choisit le sien par le lien reçu. Les
-- sessions déjà ouvertes se ferment : elles ont pu l'être sans second facteur, et ces
-- rôles l'exigent (FR-AUTH-006).
CREATE FUNCTION saas_donner_role(p_acteur uuid, p_adresse text, p_role text, p_mot_de_passe text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_espace uuid;
    v_compte users;
    v_cree   boolean := false;
BEGIN
    PERFORM saas_verrouiller_comptes(p_acteur);
    v_espace := saas_exiger_espace();
    SELECT * INTO v_compte FROM users WHERE lower(email) = lower(p_adresse) FOR UPDATE;
    IF NOT FOUND THEN
        INSERT INTO users (id, email, password_hash, status)
        VALUES (gen_random_uuid(), p_adresse, p_mot_de_passe, 'active')
        RETURNING * INTO v_compte;
        v_cree := true;
    END IF;
    IF v_compte.id = p_acteur THEN
        PERFORM saas_refuser('SA409', 'OWN_ACCOUNT',
            'Vous ne pouvez pas changer vos propres rôles. Demandez à un autre administrateur.');
    END IF;
    IF v_compte.status = 'invited' THEN
        -- Invité par une école, jamais venu : le lien envoyé prouvera son adresse.
        UPDATE users SET status = 'active', updated_at = now() WHERE id = v_compte.id;
        v_cree := true;
    ELSIF v_compte.status <> 'active' THEN
        PERFORM saas_refuser('SA409', 'ACCOUNT_DISABLED', 'Ce compte est désactivé ou verrouillé.');
    END IF;
    INSERT INTO global_role_assignments (user_id, role_code, granted_by)
    VALUES (v_compte.id, p_role, p_acteur)
    ON CONFLICT DO NOTHING;
    IF NOT FOUND THEN
        PERFORM saas_refuser('SA409', 'ROLE_ALREADY_GRANTED', 'Cette personne a déjà ce rôle.');
    END IF;
    INSERT INTO tenant_memberships (id, tenant_id, user_id, status, joined_at)
    VALUES (gen_random_uuid(), v_espace, v_compte.id, 'active', now())
    ON CONFLICT (tenant_id, user_id) DO UPDATE SET status = 'active', updated_at = now();
    UPDATE sessions
       SET status = 'revoked', revoked_at = now(), revoked_reason = 'platform_access_granted',
           version = version + 1
     WHERE user_id = v_compte.id AND status = 'active';
    RETURN saas_compte_json(v_compte.id, p_acteur)
           || jsonb_build_object('created', v_cree);
END;
$$;

-- Retire un rôle. Sans plus aucun rôle, la personne quitte l'espace de la plateforme et ses
-- sessions se ferment ; son compte reste, il peut servir dans une école.
CREATE FUNCTION saas_retirer_role(p_acteur uuid, p_compte uuid, p_role text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_espace uuid;
BEGIN
    PERFORM saas_verrouiller_comptes(p_acteur);
    v_espace := saas_exiger_espace();
    IF p_compte = p_acteur THEN
        PERFORM saas_refuser('SA409', 'OWN_ACCOUNT',
            'Vous ne pouvez pas changer vos propres rôles. Demandez à un autre administrateur.');
    END IF;
    IF NOT EXISTS (SELECT 1 FROM global_role_assignments WHERE user_id = p_compte AND role_code = p_role) THEN
        PERFORM saas_introuvable('Cette personne n''a pas ce rôle.');
    END IF;
    IF p_role = 'SUPER_ADMIN' AND NOT EXISTS (
        SELECT 1 FROM global_role_assignments g JOIN users u ON u.id = g.user_id AND u.status = 'active'
         WHERE g.role_code = 'SUPER_ADMIN' AND g.user_id <> p_compte) THEN
        PERFORM saas_refuser('SA409', 'LAST_SUPER_ADMIN',
            'C''est le dernier super-administrateur : donnez d''abord ce rôle à une autre personne.');
    END IF;
    DELETE FROM global_role_assignments WHERE user_id = p_compte AND role_code = p_role;
    IF NOT EXISTS (SELECT 1 FROM global_role_assignments WHERE user_id = p_compte) THEN
        UPDATE tenant_memberships SET status = 'revoked', updated_at = now()
         WHERE tenant_id = v_espace AND user_id = p_compte;
        UPDATE sessions
           SET status = 'revoked', revoked_at = now(), revoked_reason = 'platform_access_revoked',
               version = version + 1
         WHERE user_id = p_compte AND status = 'active';
    END IF;
    RETURN saas_compte_json(p_compte, p_acteur);
END;
$$;

-- ---------------------------------------------------------------------------
-- 10. Journal de la plateforme (FR-AUD-005)
-- ---------------------------------------------------------------------------

-- Chaque acte de la plateforme s'écrit au journal de l'école qu'il concerne, ou de son
-- propre espace. La condition ci-dessous les reconnaît ; elle ne laisse passer aucune
-- action d'une école sur elle-même, sauf sa réponse à une demande du support, que la
-- plateforme voit déjà. L'index et `saas_journal` l'écrivent à l'identique : dans une
-- fonction, elle serait exécutée par `app_rw` à chaque écriture du journal.
CREATE INDEX audit_events_plateforme_idx ON audit_events (created_at DESC, id DESC)
    WHERE split_part(action, '.', 1) IN ('subscription', 'saas_invoice', 'saas_rate', 'saas_expense',
                                         'saas_report', 'saas_settings', 'saas_message', 'support')
       OR action IN (
            'tenant.provisioned', 'tenant.activated', 'tenant.suspended', 'tenant.reactivated',
            'tenant.archived', 'tenant.application_accepted', 'tenant.application_refused',
            'tenant.application_held', 'iam.platform_access_granted', 'iam.platform_access_revoked',
            'iam.mfa_replacement_authorized')
       OR (action = 'iam.invitation_created' AND metadata ->> 'is_initial_admin' = 'true');

-- Mêmes filtres que le journal d'une école, plus l'école concernée. Les bornes de dates
-- sont des jours UTC, comme en 0017.
CREATE FUNCTION saas_journal(
    p_acteur uuid, p_action text, p_auteur uuid, p_type text, p_ressource uuid, p_cible uuid,
    p_etablissement uuid, p_du date, p_au date, p_resultat text, p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.admin.manage');
    RETURN (
        WITH retenus AS NOT MATERIALIZED (
            SELECT e.* FROM audit_events e
             WHERE (split_part(e.action, '.', 1) IN ('subscription', 'saas_invoice', 'saas_rate',
                        'saas_expense', 'saas_report', 'saas_settings', 'saas_message', 'support')
                    OR e.action IN (
                        'tenant.provisioned', 'tenant.activated', 'tenant.suspended',
                        'tenant.reactivated', 'tenant.archived', 'tenant.application_accepted',
                        'tenant.application_refused', 'tenant.application_held',
                        'iam.platform_access_granted', 'iam.platform_access_revoked',
                        'iam.mfa_replacement_authorized')
                    OR (e.action = 'iam.invitation_created'
                        AND e.metadata ->> 'is_initial_admin' = 'true'))
               AND (p_action IS NULL OR e.action = p_action)
               AND (p_auteur IS NULL OR e.actor_user_id = p_auteur)
               AND (p_type IS NULL OR e.resource_type = p_type)
               AND (p_ressource IS NULL OR e.resource_id = p_ressource)
               AND (p_cible IS NULL OR e.metadata ->> 'user_id' = p_cible::text
                    OR (e.resource_type = 'user' AND e.resource_id = p_cible))
               AND (p_etablissement IS NULL OR e.tenant_id = p_etablissement)
               AND (p_du IS NULL OR e.created_at >= p_du::timestamp AT TIME ZONE 'UTC')
               AND (p_au IS NULL OR e.created_at < (p_au + 1)::timestamp AT TIME ZONE 'UTC')
               AND (p_resultat IS NULL OR p_resultat = CASE
                        WHEN e.action LIKE '%\_refused' THEN 'refused'
                        WHEN e.action LIKE '%\_failed' THEN 'failure' ELSE 'success' END))
        SELECT jsonb_build_object(
            'items', coalesce((
                SELECT jsonb_agg(jsonb_build_object(
                           'id', r.id,
                           'created_at', to_char(r.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
                           'actor_user_id', r.actor_user_id, 'actor_email', u.email, 'action', r.action,
                           'result', CASE WHEN r.action LIKE '%\_refused' THEN 'refused'
                                          WHEN r.action LIKE '%\_failed' THEN 'failure' ELSE 'success' END,
                           'resource_type', r.resource_type, 'resource_id', r.resource_id,
                           'request_id', r.request_id, 'ip_address', host(r.ip_address), 'device', r.device,
                           'before_data', r.before_data, 'after_data', r.after_data, 'metadata', r.metadata,
                           -- Nul pour ce qui ne concerne aucune école.
                           'tenant', CASE WHEN saas_est_une_ecole(t.code)
                                          THEN jsonb_build_object('id', t.id, 'name', t.name) END)
                         ORDER BY r.created_at DESC, r.id DESC)
                  FROM (SELECT * FROM retenus ORDER BY created_at DESC, id DESC
                         LIMIT p_limite OFFSET p_decalage) r
                  JOIN tenants t ON t.id = r.tenant_id
                  LEFT JOIN users u ON u.id = r.actor_user_id), '[]'::jsonb),
            'total', (SELECT count(*) FROM retenus)));
END;
$$;

-- ---------------------------------------------------------------------------
-- 11. Privilèges
-- ---------------------------------------------------------------------------

DO $$
DECLARE
    v_table    text;
    v_fonction regprocedure;
BEGIN
    FOREACH v_table IN ARRAY ARRAY[
        'saas_settings', 'saas_expenses', 'saas_messages', 'saas_message_schools'] LOOP
        EXECUTE format('REVOKE ALL ON TABLE %I FROM PUBLIC, app_rw', v_table);
    END LOOP;
    FOR v_fonction IN
        SELECT p.oid::regprocedure FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public' AND p.proname IN (
            'saas_peut', 'saas_est_une_ecole', 'saas_lister_abonnements', 'saas_ferme_a_l_echeance',
            'saas_parametres', 'saas_enregistrer_parametres', 'saas_depense_json', 'saas_lister_depenses',
            'saas_enregistrer_depense', 'saas_annuler_depense', 'saas_resultat', 'saas_lister_factures',
            'saas_piece_a_imprimer', 'saas_imprimer', 'saas_imprimer_etablissement', 'saas_message_json',
            'saas_message_a_remettre', 'saas_reprendre_message', 'saas_preparer_message',
            'saas_message_remis', 'saas_lister_messages', 'saas_vue_d_ensemble',
            'saas_fiche_etablissement', 'saas_compte_json', 'saas_lister_comptes',
            'saas_verrouiller_comptes', 'saas_espace_plateforme', 'saas_exiger_espace',
            'saas_donner_role', 'saas_retirer_role', 'saas_journal') LOOP
        EXECUTE format('REVOKE ALL ON FUNCTION %s FROM PUBLIC, app_rw', v_fonction);
    END LOOP;
    -- Seules ces fonctions sont appelables ; toutes sont SECURITY DEFINER.
    FOR v_fonction IN
        SELECT p.oid::regprocedure FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public' AND p.proname IN (
            'saas_lister_abonnements', 'saas_ferme_a_l_echeance', 'saas_parametres',
            'saas_enregistrer_parametres', 'saas_lister_depenses', 'saas_enregistrer_depense',
            'saas_annuler_depense', 'saas_resultat', 'saas_lister_factures', 'saas_imprimer',
            'saas_imprimer_etablissement', 'saas_reprendre_message', 'saas_preparer_message',
            'saas_message_remis',
            'saas_lister_messages', 'saas_vue_d_ensemble', 'saas_fiche_etablissement',
            'saas_lister_comptes', 'saas_espace_plateforme', 'saas_donner_role', 'saas_retirer_role',
            'saas_journal') LOOP
        EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO app_rw', v_fonction);
    END LOOP;
END;
$$;
