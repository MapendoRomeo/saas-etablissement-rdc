-- Migration 0029 (E-05, US-05-03 à US-05-06) : offres et modules, abonnements,
-- facturation de la plateforme et accès support.
--
-- Ces données appartiennent à la plateforme, pas à un établissement. Comme en
-- 0018 et 0019, `app_rw` n'a aucun privilège direct sur les tables : il passe
-- par des fonctions SECURITY DEFINER qui revérifient en base la permission
-- globale `saas.*` de l'acteur. Un établissement ne lit que son abonnement, ses
-- factures et ses accès support, dans son contexte `app.tenant_id`.
--
-- Une règle métier refusée lève une exception de classe `SA` que l'API traduit :
-- SA403, SA404, SA409, SA422 ; le code stable est porté par CONSTRAINT.
--
-- Aucune offre ni aucun prix n'est créé ici : l'administrateur de la plateforme
-- les saisit. Seul le catalogue des modules, qui décrit le logiciel, est fourni.

-- ---------------------------------------------------------------------------
-- 1. Offres et modules
-- ---------------------------------------------------------------------------

-- `core` : toujours inclus, car les autres modules en dépendent.
CREATE TABLE saas_modules (
    code        text    PRIMARY KEY,
    name        text    NOT NULL,
    description text    NOT NULL,
    core        boolean NOT NULL DEFAULT false,
    position    integer NOT NULL UNIQUE,
    CONSTRAINT saas_modules_code_check CHECK (code ~ '^[a-z][a-z_]{1,31}$')
);

INSERT INTO saas_modules (code, name, description, core, position) VALUES
    ('school', 'Établissement', 'Identité, années scolaires, structure, utilisateurs et rôles.', true, 1),
    ('people', 'Élèves et inscriptions', 'Élèves, tuteurs et inscriptions.', true, 2),
    ('staff', 'Personnel', 'Employés, contrats, enseignants et affectations.', true, 3),
    ('timetable', 'Emploi du temps', 'Salles, créneaux et emplois du temps.', false, 4),
    ('attendance', 'Présences', 'Appel, retards et justificatifs.', false, 5),
    ('assessment', 'Notes et bulletins', 'Évaluations, résultats et bulletins.', false, 6),
    ('finance', 'Finances', 'Frais, factures, caisse et dépenses.', false, 7),
    ('payroll', 'Paie', 'Rubriques, cycles de paie et fiches de paie.', false, 8),
    ('family', 'Espace famille', 'Consultation par les parents et les élèves.', false, 9),
    ('documents', 'Documents', 'Dépôt et consultation de fichiers.', false, 10),
    ('reporting', 'Rapports', 'Tableaux de bord et exports.', false, 11);

CREATE TABLE saas_plans (
    id                 uuid        PRIMARY KEY,
    code               text        NOT NULL,
    name               text        NOT NULL,
    description        text,
    billing_interval   text        NOT NULL,
    price_minor        bigint      NOT NULL,
    currency           text        NOT NULL,
    max_students       integer,
    trial_days         integer     NOT NULL,
    payment_terms_days integer     NOT NULL,
    grace_days         integer     NOT NULL,
    reminder_days      integer     NOT NULL,
    active             boolean     NOT NULL DEFAULT true,
    created_by         uuid        NOT NULL REFERENCES users (id),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    version            bigint      NOT NULL DEFAULT 1,
    CONSTRAINT saas_plans_code_unique UNIQUE (code),
    CONSTRAINT saas_plans_code_check CHECK (code ~ '^[A-Z0-9][A-Z0-9_-]{1,31}$'),
    CONSTRAINT saas_plans_name_check CHECK (char_length(btrim(name)) BETWEEN 2 AND 100),
    CONSTRAINT saas_plans_interval_check CHECK (billing_interval IN ('monthly', 'quarterly', 'yearly')),
    CONSTRAINT saas_plans_price_check CHECK (price_minor >= 0),
    CONSTRAINT saas_plans_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT saas_plans_students_check CHECK (max_students IS NULL OR max_students > 0),
    CONSTRAINT saas_plans_days_check CHECK (
        trial_days BETWEEN 0 AND 365 AND payment_terms_days BETWEEN 0 AND 180
        AND grace_days BETWEEN 0 AND 180 AND reminder_days BETWEEN 0 AND 90)
);

CREATE TABLE saas_plan_modules (
    plan_id     uuid NOT NULL REFERENCES saas_plans (id) ON DELETE CASCADE,
    module_code text NOT NULL REFERENCES saas_modules (code),
    PRIMARY KEY (plan_id, module_code)
);

-- ---------------------------------------------------------------------------
-- 2. Abonnements
-- ---------------------------------------------------------------------------

-- Les conditions de l'offre sont copiées à la souscription : modifier une offre
-- ne change aucun abonnement en cours (BR-SBS-03).
-- `anchor_date` et `period_index` évitent la dérive des fins de mois : chaque
-- période se calcule depuis l'ancre, jamais depuis la période précédente.
CREATE TABLE saas_subscriptions (
    id                        uuid        PRIMARY KEY,
    tenant_id                 uuid        NOT NULL REFERENCES tenants (id),
    plan_id                   uuid        NOT NULL REFERENCES saas_plans (id),
    status                    text        NOT NULL,
    billing_interval          text        NOT NULL,
    price_minor               bigint      NOT NULL,
    currency                  text        NOT NULL,
    max_students              integer,
    payment_terms_days        integer     NOT NULL,
    grace_days                integer     NOT NULL,
    reminder_days             integer     NOT NULL,
    start_date                date        NOT NULL,
    trial_end                 date,
    anchor_date               date        NOT NULL,
    period_index              integer     NOT NULL DEFAULT 0,
    current_period_start      date        NOT NULL,
    current_period_end        date        NOT NULL,
    auto_renew                boolean     NOT NULL,
    grace_until               date,
    suspension_cause          text,
    -- Copie de `tenants.suspended_at` quand la suspension de l'établissement
    -- vient de cet abonnement : lui seul peut alors la lever.
    tenant_suspended_at       timestamptz,
    cancellation_requested_at timestamptz,
    cancellation_reason       text,
    ended_at                  timestamptz,
    student_count             integer,
    student_count_at          timestamptz,
    reminded_for              date,
    processed_on              date,
    created_by                uuid        NOT NULL REFERENCES users (id),
    created_at                timestamptz NOT NULL DEFAULT now(),
    updated_at                timestamptz NOT NULL DEFAULT now(),
    version                   bigint      NOT NULL DEFAULT 1,
    CONSTRAINT saas_subscriptions_status_check CHECK (status IN
        ('trial', 'active', 'past_due', 'suspended', 'cancelled', 'expired')),
    CONSTRAINT saas_subscriptions_interval_check
        CHECK (billing_interval IN ('monthly', 'quarterly', 'yearly')),
    CONSTRAINT saas_subscriptions_price_check CHECK (price_minor >= 0 AND currency IN ('USD', 'CDF')),
    CONSTRAINT saas_subscriptions_period_check CHECK (current_period_start <= current_period_end),
    CONSTRAINT saas_subscriptions_trial_check CHECK (status <> 'trial' OR trial_end IS NOT NULL),
    CONSTRAINT saas_subscriptions_grace_check CHECK ((status = 'past_due') = (grace_until IS NOT NULL)),
    CONSTRAINT saas_subscriptions_suspension_check CHECK (
        (status = 'suspended') = (suspension_cause IS NOT NULL)
        AND (suspension_cause IS NULL OR suspension_cause IN ('unpaid', 'decision'))),
    CONSTRAINT saas_subscriptions_end_check
        CHECK ((status IN ('cancelled', 'expired')) = (ended_at IS NOT NULL))
);
-- Un seul abonnement en cours par établissement.
CREATE UNIQUE INDEX saas_subscriptions_courant_unique
    ON saas_subscriptions (tenant_id) WHERE status NOT IN ('cancelled', 'expired');
CREATE INDEX saas_subscriptions_plan_idx ON saas_subscriptions (plan_id);

CREATE FUNCTION saas_transition_permise(p_de text, p_vers text)
RETURNS boolean
LANGUAGE sql IMMUTABLE SET search_path = public, pg_temp AS $$
    SELECT (p_de, p_vers) IN (
        ('trial', 'active'), ('trial', 'suspended'), ('trial', 'cancelled'), ('trial', 'expired'),
        ('active', 'past_due'), ('active', 'suspended'), ('active', 'cancelled'), ('active', 'expired'),
        ('past_due', 'active'), ('past_due', 'suspended'), ('past_due', 'cancelled'),
        ('past_due', 'expired'),
        ('suspended', 'active'), ('suspended', 'trial'), ('suspended', 'cancelled'));
$$;

CREATE FUNCTION saas_subscriptions_verifier_transition()
RETURNS trigger
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF NEW.status <> OLD.status AND NOT saas_transition_permise(OLD.status, NEW.status) THEN
        RAISE EXCEPTION USING ERRCODE = 'SA409', CONSTRAINT = 'SUBSCRIPTION_STATE_INVALID',
            MESSAGE = 'Cet abonnement ne peut pas passer à cet état depuis son état actuel.';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER saas_subscriptions_transition BEFORE UPDATE OF status ON saas_subscriptions
    FOR EACH ROW EXECUTE FUNCTION saas_subscriptions_verifier_transition();

-- Modules ouverts pour cet abonnement : ceux de l'offre, puis les ajustements
-- propres à l'établissement (US-05-03).
CREATE TABLE saas_subscription_modules (
    subscription_id uuid NOT NULL REFERENCES saas_subscriptions (id) ON DELETE CASCADE,
    module_code     text NOT NULL REFERENCES saas_modules (code),
    PRIMARY KEY (subscription_id, module_code)
);

-- Historique : `actor_user_id` nul = changement automatique à une échéance.
CREATE TABLE saas_subscription_events (
    id              uuid        PRIMARY KEY,
    subscription_id uuid        NOT NULL REFERENCES saas_subscriptions (id),
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    event_type      text        NOT NULL,
    from_status     text,
    to_status       text        NOT NULL,
    reason          text,
    details         jsonb       NOT NULL DEFAULT '{}'::jsonb,
    actor_user_id   uuid        REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX saas_subscription_events_abonnement_idx
    ON saas_subscription_events (subscription_id, created_at DESC);

-- ---------------------------------------------------------------------------
-- 3. Facturation
-- ---------------------------------------------------------------------------

CREATE TABLE saas_document_sequences (
    document_type text    NOT NULL,
    year          integer NOT NULL,
    last_number   bigint  NOT NULL CHECK (last_number > 0),
    PRIMARY KEY (document_type, year)
);

-- `credited_minor` et `paid_minor` ne changent que par un avoir ou un
-- règlement. Un solde négatif est un trop-perçu à restituer.
-- Le retard n'est pas stocké : échéance dépassée et solde restant.
CREATE TABLE saas_invoices (
    id              uuid        PRIMARY KEY,
    number          text        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    subscription_id uuid        NOT NULL REFERENCES saas_subscriptions (id),
    customer_name   text        NOT NULL,
    description     text        NOT NULL,
    period_start    date        NOT NULL,
    period_end      date        NOT NULL,
    issue_date      date        NOT NULL,
    due_date        date        NOT NULL,
    currency        text        NOT NULL,
    amount_minor    bigint      NOT NULL,
    credited_minor  bigint      NOT NULL DEFAULT 0,
    paid_minor      bigint      NOT NULL DEFAULT 0,
    balance_minor   bigint      GENERATED ALWAYS AS (amount_minor - credited_minor - paid_minor) STORED,
    status          text        NOT NULL DEFAULT 'issued',
    issued_by       uuid        REFERENCES users (id),
    paid_at         timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    version         bigint      NOT NULL DEFAULT 1,
    CONSTRAINT saas_invoices_number_unique UNIQUE (number),
    CONSTRAINT saas_invoices_dates_check CHECK (period_start <= period_end AND issue_date <= due_date),
    CONSTRAINT saas_invoices_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT saas_invoices_amounts_check CHECK (
        amount_minor > 0 AND credited_minor BETWEEN 0 AND amount_minor
        AND paid_minor BETWEEN 0 AND amount_minor),
    CONSTRAINT saas_invoices_status_check
        CHECK (status IN ('issued', 'partially_paid', 'paid', 'void'))
);
CREATE UNIQUE INDEX saas_invoices_periode_unique
    ON saas_invoices (subscription_id, period_start) WHERE status <> 'void';
CREATE INDEX saas_invoices_etablissement_idx ON saas_invoices (tenant_id, issue_date DESC);
CREATE INDEX saas_invoices_impayes_idx ON saas_invoices (due_date)
    WHERE status IN ('issued', 'partially_paid');

CREATE FUNCTION saas_invoices_refuser_alteration()
RETURNS trigger
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    libres text[] := ARRAY['credited_minor', 'paid_minor', 'balance_minor', 'status', 'paid_at',
                           'updated_at', 'version'];
BEGIN
    IF TG_OP = 'DELETE' OR to_jsonb(NEW) - libres <> to_jsonb(OLD) - libres
       OR NEW.credited_minor < OLD.credited_minor OR NEW.paid_minor < OLD.paid_minor THEN
        RAISE EXCEPTION 'une facture de la plateforme est immuable'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'saas_invoices_immuable';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER saas_invoices_immuables BEFORE UPDATE OR DELETE ON saas_invoices
    FOR EACH ROW EXECUTE FUNCTION saas_invoices_refuser_alteration();

-- Taux de la plateforme : 1 unité de `from_currency` = `rate` unités de
-- `to_currency`. Jamais modifié ; une correction est un nouveau taux.
CREATE TABLE saas_exchange_rates (
    id            uuid          PRIMARY KEY,
    from_currency text          NOT NULL DEFAULT 'USD' CHECK (from_currency = 'USD'),
    to_currency   text          NOT NULL DEFAULT 'CDF' CHECK (to_currency = 'CDF'),
    rate          numeric(18,8) NOT NULL CHECK (rate > 0),
    effective_at  timestamptz   NOT NULL,
    source        text          NOT NULL CHECK (char_length(btrim(source)) BETWEEN 2 AND 120),
    entered_by    uuid          NOT NULL REFERENCES users (id),
    created_at    timestamptz   NOT NULL DEFAULT now(),
    CONSTRAINT saas_exchange_rates_effective_unique UNIQUE (from_currency, to_currency, effective_at)
);

-- Le taux appliqué est copié : le règlement reste lisible seul (DM-INV-016).
CREATE TABLE saas_payments (
    id                   uuid          PRIMARY KEY,
    receipt_number       text          NOT NULL,
    invoice_id           uuid          NOT NULL REFERENCES saas_invoices (id),
    tenant_id            uuid          NOT NULL REFERENCES tenants (id),
    amount_minor         bigint        NOT NULL,
    currency             text          NOT NULL,
    invoice_amount_minor bigint        NOT NULL,
    exchange_rate_id     uuid          REFERENCES saas_exchange_rates (id),
    exchange_rate        numeric(18,8),
    method               text          NOT NULL,
    reference            text,
    paid_on              date          NOT NULL,
    idempotency_key      text          NOT NULL,
    recorded_by          uuid          NOT NULL REFERENCES users (id),
    created_at           timestamptz   NOT NULL DEFAULT now(),
    CONSTRAINT saas_payments_receipt_unique UNIQUE (receipt_number),
    CONSTRAINT saas_payments_key_unique UNIQUE (idempotency_key),
    CONSTRAINT saas_payments_amount_check CHECK (amount_minor > 0 AND invoice_amount_minor > 0),
    CONSTRAINT saas_payments_currency_check CHECK (currency IN ('USD', 'CDF')),
    CONSTRAINT saas_payments_rate_check CHECK ((exchange_rate_id IS NULL) = (exchange_rate IS NULL)),
    CONSTRAINT saas_payments_method_check
        CHECK (method IN ('transfer', 'mobile_money', 'card', 'cash', 'other'))
);
CREATE INDEX saas_payments_facture_idx ON saas_payments (invoice_id, created_at);

CREATE TABLE saas_credit_notes (
    id              uuid        PRIMARY KEY,
    number          text        NOT NULL,
    invoice_id      uuid        NOT NULL REFERENCES saas_invoices (id),
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    amount_minor    bigint      NOT NULL CHECK (amount_minor > 0),
    currency        text        NOT NULL,
    reason          text        NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 5 AND 500),
    idempotency_key text        NOT NULL,
    issued_by       uuid        NOT NULL REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT saas_credit_notes_number_unique UNIQUE (number),
    CONSTRAINT saas_credit_notes_key_unique UNIQUE (idempotency_key)
);
CREATE INDEX saas_credit_notes_facture_idx ON saas_credit_notes (invoice_id, created_at);

CREATE FUNCTION saas_refuser_alteration()
RETURNS trigger
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul, modification et suppression interdites', TG_TABLE_NAME
        USING ERRCODE = 'check_violation', CONSTRAINT = TG_TABLE_NAME || '_immuable';
END;
$$;
CREATE TRIGGER saas_subscription_events_ajout_seul BEFORE UPDATE OR DELETE ON saas_subscription_events
    FOR EACH ROW EXECUTE FUNCTION saas_refuser_alteration();
CREATE TRIGGER saas_exchange_rates_ajout_seul BEFORE UPDATE OR DELETE ON saas_exchange_rates
    FOR EACH ROW EXECUTE FUNCTION saas_refuser_alteration();
CREATE TRIGGER saas_payments_ajout_seul BEFORE UPDATE OR DELETE ON saas_payments
    FOR EACH ROW EXECUTE FUNCTION saas_refuser_alteration();
CREATE TRIGGER saas_credit_notes_ajout_seul BEFORE UPDATE OR DELETE ON saas_credit_notes
    FOR EACH ROW EXECUTE FUNCTION saas_refuser_alteration();

-- ---------------------------------------------------------------------------
-- 4. Accès support (FR-SAAS-009, architecture § 6.5)
-- ---------------------------------------------------------------------------

-- Une demande ne donne aucun droit. L'accès commence à l'autorisation de
-- l'établissement et s'arrête seul : la fin se lit sur `expires_at`, sans
-- dépendre d'une tâche planifiée.
CREATE TABLE support_access_grants (
    id                 uuid        PRIMARY KEY,
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    agent_user_id      uuid        NOT NULL REFERENCES users (id),
    ticket             text        NOT NULL,
    reason             text        NOT NULL,
    duration_minutes   integer     NOT NULL,
    status             text        NOT NULL DEFAULT 'requested',
    requested_at       timestamptz NOT NULL DEFAULT now(),
    request_expires_at timestamptz NOT NULL,
    decided_by         uuid        REFERENCES users (id),
    decided_at         timestamptz,
    decision_note      text,
    starts_at          timestamptz,
    expires_at         timestamptz,
    revoked_by         uuid        REFERENCES users (id),
    revoked_at         timestamptz,
    revocation_reason  text,
    use_count          integer     NOT NULL DEFAULT 0,
    last_used_at       timestamptz,
    CONSTRAINT support_access_grants_ticket_check CHECK (char_length(btrim(ticket)) BETWEEN 2 AND 60),
    CONSTRAINT support_access_grants_reason_check CHECK (char_length(btrim(reason)) BETWEEN 10 AND 500),
    CONSTRAINT support_access_grants_duration_check CHECK (duration_minutes BETWEEN 15 AND 480),
    CONSTRAINT support_access_grants_status_check
        CHECK (status IN ('requested', 'granted', 'refused', 'revoked')),
    -- L'agent n'autorise jamais son propre accès.
    CONSTRAINT support_access_grants_separation_check
        CHECK (decided_by IS NULL OR decided_by <> agent_user_id),
    CONSTRAINT support_access_grants_grant_check CHECK (
        (starts_at IS NULL) = (expires_at IS NULL)
        AND (starts_at IS NULL OR (decided_by IS NOT NULL AND decided_at IS NOT NULL
             AND expires_at = starts_at + make_interval(mins => duration_minutes)))
        AND (status <> 'granted' OR starts_at IS NOT NULL)
        AND (status <> 'refused' OR (decided_by IS NOT NULL AND starts_at IS NULL))
        AND (status <> 'revoked' OR (revoked_by IS NOT NULL AND revoked_at IS NOT NULL)))
);
CREATE INDEX support_access_grants_etablissement_idx
    ON support_access_grants (tenant_id, requested_at DESC);

-- ---------------------------------------------------------------------------
-- 5. Outils internes (jamais accordés à `app_rw`)
-- ---------------------------------------------------------------------------

CREATE FUNCTION saas_aujourdhui()
RETURNS date
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT (now() AT TIME ZONE 'Africa/Kinshasa')::date;
$$;

CREATE FUNCTION saas_sans_accents(p_texte text)
RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = public, pg_temp AS $$
    SELECT translate(lower(coalesce(p_texte, '')),
                     'àâäáãåçèéêëìíîïñòóôöõùúûüýÿ', 'aaaaaaceeeeiiiinooooouuuuyy');
$$;

CREATE FUNCTION saas_exiger(p_acteur uuid, VARIADIC p_permissions text[])
RETURNS void
LANGUAGE plpgsql STABLE SET search_path = public, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM iam_permissions_globales_utilisateur(p_acteur) p
                    WHERE p.permission_code = ANY (p_permissions)) THEN
        RAISE EXCEPTION USING ERRCODE = 'SA403', CONSTRAINT = 'FORBIDDEN',
            MESSAGE = 'Vous n''avez pas la permission de plateforme requise pour cette action.';
    END IF;
END;
$$;

-- Une écriture se fait dans le contexte de l'établissement concerné : l'audit
-- et les notifications de la même transaction arrivent chez lui.
CREATE FUNCTION saas_exiger_contexte(p_etablissement uuid)
RETURNS void
LANGUAGE plpgsql STABLE SET search_path = public, pg_temp AS $$
BEGIN
    IF nullif(current_setting('app.tenant_id', true), '')::uuid IS DISTINCT FROM p_etablissement THEN
        RAISE EXCEPTION 'contexte d''établissement incohérent' USING ERRCODE = 'insufficient_privilege';
    END IF;
END;
$$;

CREATE FUNCTION saas_introuvable(p_message text)
RETURNS void
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION USING ERRCODE = 'SA404', CONSTRAINT = 'NOT_FOUND', MESSAGE = p_message;
END;
$$;

CREATE FUNCTION saas_refuser(p_etat text, p_code text, p_message text)
RETURNS void
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION USING ERRCODE = p_etat, CONSTRAINT = p_code, MESSAGE = p_message;
END;
$$;

CREATE FUNCTION saas_version_perimee()
RETURNS void
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION USING ERRCODE = 'SA409', CONSTRAINT = 'VERSION_CONFLICT',
        MESSAGE = 'Cet élément a été modifié entre-temps. Rechargez-le avant de réessayer.';
END;
$$;

-- Verrouille l'établissement avant l'abonnement, comme le cycle de vie de 0019 :
-- deux écritures croisées s'attendent au lieu de s'interbloquer. `NO KEY` laisse
-- passer les insertions courantes de l'école, qui référencent sa ligne.
CREATE FUNCTION saas_verrouiller(p_abonnement uuid)
RETURNS saas_subscriptions
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    a saas_subscriptions;
BEGIN
    PERFORM 1 FROM tenants
      WHERE id = (SELECT tenant_id FROM saas_subscriptions WHERE id = p_abonnement)
        FOR NO KEY UPDATE;
    SELECT * INTO a FROM saas_subscriptions WHERE id = p_abonnement FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet abonnement est introuvable.'); END IF;
    RETURN a;
END;
$$;

-- Début de la période de rang `p_rang` : toujours depuis l'ancre (le 31 janvier
-- donne le 28 février puis le 31 mars).
CREATE FUNCTION saas_borne_periode(p_ancre date, p_intervalle text, p_rang integer)
RETURNS date
LANGUAGE sql IMMUTABLE SET search_path = public, pg_temp AS $$
    SELECT (p_ancre + p_rang * CASE p_intervalle
                WHEN 'monthly' THEN interval '1 month'
                WHEN 'quarterly' THEN interval '3 months'
                WHEN 'yearly' THEN interval '1 year' END)::date;
$$;

-- Arrondi unique au plus proche, exposants USD 2 et CDF 0 (kernel::Taux).
CREATE FUNCTION saas_convertir(p_montant bigint, p_de text, p_vers text, p_taux numeric)
RETURNS bigint
LANGUAGE sql IMMUTABLE SET search_path = public, pg_temp AS $$
    SELECT CASE
        WHEN p_de = p_vers THEN p_montant
        WHEN p_de = 'USD' THEN round(p_montant::numeric / 100 * p_taux)::bigint
        ELSE round(p_montant::numeric * 100 / p_taux)::bigint END;
$$;

-- Numéro suivant dans la transaction de l'appelant : un ROLLBACK ne laisse pas
-- de trou, et deux émissions simultanées se suivent (verrou de ligne).
CREATE FUNCTION saas_prochain_numero(p_type text, p_annee integer)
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
                                      WHEN 'receipt' THEN 'RS' END,
                     p_annee, lpad(v_numero::text, greatest(5, length(v_numero::text)), '0'));
END;
$$;

-- Écrit l'historique et renvoie l'événement, que l'API audite et notifie.
CREATE FUNCTION saas_consigner(
    p_abonnement saas_subscriptions, p_type text, p_de text, p_vers text,
    p_motif text, p_details jsonb, p_acteur uuid
)
RETURNS jsonb
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    INSERT INTO saas_subscription_events
        (id, subscription_id, tenant_id, event_type, from_status, to_status, reason, details, actor_user_id)
    VALUES (gen_random_uuid(), p_abonnement.id, p_abonnement.tenant_id, p_type, p_de, p_vers,
            p_motif, coalesce(p_details, '{}'::jsonb), p_acteur);
    RETURN jsonb_build_object('type', p_type, 'from_status', p_de, 'to_status', p_vers,
                              'reason', p_motif, 'automatic', p_acteur IS NULL,
                              'subscription_id', p_abonnement.id)
           || coalesce(p_details, '{}'::jsonb);
END;
$$;

-- Suspend l'établissement et ferme ses sessions, comme la transition `suspend`
-- de 0019. Renvoie l'horodatage posé, ou NULL si rien n'a changé.
-- Une échéance ne coupe jamais l'établissement de rattachement d'un
-- administrateur de la plateforme : plus personne ne pourrait la lever.
CREATE FUNCTION saas_suspendre_etablissement(p_etablissement uuid, p_automatique boolean)
RETURNS timestamptz
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_suspendu_le timestamptz;
BEGIN
    IF p_automatique AND EXISTS (
        SELECT 1 FROM tenant_memberships m
          JOIN global_role_assignments g ON g.user_id = m.user_id
         WHERE m.tenant_id = p_etablissement AND m.status = 'active') THEN
        RETURN NULL;
    END IF;
    UPDATE tenants
       SET status = 'suspended', suspended_at = now(), updated_at = now(), version = version + 1
     WHERE id = p_etablissement AND status IN ('active', 'past_due')
    RETURNING suspended_at INTO v_suspendu_le;
    IF v_suspendu_le IS NOT NULL THEN
        UPDATE sessions
           SET status = 'revoked', revoked_at = now(), revoked_reason = 'tenant_suspended',
               version = version + 1
         WHERE tenant_id = p_etablissement AND status = 'active';
    END IF;
    RETURN v_suspendu_le;
END;
$$;

-- Lève uniquement une suspension posée par l'abonnement : celle décidée par la
-- plateforme (US-05-02) porte un autre horodatage et reste en place.
CREATE FUNCTION saas_retablir_etablissement(p_etablissement uuid, p_suspendu_le timestamptz)
RETURNS boolean
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    UPDATE tenants
       SET status = 'active', suspended_at = NULL, updated_at = now(), version = version + 1
     WHERE id = p_etablissement AND status = 'suspended' AND suspended_at = p_suspendu_le;
    RETURN FOUND;
END;
$$;

CREATE FUNCTION saas_compter_eleves(p_etablissement uuid)
RETURNS integer
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT count(*)::integer
      FROM enrollments e
      JOIN academic_years y ON y.tenant_id = e.tenant_id AND y.id = e.academic_year_id
     WHERE e.tenant_id = p_etablissement AND e.status = 'active' AND y.status = 'active';
$$;

CREATE FUNCTION saas_plan_json(p saas_plans)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', p.id, 'code', p.code, 'name', p.name, 'description', p.description,
        'billing_interval', p.billing_interval, 'price_minor', p.price_minor, 'currency', p.currency,
        'max_students', p.max_students, 'trial_days', p.trial_days,
        'payment_terms_days', p.payment_terms_days, 'grace_days', p.grace_days,
        'reminder_days', p.reminder_days, 'active', p.active,
        'modules', (SELECT coalesce(jsonb_agg(m.code ORDER BY m.position), '[]'::jsonb)
                      FROM saas_modules m
                     WHERE m.core OR EXISTS (SELECT 1 FROM saas_plan_modules x
                                              WHERE x.plan_id = p.id AND x.module_code = m.code)),
        'subscriber_count', (SELECT count(*) FROM saas_subscriptions a
                              WHERE a.plan_id = p.id AND a.status NOT IN ('cancelled', 'expired')),
        'updated_at', p.updated_at, 'version', p.version);
$$;

CREATE FUNCTION saas_abonnement_json(a saas_subscriptions)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', a.id,
        'tenant', (SELECT jsonb_build_object('id', t.id, 'code', t.code, 'name', t.name,
                                             'status', t.status) FROM tenants t WHERE t.id = a.tenant_id),
        'plan', (SELECT jsonb_build_object('id', p.id, 'code', p.code, 'name', p.name)
                   FROM saas_plans p WHERE p.id = a.plan_id),
        'status', a.status, 'billing_interval', a.billing_interval,
        'price_minor', a.price_minor, 'currency', a.currency, 'max_students', a.max_students,
        'student_count', a.student_count, 'student_count_at', a.student_count_at,
        'start_date', a.start_date, 'trial_end', a.trial_end,
        'current_period_start', a.current_period_start, 'current_period_end', a.current_period_end,
        'days_left', a.current_period_end - saas_aujourdhui(),
        'due_soon', a.status IN ('trial', 'active')
                    AND a.current_period_end - saas_aujourdhui() <= a.reminder_days,
        'auto_renew', a.auto_renew, 'grace_until', a.grace_until,
        'suspension_cause', a.suspension_cause,
        'cancellation_requested_at', a.cancellation_requested_at,
        'cancellation_reason', a.cancellation_reason, 'ended_at', a.ended_at,
        'created_at', a.created_at, 'version', a.version)
      || jsonb_build_object(
        'modules', (SELECT coalesce(jsonb_agg(m.code ORDER BY m.position), '[]'::jsonb)
                      FROM saas_modules m
                     WHERE m.core OR EXISTS (SELECT 1 FROM saas_subscription_modules x
                                              WHERE x.subscription_id = a.id AND x.module_code = m.code)),
        'overdue_invoices', (SELECT count(*) FROM saas_invoices f
                              WHERE f.subscription_id = a.id AND f.balance_minor > 0
                                AND f.status IN ('issued', 'partially_paid')
                                AND f.due_date < saas_aujourdhui()));
$$;

CREATE FUNCTION saas_facture_json(f saas_invoices)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', f.id, 'number', f.number, 'subscription_id', f.subscription_id,
        'tenant', jsonb_build_object('id', f.tenant_id, 'name', f.customer_name),
        'description', f.description, 'period_start', f.period_start, 'period_end', f.period_end,
        'issue_date', f.issue_date, 'due_date', f.due_date, 'currency', f.currency,
        'amount_minor', f.amount_minor, 'credited_minor', f.credited_minor,
        'paid_minor', f.paid_minor, 'balance_minor', f.balance_minor, 'status', f.status,
        'overdue', f.status IN ('issued', 'partially_paid') AND f.due_date < saas_aujourdhui(),
        'paid_at', f.paid_at, 'version', f.version);
$$;

CREATE FUNCTION saas_reglement_json(p saas_payments)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', p.id, 'receipt_number', p.receipt_number, 'invoice_id', p.invoice_id,
        'amount_minor', p.amount_minor, 'currency', p.currency,
        'invoice_amount_minor', p.invoice_amount_minor, 'exchange_rate', p.exchange_rate::text,
        'method', p.method, 'reference', p.reference, 'paid_on', p.paid_on,
        'created_at', p.created_at);
$$;

CREATE FUNCTION saas_avoir_json(c saas_credit_notes)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', c.id, 'number', c.number, 'invoice_id', c.invoice_id, 'amount_minor', c.amount_minor,
        'currency', c.currency, 'reason', c.reason, 'created_at', c.created_at);
$$;

CREATE FUNCTION saas_taux_json(r saas_exchange_rates)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', r.id, 'from_currency', r.from_currency, 'to_currency', r.to_currency,
        'rate', r.rate::text, 'effective_at', r.effective_at, 'source', r.source,
        'created_at', r.created_at);
$$;

-- Taux en vigueur : le plus récent dont la date d'effet est passée.
CREATE FUNCTION saas_taux_en_vigueur()
RETURNS SETOF saas_exchange_rates
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT * FROM saas_exchange_rates WHERE effective_at <= now()
     ORDER BY effective_at DESC LIMIT 1;
$$;

-- État lu à l'instant présent : `requested`, `active`, `refused`, `revoked`,
-- `expired` (accès terminé, ou demande restée sans réponse).
CREATE FUNCTION support_etat(g support_access_grants)
RETURNS text
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT CASE
        WHEN g.status = 'requested' AND now() >= g.request_expires_at THEN 'expired'
        WHEN g.status = 'granted' AND now() >= g.expires_at THEN 'expired'
        WHEN g.status = 'granted' THEN 'active'
        ELSE g.status END;
$$;

CREATE FUNCTION support_acces_json(g support_access_grants)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'id', g.id,
        'tenant', (SELECT jsonb_build_object('id', t.id, 'name', t.name) FROM tenants t WHERE t.id = g.tenant_id),
        'agent', (SELECT jsonb_build_object('user_id', u.id, 'label', u.email) FROM users u WHERE u.id = g.agent_user_id),
        'ticket', g.ticket, 'reason', g.reason, 'scope', 'read_only',
        'duration_minutes', g.duration_minutes, 'status', support_etat(g),
        'requested_at', g.requested_at, 'request_expires_at', g.request_expires_at,
        'decided_by', (SELECT jsonb_build_object('user_id', u.id, 'label', u.email) FROM users u WHERE u.id = g.decided_by),
        'decided_at', g.decided_at, 'decision_note', g.decision_note,
        'starts_at', g.starts_at, 'expires_at', g.expires_at,
        'revoked_at', g.revoked_at,
        'revoked_by_platform', g.revoked_by IS NOT NULL AND g.revoked_by = g.agent_user_id,
        'revocation_reason', g.revocation_reason,
        'use_count', g.use_count, 'last_used_at', g.last_used_at);
$$;

-- Droit de l'établissement sur les accès support : membre actif détenant
-- `tenant.settings.update`, revérifié en base dans le contexte courant.
CREATE FUNCTION support_membre_habilite(p_acteur uuid)
RETURNS boolean
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT EXISTS (
        SELECT 1 FROM tenant_memberships m
          JOIN users u ON u.id = m.user_id AND u.status = 'active'
         WHERE m.tenant_id = current_setting('app.tenant_id')::uuid
           AND m.user_id = p_acteur AND m.status = 'active'
           AND (m.is_owner OR EXISTS (
                SELECT 1 FROM membership_role_assignments a
                  LEFT JOIN system_role_permissions s
                    ON a.role_kind = 'system' AND s.role_code = a.role_code
                   AND s.permission_code = 'tenant.settings.update'
                  LEFT JOIN custom_roles r
                    ON a.role_kind = 'custom' AND r.tenant_id = a.tenant_id
                   AND r.id = a.custom_role_id AND r.active
                  LEFT JOIN custom_role_permissions c
                    ON c.tenant_id = r.tenant_id AND c.role_id = r.id
                   AND c.permission_code = 'tenant.settings.update'
                 WHERE a.tenant_id = m.tenant_id AND a.membership_id = m.id
                   AND (s.permission_code IS NOT NULL OR c.permission_code IS NOT NULL))));
$$;

-- ---------------------------------------------------------------------------
-- 6. Offres
-- ---------------------------------------------------------------------------

CREATE FUNCTION saas_lister_plans(p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.plan.manage', 'saas.subscription.read', 'saas.subscription.manage');
    RETURN jsonb_build_object(
        'items', (SELECT coalesce(jsonb_agg(saas_plan_json(p) ORDER BY p.active DESC, p.name), '[]'::jsonb)
                    FROM saas_plans p),
        'modules', (SELECT jsonb_agg(jsonb_build_object('code', m.code, 'name', m.name,
                           'description', m.description, 'core', m.core) ORDER BY m.position)
                      FROM saas_modules m));
END;
$$;

-- `p_id` nul : création. Sinon modification, avec contrôle de version.
CREATE FUNCTION saas_enregistrer_plan(
    p_acteur uuid, p_id uuid, p_version bigint, p_code text, p_nom text, p_description text,
    p_intervalle text, p_prix bigint, p_devise text, p_plafond integer, p_essai integer,
    p_delai integer, p_grace integer, p_rappel integer, p_actif boolean, p_modules text[]
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_avant saas_plans;
    v_plan  saas_plans;
    v_json_avant jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.plan.manage');
    IF p_id IS NULL THEN
        INSERT INTO saas_plans (id, code, name, description, billing_interval, price_minor, currency,
                                max_students, trial_days, payment_terms_days, grace_days, reminder_days,
                                active, created_by)
        VALUES (gen_random_uuid(), p_code, p_nom, p_description, p_intervalle, p_prix, p_devise,
                p_plafond, p_essai, p_delai, p_grace, p_rappel, p_actif, p_acteur)
        RETURNING * INTO v_plan;
    ELSE
        SELECT * INTO v_avant FROM saas_plans WHERE id = p_id FOR UPDATE;
        IF NOT FOUND THEN PERFORM saas_introuvable('Cette offre est introuvable.'); END IF;
        IF v_avant.version IS DISTINCT FROM p_version THEN PERFORM saas_version_perimee(); END IF;
        v_json_avant := saas_plan_json(v_avant);
        UPDATE saas_plans
           SET code = p_code, name = p_nom, description = p_description, billing_interval = p_intervalle,
               price_minor = p_prix, currency = p_devise, max_students = p_plafond, trial_days = p_essai,
               payment_terms_days = p_delai, grace_days = p_grace, reminder_days = p_rappel,
               active = p_actif, updated_at = now(), version = version + 1
         WHERE id = p_id
        RETURNING * INTO v_plan;
        DELETE FROM saas_plan_modules WHERE plan_id = p_id;
    END IF;
    INSERT INTO saas_plan_modules (plan_id, module_code)
    SELECT v_plan.id, m.code FROM saas_modules m WHERE m.code = ANY (p_modules) AND NOT m.core;
    RETURN jsonb_build_object('before', v_json_avant, 'plan', saas_plan_json(v_plan));
END;
$$;

-- ---------------------------------------------------------------------------
-- 7. Vie d'un abonnement
-- ---------------------------------------------------------------------------

-- Facture de la période en cours, au prix de l'abonnement.
CREATE FUNCTION saas_creer_facture(a saas_subscriptions, p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_jour    date := saas_aujourdhui();
    v_facture saas_invoices;
BEGIN
    INSERT INTO saas_invoices (id, number, tenant_id, subscription_id, customer_name, description,
                               period_start, period_end, issue_date, due_date, currency, amount_minor,
                               issued_by)
    SELECT gen_random_uuid(), saas_prochain_numero('invoice', extract(year FROM v_jour)::integer),
           a.tenant_id, a.id, t.name, 'Abonnement ' || p.name,
           a.current_period_start, a.current_period_end, v_jour,
           greatest(v_jour, a.current_period_start) + a.payment_terms_days,
           a.currency, a.price_minor, p_acteur
      FROM tenants t, saas_plans p
     WHERE t.id = a.tenant_id AND p.id = a.plan_id
    RETURNING * INTO v_facture;
    RETURN jsonb_build_object('type', 'invoice_issued', 'automatic', p_acteur IS NULL,
                              'subscription_id', a.id, 'invoice', saas_facture_json(v_facture));
END;
$$;

-- Fin d'une suspension : reprend l'essai ou la période en cours. Si elle s'est
-- terminée entre-temps, une nouvelle commence aujourd'hui : l'interruption
-- n'est pas facturée.
CREATE FUNCTION saas_lever_suspension(p_abonnement uuid)
RETURNS saas_subscriptions
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
    a      saas_subscriptions;
BEGIN
    UPDATE saas_subscriptions
       SET status = CASE WHEN trial_end >= v_jour AND current_period_end = trial_end
                         THEN 'trial' ELSE 'active' END,
           suspension_cause = NULL, tenant_suspended_at = NULL,
           anchor_date = CASE WHEN current_period_end < v_jour THEN v_jour ELSE anchor_date END,
           period_index = CASE WHEN current_period_end < v_jour THEN 0 ELSE period_index END,
           current_period_start = CASE WHEN current_period_end < v_jour THEN v_jour
                                       ELSE current_period_start END,
           current_period_end = CASE WHEN current_period_end < v_jour
                                     THEN saas_borne_periode(v_jour, billing_interval, 1) - 1
                                     ELSE current_period_end END,
           updated_at = now(), version = version + 1
     WHERE id = p_abonnement AND status = 'suspended'
    RETURNING * INTO a;
    RETURN a;
END;
$$;

-- Retour à la normale quand plus aucune facture n'est en retard. L'abonnement
-- change avant l'établissement : le déclencheur de `tenants` n'a alors plus rien
-- à accorder.
CREATE FUNCTION saas_regulariser(p_abonnement uuid, p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    a          saas_subscriptions;
    v_avant    text;
    v_suspendu timestamptz;
    v_retabli  boolean := false;
BEGIN
    a := saas_verrouiller(p_abonnement);
    IF NOT (a.status = 'past_due' OR (a.status = 'suspended' AND a.suspension_cause = 'unpaid'))
       OR EXISTS (SELECT 1 FROM saas_invoices f
                   WHERE f.subscription_id = a.id AND f.status IN ('issued', 'partially_paid')
                     AND f.due_date < saas_aujourdhui()) THEN
        RETURN '[]'::jsonb;
    END IF;
    v_avant := a.status;
    IF v_avant = 'suspended' THEN
        v_suspendu := a.tenant_suspended_at;
        a := saas_lever_suspension(a.id);
        v_retabli := v_suspendu IS NOT NULL AND saas_retablir_etablissement(a.tenant_id, v_suspendu);
    ELSE
        UPDATE saas_subscriptions
           SET status = 'active', grace_until = NULL, updated_at = now(), version = version + 1
         WHERE id = a.id
        RETURNING * INTO a;
    END IF;
    RETURN jsonb_build_array(saas_consigner(a, 'regularized', v_avant, a.status, NULL,
        jsonb_build_object('tenant_restored', v_retabli), p_acteur));
END;
$$;

-- Applique à un abonnement tout ce que la date du jour impose : fin d'essai,
-- renouvellement et facture, retard, fin de grâce, rappel. Rejouable sans effet.
-- Sans acteur, elle n'accepte ni date ni montant : son résultat ne dépend que
-- des échéances enregistrées. Appelée par le worker, à la demande depuis la
-- plateforme, et après chaque écriture sur l'abonnement.
CREATE FUNCTION saas_appliquer_echeance(p_abonnement uuid)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour       date := saas_aujourdhui();
    a            saas_subscriptions;
    v_etat       text;
    v_evenements jsonb := '[]'::jsonb;
    v_suspendu   timestamptz;
    v_avant      text;
    v_fin        text;
BEGIN
    a := saas_verrouiller(p_abonnement);
    PERFORM saas_exiger_contexte(a.tenant_id);
    IF a.status IN ('cancelled', 'expired') THEN RETURN v_evenements; END IF;
    SELECT status INTO STRICT v_etat FROM tenants WHERE id = a.tenant_id;

    -- Fin d'essai sans souscription, fin de période sans renouvellement.
    IF a.status = 'trial' AND a.trial_end < v_jour THEN
        v_fin := CASE WHEN a.cancellation_requested_at IS NULL THEN 'expired' ELSE 'cancelled' END;
    ELSIF a.status IN ('active', 'past_due') AND a.current_period_end < v_jour THEN
        IF a.cancellation_requested_at IS NOT NULL THEN v_fin := 'cancelled';
        ELSIF NOT a.auto_renew THEN v_fin := 'expired'; END IF;
    END IF;
    IF v_fin IS NOT NULL THEN
        v_avant := a.status;
        v_suspendu := saas_suspendre_etablissement(a.tenant_id, true);
        UPDATE saas_subscriptions
           SET status = v_fin, ended_at = now(), grace_until = NULL, tenant_suspended_at = v_suspendu,
               processed_on = v_jour, updated_at = now(), version = version + 1
         WHERE id = a.id
        RETURNING * INTO a;
        RETURN jsonb_build_array(saas_consigner(a, v_fin, v_avant, v_fin, a.cancellation_reason,
            jsonb_build_object('tenant_suspended', v_suspendu IS NOT NULL), NULL));
    END IF;

    -- Renouvellement. Un établissement qui n'a pas accès n'est pas facturé.
    IF a.status IN ('active', 'past_due') THEN
        WHILE a.current_period_end < v_jour LOOP
            UPDATE saas_subscriptions
               SET period_index = period_index + 1,
                   current_period_start = saas_borne_periode(anchor_date, billing_interval, period_index + 1),
                   current_period_end = saas_borne_periode(anchor_date, billing_interval, period_index + 2) - 1,
                   updated_at = now(), version = version + 1
             WHERE id = a.id
            RETURNING * INTO a;
            v_evenements := v_evenements || saas_consigner(a, 'renewed', a.status, a.status, NULL,
                jsonb_build_object('period_start', a.current_period_start, 'period_end', a.current_period_end),
                NULL);
            IF v_etat = 'active' AND a.price_minor > 0 THEN
                v_evenements := v_evenements || saas_creer_facture(a, NULL);
            END IF;
        END LOOP;
        IF v_etat = 'active' AND a.price_minor > 0 AND NOT EXISTS (
            SELECT 1 FROM saas_invoices f
             WHERE f.subscription_id = a.id AND f.period_start = a.current_period_start) THEN
            v_evenements := v_evenements || saas_creer_facture(a, NULL);
        END IF;
    END IF;

    -- Retard : la grâce court à partir du constat, pour que l'établissement
    -- soit toujours prévenu avant une suspension (FR-SBS-004).
    IF a.status = 'active' AND EXISTS (
        SELECT 1 FROM saas_invoices f
         WHERE f.subscription_id = a.id AND f.status IN ('issued', 'partially_paid')
           AND f.due_date < v_jour) THEN
        UPDATE saas_subscriptions
           SET status = 'past_due', grace_until = v_jour + grace_days, updated_at = now(),
               version = version + 1
         WHERE id = a.id
        RETURNING * INTO a;
        v_evenements := v_evenements || saas_consigner(a, 'past_due', 'active', 'past_due', NULL,
            jsonb_build_object('grace_until', a.grace_until), NULL);
    ELSIF a.status = 'past_due' THEN
        v_evenements := v_evenements || saas_regulariser(a.id, NULL);
        SELECT * INTO STRICT a FROM saas_subscriptions WHERE id = a.id;
    END IF;

    IF a.status = 'past_due' AND a.grace_until < v_jour THEN
        v_suspendu := saas_suspendre_etablissement(a.tenant_id, true);
        UPDATE saas_subscriptions
           SET status = 'suspended', suspension_cause = 'unpaid', grace_until = NULL,
               tenant_suspended_at = v_suspendu, updated_at = now(), version = version + 1
         WHERE id = a.id
        RETURNING * INTO a;
        v_evenements := v_evenements || saas_consigner(a, 'suspended', 'past_due', 'suspended',
            'Impayé à la fin du délai de grâce',
            jsonb_build_object('tenant_suspended', v_suspendu IS NOT NULL), NULL);
    END IF;

    IF a.status IN ('trial', 'active') AND a.current_period_end - v_jour <= a.reminder_days
       AND a.reminded_for IS DISTINCT FROM a.current_period_end THEN
        UPDATE saas_subscriptions SET reminded_for = current_period_end WHERE id = a.id;
        v_evenements := v_evenements || jsonb_build_object('type', 'due_soon', 'automatic', true,
            'subscription_id', a.id, 'to_status', a.status, 'period_end', a.current_period_end);
    END IF;

    UPDATE saas_subscriptions
       SET student_count = saas_compter_eleves(a.tenant_id), student_count_at = now(), processed_on = v_jour
     WHERE id = a.id;
    RETURN v_evenements;
END;
$$;

-- Abonnements en cours pas encore traités aujourd'hui (tous si `p_tous`).
-- Pour le worker : identifiants seulement, un traitement par établissement.
CREATE FUNCTION saas_abonnements_a_traiter(p_tous boolean)
RETURNS TABLE (subscription_id uuid, tenant_id uuid)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT a.id, a.tenant_id FROM saas_subscriptions a
     WHERE a.status NOT IN ('cancelled', 'expired')
       AND (p_tous OR a.processed_on IS NULL OR a.processed_on < saas_aujourdhui())
     ORDER BY a.current_period_end, a.id;
$$;

-- Établissement concerné par une ressource : l'API ouvre ensuite sa transaction
-- dans ce contexte.
CREATE FUNCTION saas_etablissement_concerne(p_acteur uuid, p_type text, p_id uuid)
RETURNS uuid
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_etablissement uuid;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage',
                        'saas.billing.read', 'saas.billing.manage', 'saas.support.access');
    v_etablissement := CASE p_type
        WHEN 'tenant' THEN (SELECT id FROM tenants WHERE id = p_id)
        WHEN 'subscription' THEN (SELECT tenant_id FROM saas_subscriptions WHERE id = p_id)
        WHEN 'invoice' THEN (SELECT tenant_id FROM saas_invoices WHERE id = p_id)
        WHEN 'support' THEN (SELECT tenant_id FROM support_access_grants
                              WHERE id = p_id AND agent_user_id = p_acteur) END;
    IF v_etablissement IS NULL THEN
        PERFORM saas_introuvable(CASE p_type
            WHEN 'tenant' THEN 'Cet établissement est introuvable.'
            WHEN 'subscription' THEN 'Cet abonnement est introuvable.'
            WHEN 'invoice' THEN 'Cette facture est introuvable.'
            ELSE 'Cet accès support est introuvable.' END);
    END IF;
    RETURN v_etablissement;
END;
$$;

CREATE FUNCTION saas_lister_abonnements(
    p_acteur uuid, p_statut text, p_alerte text, p_recherche text, p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage');
    RETURN (
        WITH filtres AS (
            SELECT a, t.name AS nom, count(*) OVER () AS total
              FROM saas_subscriptions a JOIN tenants t ON t.id = a.tenant_id
             WHERE (CASE coalesce(p_statut, 'open')
                        WHEN 'all' THEN true
                        WHEN 'open' THEN a.status NOT IN ('cancelled', 'expired')
                        ELSE a.status = p_statut END)
               AND (p_alerte IS DISTINCT FROM 'due_soon' OR (a.status IN ('trial', 'active')
                    AND a.current_period_end - v_jour <= a.reminder_days))
               AND (p_recherche IS NULL OR strpos(saas_sans_accents(t.name || ' ' || t.code),
                                                  saas_sans_accents(p_recherche)) > 0)
             ORDER BY (a.status IN ('cancelled', 'expired')), a.current_period_end, t.name, a.id
             LIMIT p_limite OFFSET p_decalage)
        SELECT jsonb_build_object(
            'items', coalesce((SELECT jsonb_agg(saas_abonnement_json(f.a)
                                 ORDER BY ((f.a).status IN ('cancelled', 'expired')),
                                          (f.a).current_period_end, f.nom) FROM filtres f), '[]'::jsonb),
            'total', coalesce((SELECT max(total) FROM filtres), 0),
            'summary', (SELECT jsonb_build_object(
                    'open', count(*) FILTER (WHERE s.status NOT IN ('cancelled', 'expired')),
                    'trial', count(*) FILTER (WHERE s.status = 'trial'),
                    'past_due', count(*) FILTER (WHERE s.status = 'past_due'),
                    'suspended', count(*) FILTER (WHERE s.status = 'suspended'),
                    'due_soon', count(*) FILTER (WHERE s.status IN ('trial', 'active')
                                                 AND s.current_period_end - v_jour <= s.reminder_days),
                    'without_subscription', (SELECT count(*) FROM tenants t
                        WHERE t.status <> 'archived' AND NOT EXISTS (SELECT 1 FROM saas_subscriptions x
                            WHERE x.tenant_id = t.id AND x.status NOT IN ('cancelled', 'expired'))))
                  FROM saas_subscriptions s)));
END;
$$;

CREATE FUNCTION saas_etablissements_sans_abonnement(p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.read', 'saas.subscription.manage');
    RETURN jsonb_build_object('items', (
        SELECT coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'code', t.code, 'name', t.name,
                                                     'status', t.status) ORDER BY t.name), '[]'::jsonb)
          FROM tenants t
         WHERE t.status <> 'archived' AND NOT EXISTS (
            SELECT 1 FROM saas_subscriptions a
             WHERE a.tenant_id = t.id AND a.status NOT IN ('cancelled', 'expired'))));
END;
$$;

CREATE FUNCTION saas_lire_abonnement(p_acteur uuid, p_id uuid)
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
                   'automatic', e.actor_user_id IS NULL, 'created_at', e.created_at)
                 ORDER BY e.created_at DESC, e.id), '[]'::jsonb)
          FROM saas_subscription_events e WHERE e.subscription_id = a.id));
END;
$$;

CREATE FUNCTION saas_souscrire(
    p_acteur uuid, p_etablissement uuid, p_plan uuid, p_essai boolean, p_debut date, p_renouvellement boolean
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour       date := saas_aujourdhui();
    v_debut      date := coalesce(p_debut, saas_aujourdhui());
    v_etat       text;
    v_suspendu   timestamptz;
    v_retabli    boolean := false;
    v_plan       saas_plans;
    v_fin_essai  date;
    v_rang       integer := 0;
    a            saas_subscriptions;
    v_evenements jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.manage');
    PERFORM saas_exiger_contexte(p_etablissement);
    SELECT status, suspended_at INTO v_etat, v_suspendu FROM tenants WHERE id = p_etablissement
       FOR NO KEY UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet établissement est introuvable.'); END IF;
    IF v_etat = 'archived' THEN
        PERFORM saas_refuser('SA409', 'TENANT_ARCHIVED', 'Un établissement archivé ne peut pas être abonné.');
    END IF;
    SELECT * INTO v_plan FROM saas_plans WHERE id = p_plan FOR SHARE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cette offre est introuvable.'); END IF;
    IF NOT v_plan.active THEN
        PERFORM saas_refuser('SA409', 'PLAN_INACTIVE', 'Cette offre n''est plus proposée.');
    END IF;
    IF EXISTS (SELECT 1 FROM saas_subscriptions s WHERE s.tenant_id = p_etablissement
                  AND s.status NOT IN ('cancelled', 'expired')) THEN
        PERFORM saas_refuser('SA409', 'SUBSCRIPTION_EXISTS', 'Cet établissement a déjà un abonnement en cours.');
    END IF;
    IF v_debut > v_jour OR v_debut < v_jour - 1830 THEN
        PERFORM saas_refuser('SA422', 'START_DATE_INVALID',
            'La date de début doit être aujourd''hui ou dans les cinq dernières années.');
    END IF;
    IF p_essai THEN
        IF v_plan.trial_days = 0 THEN
            PERFORM saas_refuser('SA422', 'PLAN_WITHOUT_TRIAL', 'Cette offre ne prévoit pas de période d''essai.');
        END IF;
        v_fin_essai := v_debut + v_plan.trial_days - 1;
        IF v_fin_essai < v_jour THEN
            PERFORM saas_refuser('SA422', 'TRIAL_ALREADY_OVER', 'À partir de cette date, l''essai serait déjà terminé.');
        END IF;
    ELSE
        -- Contrat repris en cours : la période en cours est celle du jour, les
        -- périodes antérieures ne sont pas facturées ici.
        WHILE saas_borne_periode(v_debut, v_plan.billing_interval, v_rang + 1) <= v_jour LOOP
            v_rang := v_rang + 1;
        END LOOP;
    END IF;
    INSERT INTO saas_subscriptions
        (id, tenant_id, plan_id, status, billing_interval, price_minor, currency, max_students,
         payment_terms_days, grace_days, reminder_days, start_date, trial_end, anchor_date, period_index,
         current_period_start, current_period_end, auto_renew, created_by)
    VALUES (gen_random_uuid(), p_etablissement, v_plan.id, CASE WHEN p_essai THEN 'trial' ELSE 'active' END,
            v_plan.billing_interval, v_plan.price_minor, v_plan.currency, v_plan.max_students,
            v_plan.payment_terms_days, v_plan.grace_days, v_plan.reminder_days, v_debut, v_fin_essai,
            v_debut, v_rang,
            CASE WHEN p_essai THEN v_debut ELSE saas_borne_periode(v_debut, v_plan.billing_interval, v_rang) END,
            CASE WHEN p_essai THEN v_fin_essai
                 ELSE saas_borne_periode(v_debut, v_plan.billing_interval, v_rang + 1) - 1 END,
            p_renouvellement, p_acteur)
    RETURNING * INTO a;
    INSERT INTO saas_subscription_modules (subscription_id, module_code)
    SELECT a.id, x.module_code FROM saas_plan_modules x WHERE x.plan_id = v_plan.id;

    -- L'accès coupé par la fin de l'abonnement précédent est rétabli.
    IF v_etat = 'suspended' AND EXISTS (
        SELECT 1 FROM saas_subscriptions s
         WHERE s.tenant_id = p_etablissement AND s.id <> a.id AND s.tenant_suspended_at = v_suspendu) THEN
        v_retabli := saas_retablir_etablissement(p_etablissement, v_suspendu);
    END IF;
    v_evenements := jsonb_build_array(saas_consigner(a, 'created', NULL, a.status, NULL,
        jsonb_build_object('plan', v_plan.name, 'tenant_restored', v_retabli), p_acteur));
    v_evenements := v_evenements || saas_appliquer_echeance(a.id);
    RETURN jsonb_build_object('subscription', saas_lire_abonnement(p_acteur, a.id), 'events', v_evenements);
END;
$$;

-- Le nouveau prix vaut à partir de la prochaine période ; les factures émises ne
-- changent pas (BR-SBS-03). Les modules de la nouvelle offre s'ouvrent aussitôt.
CREATE FUNCTION saas_changer_plan(p_acteur uuid, p_id uuid, p_version bigint, p_plan uuid, p_motif text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    a        saas_subscriptions;
    v_plan   saas_plans;
    v_ancien text;
    v_evenements jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.manage');
    a := saas_verrouiller(p_id);
    PERFORM saas_exiger_contexte(a.tenant_id);
    IF a.version <> p_version THEN PERFORM saas_version_perimee(); END IF;
    IF a.status IN ('cancelled', 'expired') THEN
        PERFORM saas_refuser('SA409', 'SUBSCRIPTION_ENDED', 'Cet abonnement est terminé.');
    END IF;
    SELECT * INTO v_plan FROM saas_plans WHERE id = p_plan FOR SHARE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cette offre est introuvable.'); END IF;
    IF NOT v_plan.active THEN
        PERFORM saas_refuser('SA409', 'PLAN_INACTIVE', 'Cette offre n''est plus proposée.');
    END IF;
    SELECT name INTO v_ancien FROM saas_plans WHERE id = a.plan_id;
    -- L'ancre passe au lendemain de la période en cours : le nouveau rythme
    -- de facturation commence là, au rang 0.
    UPDATE saas_subscriptions
       SET plan_id = v_plan.id, billing_interval = v_plan.billing_interval, price_minor = v_plan.price_minor,
           currency = v_plan.currency, max_students = v_plan.max_students,
           payment_terms_days = v_plan.payment_terms_days, grace_days = v_plan.grace_days,
           reminder_days = v_plan.reminder_days,
           anchor_date = CASE WHEN status = 'trial' THEN anchor_date ELSE current_period_end + 1 END,
           period_index = CASE WHEN status = 'trial' THEN period_index ELSE -1 END,
           updated_at = now(), version = version + 1
     WHERE id = a.id
    RETURNING * INTO a;
    DELETE FROM saas_subscription_modules WHERE subscription_id = a.id;
    INSERT INTO saas_subscription_modules (subscription_id, module_code)
    SELECT a.id, x.module_code FROM saas_plan_modules x WHERE x.plan_id = v_plan.id;
    v_evenements := jsonb_build_array(saas_consigner(a, 'plan_changed', a.status, a.status, p_motif,
        jsonb_build_object('from_plan', v_ancien, 'to_plan', v_plan.name,
                           'price_minor', a.price_minor, 'currency', a.currency), p_acteur));
    RETURN jsonb_build_object('subscription', saas_lire_abonnement(p_acteur, a.id), 'events', v_evenements);
END;
$$;

CREATE FUNCTION saas_definir_modules(p_acteur uuid, p_id uuid, p_version bigint, p_modules text[], p_motif text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    a         saas_subscriptions;
    v_ajoutes text[];
    v_retires text[];
    v_evenements jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.manage');
    a := saas_verrouiller(p_id);
    PERFORM saas_exiger_contexte(a.tenant_id);
    IF a.version <> p_version THEN PERFORM saas_version_perimee(); END IF;
    IF a.status IN ('cancelled', 'expired') THEN
        PERFORM saas_refuser('SA409', 'SUBSCRIPTION_ENDED', 'Cet abonnement est terminé.');
    END IF;
    WITH ajout AS (
        INSERT INTO saas_subscription_modules (subscription_id, module_code)
        SELECT a.id, m.code FROM saas_modules m WHERE m.code = ANY (p_modules) AND NOT m.core
        ON CONFLICT DO NOTHING RETURNING module_code)
    SELECT coalesce(array_agg(module_code ORDER BY module_code), '{}') INTO v_ajoutes FROM ajout;
    WITH retrait AS (
        DELETE FROM saas_subscription_modules
         WHERE subscription_id = a.id AND NOT module_code = ANY (p_modules) RETURNING module_code)
    SELECT coalesce(array_agg(module_code ORDER BY module_code), '{}') INTO v_retires FROM retrait;
    IF v_ajoutes = '{}' AND v_retires = '{}' THEN
        RETURN jsonb_build_object('subscription', saas_lire_abonnement(p_acteur, a.id), 'events', '[]'::jsonb);
    END IF;
    UPDATE saas_subscriptions SET updated_at = now(), version = version + 1 WHERE id = a.id RETURNING * INTO a;
    -- En deux temps : la lecture ne verrait pas un événement écrit par la même
    -- instruction.
    v_evenements := jsonb_build_array(saas_consigner(a, 'modules_changed', a.status, a.status, p_motif,
        jsonb_build_object('added', to_jsonb(v_ajoutes), 'removed', to_jsonb(v_retires)), p_acteur));
    RETURN jsonb_build_object('subscription', saas_lire_abonnement(p_acteur, a.id), 'events', v_evenements);
END;
$$;

-- Décisions de la plateforme : `activate` (fin d'essai anticipée), `suspend`,
-- `reactivate`, `cancel` (à la fin de la période, ou aussitôt) et `resume`
-- (retrait d'une résiliation programmée).
CREATE FUNCTION saas_transitionner_abonnement(
    p_acteur uuid, p_id uuid, p_version bigint, p_transition text, p_motif text, p_immediat boolean
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour       date := saas_aujourdhui();
    a            saas_subscriptions;
    v_avant      text;
    v_suspendu   timestamptz;
    v_retabli    boolean := false;
    v_evenements jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.subscription.manage');
    a := saas_verrouiller(p_id);
    PERFORM saas_exiger_contexte(a.tenant_id);
    IF a.version <> p_version THEN PERFORM saas_version_perimee(); END IF;
    v_avant := a.status;

    IF p_transition = 'activate' AND a.status = 'trial' THEN
        UPDATE saas_subscriptions
           SET status = 'active', anchor_date = v_jour, period_index = 0, current_period_start = v_jour,
               current_period_end = saas_borne_periode(v_jour, billing_interval, 1) - 1,
               cancellation_requested_at = NULL, cancellation_reason = NULL,
               updated_at = now(), version = version + 1
         WHERE id = a.id RETURNING * INTO a;
        v_evenements := jsonb_build_array(saas_consigner(a, 'activated', v_avant, 'active', p_motif, NULL, p_acteur));

    ELSIF p_transition = 'suspend' AND a.status IN ('trial', 'active', 'past_due') THEN
        v_suspendu := saas_suspendre_etablissement(a.tenant_id, false);
        UPDATE saas_subscriptions
           SET status = 'suspended', suspension_cause = 'decision', grace_until = NULL,
               tenant_suspended_at = v_suspendu, updated_at = now(), version = version + 1
         WHERE id = a.id RETURNING * INTO a;
        v_evenements := jsonb_build_array(saas_consigner(a, 'suspended', v_avant, 'suspended', p_motif,
            jsonb_build_object('tenant_suspended', v_suspendu IS NOT NULL), p_acteur));

    ELSIF p_transition = 'reactivate' AND a.status = 'suspended' THEN
        v_suspendu := a.tenant_suspended_at;
        a := saas_lever_suspension(a.id);
        v_retabli := v_suspendu IS NOT NULL AND saas_retablir_etablissement(a.tenant_id, v_suspendu);
        v_evenements := jsonb_build_array(saas_consigner(a, 'reactivated', v_avant, a.status, p_motif,
            jsonb_build_object('tenant_restored', v_retabli), p_acteur));

    ELSIF p_transition = 'cancel' AND a.status IN ('trial', 'active', 'past_due', 'suspended') THEN
        IF p_immediat OR a.status = 'suspended' THEN
            v_suspendu := coalesce(saas_suspendre_etablissement(a.tenant_id, false), a.tenant_suspended_at);
            UPDATE saas_subscriptions
               SET status = 'cancelled', ended_at = now(), grace_until = NULL, suspension_cause = NULL,
                   cancellation_requested_at = coalesce(cancellation_requested_at, now()),
                   cancellation_reason = p_motif, tenant_suspended_at = v_suspendu,
                   updated_at = now(), version = version + 1
             WHERE id = a.id RETURNING * INTO a;
            v_evenements := jsonb_build_array(saas_consigner(a, 'cancelled', v_avant, 'cancelled', p_motif,
                jsonb_build_object('tenant_suspended', v_suspendu IS NOT NULL), p_acteur));
        ELSIF a.cancellation_requested_at IS NOT NULL THEN
            PERFORM saas_refuser('SA409', 'CANCELLATION_ALREADY_REQUESTED',
                'La résiliation est déjà programmée à la fin de la période.');
        ELSE
            UPDATE saas_subscriptions
               SET cancellation_requested_at = now(), cancellation_reason = p_motif,
                   updated_at = now(), version = version + 1
             WHERE id = a.id RETURNING * INTO a;
            v_evenements := jsonb_build_array(saas_consigner(a, 'cancellation_requested', v_avant, a.status, p_motif,
                jsonb_build_object('period_end', a.current_period_end), p_acteur));
        END IF;

    ELSIF p_transition = 'resume' AND a.status IN ('trial', 'active', 'past_due')
          AND a.cancellation_requested_at IS NOT NULL THEN
        UPDATE saas_subscriptions
           SET cancellation_requested_at = NULL, cancellation_reason = NULL,
               updated_at = now(), version = version + 1
         WHERE id = a.id RETURNING * INTO a;
        v_evenements := jsonb_build_array(saas_consigner(a, 'cancellation_withdrawn', v_avant, a.status, p_motif,
            NULL, p_acteur));
    ELSE
        PERFORM saas_refuser('SA409', 'SUBSCRIPTION_STATE_INVALID',
            'Cet abonnement ne peut pas passer à cet état depuis son état actuel.');
    END IF;
    v_evenements := v_evenements || saas_appliquer_echeance(a.id);
    RETURN jsonb_build_object('subscription', saas_lire_abonnement(p_acteur, a.id), 'events', v_evenements);
END;
$$;

-- L'abonnement suit l'établissement, quel que soit le chemin du changement
-- (US-05-02) : archivé, il n'a plus d'abonnement en cours ; réactivé par la
-- plateforme, son abonnement suspendu reprend, et un retard restant ouvre un
-- nouveau délai de grâce à la prochaine échéance.
CREATE FUNCTION saas_suivre_etablissement()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    a        saas_subscriptions;
    v_avant  text;
    v_acteur uuid := nullif(current_setting('app.user_id', true), '')::uuid;
BEGIN
    SELECT * INTO a FROM saas_subscriptions
     WHERE tenant_id = NEW.id AND status NOT IN ('cancelled', 'expired') FOR UPDATE;
    IF NOT FOUND THEN RETURN NULL; END IF;
    v_avant := a.status;
    IF NEW.status = 'archived' THEN
        UPDATE saas_subscriptions
           SET status = 'cancelled', ended_at = now(), grace_until = NULL, suspension_cause = NULL,
               cancellation_requested_at = coalesce(cancellation_requested_at, now()),
               cancellation_reason = 'Établissement archivé', updated_at = now(), version = version + 1
         WHERE id = a.id RETURNING * INTO a;
        PERFORM saas_consigner(a, 'cancelled', v_avant, 'cancelled', 'Établissement archivé', NULL, v_acteur);
    ELSIF v_avant = 'suspended' THEN
        a := saas_lever_suspension(a.id);
        PERFORM saas_consigner(a, 'reactivated', v_avant, a.status, 'Établissement réactivé', NULL, v_acteur);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER tenants_suivre_abonnement AFTER UPDATE OF status ON tenants
    FOR EACH ROW WHEN ((NEW.status = 'archived' AND OLD.status <> 'archived')
                       OR (NEW.status = 'active' AND OLD.status = 'suspended'))
    EXECUTE FUNCTION saas_suivre_etablissement();

-- ---------------------------------------------------------------------------
-- 8. Factures, règlements, avoirs et taux
-- ---------------------------------------------------------------------------

CREATE FUNCTION saas_lister_factures(
    p_acteur uuid, p_statut text, p_retard boolean, p_etablissement uuid, p_recherche text,
    p_limite bigint, p_decalage bigint
)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour date := saas_aujourdhui();
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.read', 'saas.billing.manage');
    RETURN (
        WITH filtres AS (
            SELECT f, count(*) OVER () AS total
              FROM saas_invoices f
             WHERE (p_statut IS NULL OR f.status = p_statut)
               AND (NOT coalesce(p_retard, false) OR (f.status IN ('issued', 'partially_paid')
                                                      AND f.due_date < v_jour))
               AND (p_etablissement IS NULL OR f.tenant_id = p_etablissement)
               AND (p_recherche IS NULL OR strpos(saas_sans_accents(f.number || ' ' || f.customer_name),
                                                  saas_sans_accents(p_recherche)) > 0)
             ORDER BY f.issue_date DESC, f.number DESC
             LIMIT p_limite OFFSET p_decalage)
        SELECT jsonb_build_object(
            'items', coalesce((SELECT jsonb_agg(saas_facture_json(x.f)
                                 ORDER BY (x.f).issue_date DESC, (x.f).number DESC) FROM filtres x), '[]'::jsonb),
            'total', coalesce((SELECT max(total) FROM filtres), 0),
            'currency_totals', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                    'currency', d.currency, 'outstanding_minor', d.du, 'overdue_minor', d.retard)
                    ORDER BY d.currency), '[]'::jsonb)
                  FROM (SELECT s.currency, sum(s.balance_minor)::bigint AS du,
                               coalesce(sum(s.balance_minor) FILTER (WHERE s.due_date < v_jour), 0)::bigint AS retard
                          FROM saas_invoices s WHERE s.status IN ('issued', 'partially_paid')
                         GROUP BY s.currency) d)));
END;
$$;

CREATE FUNCTION saas_facture_complete(f saas_invoices)
RETURNS jsonb
LANGUAGE sql STABLE SET search_path = public, pg_temp AS $$
    SELECT saas_facture_json(f) || jsonb_build_object(
        'payments', (SELECT coalesce(jsonb_agg(saas_reglement_json(p) ORDER BY p.created_at), '[]'::jsonb)
                       FROM saas_payments p WHERE p.invoice_id = f.id),
        'credit_notes', (SELECT coalesce(jsonb_agg(saas_avoir_json(c) ORDER BY c.created_at), '[]'::jsonb)
                           FROM saas_credit_notes c WHERE c.invoice_id = f.id));
$$;

CREATE FUNCTION saas_lire_facture(p_acteur uuid, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    f saas_invoices;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.read', 'saas.billing.manage');
    SELECT * INTO f FROM saas_invoices WHERE id = p_id;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cette facture est introuvable.'); END IF;
    -- `settlement` : solde dans l'autre devise au taux en vigueur, calculé ici pour
    -- que l'écran n'ait aucune conversion à faire. Nul sans taux ou sans solde.
    RETURN saas_facture_complete(f) || jsonb_build_object('settlement', (
        SELECT jsonb_build_object(
                   'currency', d.devise,
                   'balance_minor', saas_convertir(f.balance_minor, f.currency, d.devise, r.rate),
                   'exchange_rate', saas_taux_json(r))
          FROM saas_taux_en_vigueur() r,
               (SELECT CASE f.currency WHEN 'USD' THEN 'CDF' ELSE 'USD' END AS devise) d
         WHERE f.balance_minor > 0 AND f.status IN ('issued', 'partially_paid')));
END;
$$;

-- Nouvelle facture pour la période en cours, quand la précédente a été annulée
-- par un avoir ou n'a pas encore été émise.
CREATE FUNCTION saas_emettre_facture(p_acteur uuid, p_abonnement uuid)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    a saas_subscriptions;
    v_evenement jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.manage');
    a := saas_verrouiller(p_abonnement);
    PERFORM saas_exiger_contexte(a.tenant_id);
    IF a.status NOT IN ('active', 'past_due') THEN
        PERFORM saas_refuser('SA409', 'SUBSCRIPTION_NOT_BILLABLE',
            'Seul un abonnement actif ou en retard peut être facturé.');
    END IF;
    IF a.price_minor = 0 THEN
        PERFORM saas_refuser('SA422', 'PLAN_FREE', 'Cette offre est gratuite : aucune facture n''est due.');
    END IF;
    IF EXISTS (SELECT 1 FROM saas_invoices f WHERE f.subscription_id = a.id
                  AND f.period_start = a.current_period_start AND f.status <> 'void') THEN
        PERFORM saas_refuser('SA409', 'INVOICE_ALREADY_ISSUED', 'La période en cours est déjà facturée.');
    END IF;
    v_evenement := saas_creer_facture(a, p_acteur);
    RETURN jsonb_build_object('events', jsonb_build_array(v_evenement),
        'invoice', saas_lire_facture(p_acteur, (v_evenement -> 'invoice' ->> 'id')::uuid));
END;
$$;

CREATE FUNCTION saas_statut_facture(p_montant bigint, p_avoirs bigint, p_paye bigint)
RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = public, pg_temp AS $$
    SELECT CASE WHEN p_paye = 0 AND p_avoirs = p_montant THEN 'void'
                WHEN p_paye + p_avoirs >= p_montant THEN 'paid'
                WHEN p_paye > 0 THEN 'partially_paid' ELSE 'issued' END;
$$;

-- Enregistre un règlement une seule fois par clé d'idempotence. Le verrou sur
-- la facture sérialise deux envois simultanés : le second relit le premier.
CREATE FUNCTION saas_encaisser(
    p_acteur uuid, p_facture uuid, p_montant bigint, p_devise text, p_taux uuid,
    p_mode text, p_reference text, p_date date, p_cle text
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_jour       date := saas_aujourdhui();
    f            saas_invoices;
    r            saas_exchange_rates;
    p            saas_payments;
    v_impute     bigint;
    v_evenements jsonb := '[]'::jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.manage');
    SELECT * INTO f FROM saas_invoices WHERE id = p_facture FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cette facture est introuvable.'); END IF;
    PERFORM saas_exiger_contexte(f.tenant_id);
    SELECT * INTO p FROM saas_payments WHERE idempotency_key = p_cle;
    IF FOUND THEN
        IF (p.invoice_id, p.amount_minor, p.currency, p.method, p.paid_on, p.recorded_by)
               = (p_facture, p_montant, p_devise, p_mode, p_date, p_acteur)
           AND p.reference IS NOT DISTINCT FROM p_reference THEN
            RETURN jsonb_build_object('replayed', true, 'payment', saas_reglement_json(p),
                                      'invoice', saas_facture_complete(f), 'events', v_evenements);
        END IF;
        PERFORM saas_refuser('SA409', 'IDEMPOTENCY_KEY_REUSED',
            'Cette clé d''idempotence a déjà servi à une autre opération.');
    END IF;
    IF f.status IN ('paid', 'void') THEN
        PERFORM saas_refuser('SA409', 'INVOICE_CLOSED', CASE f.status
            WHEN 'paid' THEN 'Cette facture est déjà réglée.' ELSE 'Cette facture est annulée.' END);
    END IF;
    IF p_date > v_jour THEN
        PERFORM saas_refuser('SA422', 'PAYMENT_DATE_INVALID', 'La date du règlement ne peut pas être future.');
    END IF;
    IF p_devise <> f.currency THEN
        SELECT * INTO r FROM saas_taux_en_vigueur();
        IF NOT FOUND THEN
            PERFORM saas_refuser('SA422', 'RATE_MISSING', 'Saisissez d''abord un taux de change de la plateforme.');
        END IF;
        IF p_taux IS DISTINCT FROM r.id THEN
            PERFORM saas_refuser('SA409', 'RATE_OUTDATED',
                'Le taux de change a changé. Vérifiez le nouveau montant avant d''enregistrer.');
        END IF;
    END IF;
    v_impute := saas_convertir(p_montant, p_devise, f.currency, r.rate);
    IF v_impute < 1 THEN
        PERFORM saas_refuser('SA422', 'PAYMENT_TOO_SMALL', 'Ce montant est inférieur à la plus petite unité de la facture.');
    END IF;
    IF v_impute > f.balance_minor THEN
        PERFORM saas_refuser('SA422', 'PAYMENT_EXCEEDS_BALANCE', 'Ce montant dépasse le solde de la facture.');
    END IF;
    INSERT INTO saas_payments (id, receipt_number, invoice_id, tenant_id, amount_minor, currency,
                               invoice_amount_minor, exchange_rate_id, exchange_rate, method, reference,
                               paid_on, idempotency_key, recorded_by)
    VALUES (gen_random_uuid(), saas_prochain_numero('receipt', extract(year FROM v_jour)::integer),
            f.id, f.tenant_id, p_montant, p_devise, v_impute, r.id, r.rate, p_mode, p_reference,
            p_date, p_cle, p_acteur)
    RETURNING * INTO p;
    UPDATE saas_invoices
       SET paid_minor = paid_minor + v_impute,
           status = saas_statut_facture(amount_minor, credited_minor, paid_minor + v_impute),
           paid_at = CASE WHEN paid_minor + v_impute + credited_minor >= amount_minor THEN now() END,
           updated_at = now(), version = version + 1
     WHERE id = f.id
    RETURNING * INTO f;
    IF f.status = 'paid' THEN
        v_evenements := saas_regulariser(f.subscription_id, p_acteur);
    END IF;
    RETURN jsonb_build_object('replayed', false, 'payment', saas_reglement_json(p),
                              'invoice', saas_facture_complete(f), 'events', v_evenements);
END;
$$;

-- Seule correction d'une facture émise : un avoir motivé et numéroté.
CREATE FUNCTION saas_emettre_avoir(p_acteur uuid, p_facture uuid, p_montant bigint, p_motif text, p_cle text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    f            saas_invoices;
    c            saas_credit_notes;
    v_evenements jsonb := '[]'::jsonb;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.manage');
    SELECT * INTO f FROM saas_invoices WHERE id = p_facture FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cette facture est introuvable.'); END IF;
    PERFORM saas_exiger_contexte(f.tenant_id);
    SELECT * INTO c FROM saas_credit_notes WHERE idempotency_key = p_cle;
    IF FOUND THEN
        IF (c.invoice_id, c.amount_minor, c.reason, c.issued_by) = (p_facture, p_montant, p_motif, p_acteur) THEN
            RETURN jsonb_build_object('replayed', true, 'credit_note', saas_avoir_json(c),
                                      'invoice', saas_facture_complete(f), 'events', v_evenements);
        END IF;
        PERFORM saas_refuser('SA409', 'IDEMPOTENCY_KEY_REUSED',
            'Cette clé d''idempotence a déjà servi à une autre opération.');
    END IF;
    IF f.credited_minor + p_montant > f.amount_minor THEN
        PERFORM saas_refuser('SA422', 'CREDIT_EXCEEDS_INVOICE',
            'Le total des avoirs ne peut pas dépasser le montant de la facture.');
    END IF;
    INSERT INTO saas_credit_notes (id, number, invoice_id, tenant_id, amount_minor, currency, reason,
                                   idempotency_key, issued_by)
    VALUES (gen_random_uuid(),
            saas_prochain_numero('credit_note', extract(year FROM saas_aujourdhui())::integer),
            f.id, f.tenant_id, p_montant, f.currency, p_motif, p_cle, p_acteur)
    RETURNING * INTO c;
    UPDATE saas_invoices
       SET credited_minor = credited_minor + p_montant,
           status = saas_statut_facture(amount_minor, credited_minor + p_montant, paid_minor),
           paid_at = CASE WHEN saas_statut_facture(amount_minor, credited_minor + p_montant, paid_minor) = 'paid'
                          THEN coalesce(paid_at, now()) END,
           updated_at = now(), version = version + 1
     WHERE id = f.id
    RETURNING * INTO f;
    IF f.status IN ('paid', 'void') THEN
        v_evenements := saas_regulariser(f.subscription_id, p_acteur);
    END IF;
    RETURN jsonb_build_object('replayed', false, 'credit_note', saas_avoir_json(c),
                              'invoice', saas_facture_complete(f), 'events', v_evenements);
END;
$$;

CREATE FUNCTION saas_lister_taux(p_acteur uuid)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.read', 'saas.billing.manage');
    RETURN jsonb_build_object(
        'current', (SELECT saas_taux_json(r) FROM saas_taux_en_vigueur() r),
        'items', (SELECT coalesce(jsonb_agg(saas_taux_json(r) ORDER BY r.effective_at DESC), '[]'::jsonb)
                    FROM (SELECT * FROM saas_exchange_rates ORDER BY effective_at DESC LIMIT 50) r));
END;
$$;

CREATE FUNCTION saas_saisir_taux(p_acteur uuid, p_taux numeric, p_effet timestamptz, p_source text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    r saas_exchange_rates;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.billing.manage');
    INSERT INTO saas_exchange_rates (id, rate, effective_at, source, entered_by)
    VALUES (gen_random_uuid(), p_taux, coalesce(p_effet, now()), p_source, p_acteur)
    RETURNING * INTO r;
    RETURN saas_taux_json(r);
END;
$$;

-- ---------------------------------------------------------------------------
-- 9. Côté établissement : lecture de son propre abonnement
-- ---------------------------------------------------------------------------

-- L'abonnement en cours, sinon le dernier terminé ; nul si aucun.
CREATE FUNCTION saas_abonnement_etablissement()
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT saas_abonnement_json(a) - 'cancellation_reason' - 'suspension_cause'
           || jsonb_build_object('student_count',
                  saas_compter_eleves(current_setting('app.tenant_id')::uuid), 'student_count_at', now(),
              'module_details', (SELECT jsonb_agg(jsonb_build_object('code', m.code, 'name', m.name,
                        'description', m.description, 'included', m.core OR EXISTS (
                            SELECT 1 FROM saas_subscription_modules x
                             WHERE x.subscription_id = a.id AND x.module_code = m.code))
                        ORDER BY m.position) FROM saas_modules m))
      FROM saas_subscriptions a
     WHERE a.tenant_id = current_setting('app.tenant_id')::uuid
     ORDER BY (a.status IN ('cancelled', 'expired')), a.created_at DESC
     LIMIT 1;
$$;

CREATE FUNCTION saas_factures_etablissement(p_limite bigint, p_decalage bigint)
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object(
        'items', coalesce((SELECT jsonb_agg(saas_facture_complete(f) ORDER BY f.issue_date DESC, f.number DESC)
                             FROM (SELECT * FROM saas_invoices
                                    WHERE tenant_id = current_setting('app.tenant_id')::uuid
                                    ORDER BY issue_date DESC, number DESC
                                    LIMIT p_limite OFFSET p_decalage) f), '[]'::jsonb),
        'total', (SELECT count(*) FROM saas_invoices WHERE tenant_id = current_setting('app.tenant_id')::uuid));
$$;

-- Sans abonnement en cours, aucun module n'est fermé : la restriction vient
-- d'un contrat, pas de son absence.
CREATE FUNCTION saas_module_ouvert(p_etablissement uuid, p_module text)
RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT coalesce((
        SELECT m.core OR EXISTS (SELECT 1 FROM saas_subscription_modules x
                                  WHERE x.subscription_id = a.id AND x.module_code = m.code)
          FROM saas_subscriptions a, saas_modules m
         WHERE a.tenant_id = p_etablissement AND a.status NOT IN ('cancelled', 'expired')
           AND m.code = p_module), true);
$$;

CREATE FUNCTION saas_modules_etablissement()
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object('modules', jsonb_agg(m.code ORDER BY m.position))
      FROM saas_modules m
     WHERE saas_module_ouvert(current_setting('app.tenant_id')::uuid, m.code);
$$;

-- ---------------------------------------------------------------------------
-- 10. Accès support
-- ---------------------------------------------------------------------------

CREATE FUNCTION support_demander_acces(
    p_acteur uuid, p_etablissement uuid, p_motif text, p_ticket text, p_duree integer
)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_etat text;
    g      support_access_grants;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.support.access');
    PERFORM saas_exiger_contexte(p_etablissement);
    SELECT status INTO v_etat FROM tenants WHERE id = p_etablissement;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet établissement est introuvable.'); END IF;
    IF v_etat <> 'active' THEN
        PERFORM saas_refuser('SA409', 'TENANT_INACTIVE',
            'Cet établissement n''est pas actif : personne ne pourrait autoriser l''accès.');
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended('support:' || p_acteur || ':' || p_etablissement, 0));
    IF EXISTS (SELECT 1 FROM support_access_grants x
                WHERE x.tenant_id = p_etablissement AND x.agent_user_id = p_acteur
                  AND support_etat(x) IN ('requested', 'active')) THEN
        PERFORM saas_refuser('SA409', 'SUPPORT_ACCESS_PENDING',
            'Vous avez déjà une demande ou un accès en cours pour cet établissement.');
    END IF;
    INSERT INTO support_access_grants (id, tenant_id, agent_user_id, ticket, reason, duration_minutes,
                                       request_expires_at)
    VALUES (gen_random_uuid(), p_etablissement, p_acteur, p_ticket, p_motif, p_duree,
            now() + interval '7 days')
    RETURNING * INTO g;
    RETURN support_acces_json(g);
END;
$$;

CREATE FUNCTION support_lister_acces(p_acteur uuid, p_statut text, p_limite bigint, p_decalage bigint)
RETURNS jsonb
LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.support.access');
    RETURN (
        WITH filtres AS (
            SELECT g, count(*) OVER () AS total FROM support_access_grants g
             WHERE p_statut IS NULL OR support_etat(g) = p_statut
             ORDER BY g.requested_at DESC, g.id LIMIT p_limite OFFSET p_decalage)
        SELECT jsonb_build_object(
            'items', coalesce((SELECT jsonb_agg(support_acces_json(f.g)
                                      || jsonb_build_object('mine', (f.g).agent_user_id = p_acteur)
                                      ORDER BY (f.g).requested_at DESC) FROM filtres f), '[]'::jsonb),
            'total', coalesce((SELECT max(total) FROM filtres), 0)));
END;
$$;

-- L'agent retire sa demande ou rend son accès avant l'heure.
CREATE FUNCTION support_cloturer_acces(p_acteur uuid, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    g support_access_grants;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.support.access');
    SELECT * INTO g FROM support_access_grants WHERE id = p_id AND agent_user_id = p_acteur FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet accès support est introuvable.'); END IF;
    PERFORM saas_exiger_contexte(g.tenant_id);
    IF support_etat(g) NOT IN ('requested', 'active') THEN
        PERFORM saas_refuser('SA409', 'SUPPORT_ACCESS_CLOSED', 'Cet accès support est déjà terminé.');
    END IF;
    UPDATE support_access_grants
       SET status = 'revoked', revoked_by = p_acteur, revoked_at = now(),
           revocation_reason = 'Clôturé par le support'
     WHERE id = g.id RETURNING * INTO g;
    RETURN support_acces_json(g);
END;
$$;

-- Contrôle unique d'un accès : à appeler avant toute lecture faite au titre du
-- support. `p_acteur` doit être l'agent autorisé, l'accès en cours.
CREATE FUNCTION support_acces_valide(p_id uuid, p_acteur uuid, p_etablissement uuid)
RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT EXISTS (
        SELECT 1 FROM support_access_grants g JOIN tenants t ON t.id = g.tenant_id
         WHERE g.id = p_id AND g.agent_user_id = p_acteur AND g.tenant_id = p_etablissement
           AND g.status = 'granted' AND now() >= g.starts_at AND now() < g.expires_at
           AND t.status = 'active'
           AND EXISTS (SELECT 1 FROM iam_permissions_globales_utilisateur(p_acteur) p
                        WHERE p.permission_code = 'saas.support.access'));
$$;

CREATE FUNCTION support_utiliser_acces(p_acteur uuid, p_id uuid)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    g support_access_grants;
BEGIN
    PERFORM saas_exiger(p_acteur, 'saas.support.access');
    SELECT * INTO g FROM support_access_grants WHERE id = p_id AND agent_user_id = p_acteur FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet accès support est introuvable.'); END IF;
    PERFORM saas_exiger_contexte(g.tenant_id);
    IF NOT support_acces_valide(g.id, p_acteur, g.tenant_id) THEN
        PERFORM saas_refuser('SA403', 'SUPPORT_ACCESS_INACTIVE',
            'Aucun accès en cours : l''établissement ne l''a pas autorisé, l''a révoqué, ou sa durée est écoulée.');
    END IF;
    UPDATE support_access_grants SET use_count = use_count + 1, last_used_at = now()
     WHERE id = g.id RETURNING * INTO g;
    RETURN support_acces_json(g);
END;
$$;

CREATE FUNCTION support_acces_etablissement()
RETURNS jsonb
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT jsonb_build_object('items', coalesce(jsonb_agg(support_acces_json(g) ORDER BY g.requested_at DESC),
                                                '[]'::jsonb))
      FROM (SELECT * FROM support_access_grants
             WHERE tenant_id = current_setting('app.tenant_id')::uuid
             ORDER BY requested_at DESC LIMIT 100) g;
$$;

CREATE FUNCTION support_decider_acces(p_acteur uuid, p_id uuid, p_accepter boolean, p_note text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    g support_access_grants;
BEGIN
    IF NOT support_membre_habilite(p_acteur) THEN
        PERFORM saas_refuser('SA403', 'FORBIDDEN', 'Vous n''avez pas la permission requise pour cette action.');
    END IF;
    SELECT * INTO g FROM support_access_grants
     WHERE id = p_id AND tenant_id = current_setting('app.tenant_id')::uuid FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet accès support est introuvable.'); END IF;
    IF support_etat(g) <> 'requested' THEN
        PERFORM saas_refuser('SA409', 'SUPPORT_REQUEST_CLOSED', 'Cette demande n''est plus en attente.');
    END IF;
    IF p_acteur = g.agent_user_id THEN
        PERFORM saas_refuser('SA403', 'SUPPORT_SELF_APPROVAL',
            'Vous ne pouvez pas autoriser votre propre demande d''accès.');
    END IF;
    UPDATE support_access_grants
       SET status = CASE WHEN p_accepter THEN 'granted' ELSE 'refused' END,
           decided_by = p_acteur, decided_at = now(), decision_note = p_note,
           starts_at = CASE WHEN p_accepter THEN now() END,
           expires_at = CASE WHEN p_accepter THEN now() + make_interval(mins => duration_minutes) END
     WHERE id = g.id RETURNING * INTO g;
    RETURN support_acces_json(g);
END;
$$;

CREATE FUNCTION support_revoquer_acces(p_acteur uuid, p_id uuid, p_motif text)
RETURNS jsonb
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    g support_access_grants;
BEGIN
    IF NOT support_membre_habilite(p_acteur) THEN
        PERFORM saas_refuser('SA403', 'FORBIDDEN', 'Vous n''avez pas la permission requise pour cette action.');
    END IF;
    SELECT * INTO g FROM support_access_grants
     WHERE id = p_id AND tenant_id = current_setting('app.tenant_id')::uuid FOR UPDATE;
    IF NOT FOUND THEN PERFORM saas_introuvable('Cet accès support est introuvable.'); END IF;
    IF support_etat(g) <> 'active' THEN
        PERFORM saas_refuser('SA409', 'SUPPORT_ACCESS_CLOSED', 'Cet accès support est déjà terminé.');
    END IF;
    UPDATE support_access_grants
       SET status = 'revoked', revoked_by = p_acteur, revoked_at = now(), revocation_reason = p_motif
     WHERE id = g.id RETURNING * INTO g;
    RETURN support_acces_json(g);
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
        'saas_modules', 'saas_plans', 'saas_plan_modules', 'saas_subscriptions',
        'saas_subscription_modules', 'saas_subscription_events', 'saas_document_sequences',
        'saas_invoices', 'saas_exchange_rates', 'saas_payments', 'saas_credit_notes',
        'support_access_grants'] LOOP
        EXECUTE format('REVOKE ALL ON TABLE %I FROM PUBLIC, app_rw', v_table);
    END LOOP;
    FOR v_fonction IN
        SELECT p.oid::regprocedure FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public' AND (p.proname ~ '^saas_' OR p.proname ~ '^support_') LOOP
        EXECUTE format('REVOKE ALL ON FUNCTION %s FROM PUBLIC, app_rw', v_fonction);
    END LOOP;
    -- Seules ces fonctions sont appelables ; toutes sont SECURITY DEFINER.
    FOR v_fonction IN
        SELECT p.oid::regprocedure FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public' AND p.proname IN (
            'saas_lister_plans', 'saas_enregistrer_plan', 'saas_appliquer_echeance',
            'saas_abonnements_a_traiter', 'saas_etablissement_concerne', 'saas_lister_abonnements',
            'saas_etablissements_sans_abonnement', 'saas_lire_abonnement', 'saas_souscrire',
            'saas_changer_plan', 'saas_definir_modules', 'saas_transitionner_abonnement',
            'saas_lister_factures', 'saas_lire_facture', 'saas_emettre_facture', 'saas_encaisser',
            'saas_emettre_avoir', 'saas_lister_taux', 'saas_saisir_taux', 'saas_abonnement_etablissement',
            'saas_factures_etablissement', 'saas_module_ouvert', 'saas_modules_etablissement',
            'support_demander_acces', 'support_lister_acces', 'support_cloturer_acces',
            'support_acces_valide', 'support_utiliser_acces', 'support_acces_etablissement',
            'support_decider_acces', 'support_revoquer_acces') LOOP
        EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO app_rw', v_fonction);
    END LOOP;
END;
$$;
