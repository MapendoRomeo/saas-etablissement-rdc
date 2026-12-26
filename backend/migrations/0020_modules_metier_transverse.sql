-- Migration 0020 : outillage transverse des modules métier.
--   * isoler_table : applique à une table métier la RLS forcée, la politique
--     `tenant_isolation` et les privilèges de `app_rw` (US-04-01) ;
--   * idempotency_keys : rejeu sûr des écritures sensibles (architecture § 9.4) ;
--   * numbering_rules / document_sequences : numérotation (US-06-09, DM-INV-029) ;
--   * notifications / notification_preferences : boîte in-app (E-16) ;
--   * outbox_events : événements asynchrones (architecture § 5.5), table de
--     plateforme accessible uniquement par fonctions SECURITY DEFINER.
--
-- btree_gist (extension « trusted » depuis PostgreSQL 13) sert aux contraintes
-- d'exclusion temporelles : périodes, titulaires, contrats, créneaux.

CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE FUNCTION isoler_table(p_table regclass, p_ajout_seul boolean DEFAULT false)
RETURNS void
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
BEGIN
    EXECUTE format('ALTER TABLE %s ENABLE ROW LEVEL SECURITY', p_table);
    EXECUTE format('ALTER TABLE %s FORCE ROW LEVEL SECURITY', p_table);
    EXECUTE format(
        'CREATE POLICY tenant_isolation ON %s
             USING (tenant_id = current_setting(''app.tenant_id'')::uuid)
             WITH CHECK (tenant_id = current_setting(''app.tenant_id'')::uuid)', p_table);
    IF p_ajout_seul THEN
        EXECUTE format('GRANT SELECT, INSERT ON %s TO app_rw', p_table);
    ELSE
        EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON %s TO app_rw', p_table);
    END IF;
END;
$$;
REVOKE ALL ON FUNCTION isoler_table(regclass, boolean) FROM PUBLIC;

-- `tenants` est une table de plateforme sans privilège pour `app_rw` : cette
-- fonction n'expose que l'établissement du contexte courant.
CREATE FUNCTION tenant_courant()
RETURNS TABLE (id uuid, name text, status text, base_currency text, timezone text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT t.id, t.name, t.status, t.base_currency, t.timezone
      FROM tenants t WHERE t.id = current_setting('app.tenant_id')::uuid;
$$;
REVOKE ALL ON FUNCTION tenant_courant() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION tenant_courant() TO app_rw;

CREATE TABLE idempotency_keys (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    scope           text        NOT NULL,
    idempotency_key text        NOT NULL,
    user_id         uuid        NOT NULL REFERENCES users (id),
    request_hash    text        NOT NULL,
    status_code     integer,
    response        jsonb,
    created_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT idempotency_keys_unique UNIQUE (tenant_id, scope, idempotency_key),
    CONSTRAINT idempotency_keys_key_check CHECK (char_length(idempotency_key) BETWEEN 8 AND 128)
);
SELECT isoler_table('idempotency_keys');

CREATE TABLE numbering_rules (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    document_type text        NOT NULL,
    prefix        text        NOT NULL,
    padding       integer     NOT NULL DEFAULT 5,
    per_year      boolean     NOT NULL DEFAULT true,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    version       bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT numbering_rules_type_unique UNIQUE (tenant_id, document_type),
    CONSTRAINT numbering_rules_type_check CHECK (document_type IN
        ('student', 'employee', 'enrollment', 'invoice', 'payment', 'receipt', 'refund',
         'expense', 'report_card', 'payslip')),
    CONSTRAINT numbering_rules_prefix_check CHECK (prefix ~ '^[A-Z0-9]{1,10}$'),
    CONSTRAINT numbering_rules_padding_check CHECK (padding BETWEEN 3 AND 9)
);
SELECT isoler_table('numbering_rules');

CREATE TABLE document_sequences (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    document_type text        NOT NULL,
    year_label    text        NOT NULL DEFAULT '',
    last_number   bigint      NOT NULL DEFAULT 0,
    updated_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT document_sequences_unique UNIQUE (tenant_id, document_type, year_label),
    CONSTRAINT document_sequences_number_check CHECK (last_number >= 0)
);
SELECT isoler_table('document_sequences');

-- Une séquence ne recule jamais (DM-INV-029).
CREATE FUNCTION document_sequences_refuser_recul()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    IF NEW.last_number < OLD.last_number THEN
        RAISE EXCEPTION 'une séquence de numérotation ne recule jamais'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER document_sequences_sans_recul
    BEFORE UPDATE ON document_sequences
    FOR EACH ROW EXECUTE FUNCTION document_sequences_refuser_recul();

-- Numéro suivant, dans la transaction de l'appelant : un ROLLBACK ne laisse pas
-- de trou. `p_annee` est l'année calendaire portée par le numéro.
CREATE FUNCTION prochain_numero(p_tenant uuid, p_type text, p_annee integer)
RETURNS text
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
DECLARE
    v_regle  numbering_rules%ROWTYPE;
    v_label  text;
    v_numero bigint;
BEGIN
    INSERT INTO numbering_rules (id, tenant_id, document_type, prefix, padding, per_year)
    VALUES (gen_random_uuid(), p_tenant, p_type,
            CASE p_type
                WHEN 'student' THEN 'ELV' WHEN 'employee' THEN 'EMP'
                WHEN 'enrollment' THEN 'INS' WHEN 'invoice' THEN 'FAC'
                WHEN 'payment' THEN 'PAI' WHEN 'receipt' THEN 'REC'
                WHEN 'refund' THEN 'RMB' WHEN 'expense' THEN 'DEP'
                WHEN 'report_card' THEN 'BUL' WHEN 'payslip' THEN 'FDP' ELSE 'DOC' END,
            5, p_type <> 'employee')
    ON CONFLICT (tenant_id, document_type) DO NOTHING;
    SELECT * INTO STRICT v_regle FROM numbering_rules
     WHERE tenant_id = p_tenant AND document_type = p_type;
    v_label := CASE WHEN v_regle.per_year THEN p_annee::text ELSE '' END;
    INSERT INTO document_sequences (id, tenant_id, document_type, year_label, last_number)
    VALUES (gen_random_uuid(), p_tenant, p_type, v_label, 1)
    ON CONFLICT (tenant_id, document_type, year_label)
    DO UPDATE SET last_number = document_sequences.last_number + 1, updated_at = now()
    RETURNING last_number INTO v_numero;
    RETURN concat_ws('-', v_regle.prefix, nullif(v_label, ''),
                     lpad(v_numero::text, greatest(v_regle.padding, length(v_numero::text)), '0'));
END;
$$;
REVOKE ALL ON FUNCTION prochain_numero(uuid, text, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION prochain_numero(uuid, text, integer) TO app_rw;

CREATE TABLE notifications (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    recipient_user_id uuid        NOT NULL REFERENCES users (id),
    notification_type text        NOT NULL,
    title             text        NOT NULL,
    body              text        NOT NULL,
    link              text,
    data              jsonb       NOT NULL DEFAULT '{}'::jsonb,
    read_at           timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT notifications_type_check CHECK (notification_type ~ '^[a-z_]+(\.[a-z_]+)+$'),
    CONSTRAINT notifications_title_check CHECK (char_length(title) BETWEEN 1 AND 160),
    CONSTRAINT notifications_body_check CHECK (char_length(body) BETWEEN 1 AND 1000),
    CONSTRAINT notifications_link_check CHECK (link IS NULL OR link ~ '^/[^/]')
);
CREATE INDEX notifications_boite_idx
    ON notifications (tenant_id, recipient_user_id, created_at DESC);
CREATE INDEX notifications_non_lues_idx
    ON notifications (tenant_id, recipient_user_id) WHERE read_at IS NULL;
SELECT isoler_table('notifications');

CREATE TABLE notification_preferences (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    user_id           uuid        NOT NULL REFERENCES users (id),
    notification_type text        NOT NULL,
    in_app            boolean     NOT NULL DEFAULT true,
    email             boolean     NOT NULL DEFAULT true,
    push              boolean     NOT NULL DEFAULT true,
    updated_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT notification_preferences_unique UNIQUE (tenant_id, user_id, notification_type)
);
SELECT isoler_table('notification_preferences');

-- File d'événements : traitée par le worker pour tous les établissements, donc
-- table de plateforme sans privilège direct pour `app_rw`.
CREATE TABLE outbox_events (
    id           uuid PRIMARY KEY,
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    event_type   text        NOT NULL,
    payload      jsonb       NOT NULL,
    status       text        NOT NULL DEFAULT 'pending',
    attempts     integer     NOT NULL DEFAULT 0,
    available_at timestamptz NOT NULL DEFAULT now(),
    occurred_at  timestamptz NOT NULL DEFAULT now(),
    processed_at timestamptz,
    last_error   text,
    CONSTRAINT outbox_events_status_check
        CHECK (status IN ('pending', 'processing', 'done', 'dead'))
);
CREATE INDEX outbox_events_a_traiter_idx
    ON outbox_events (available_at) WHERE status IN ('pending', 'processing');

CREATE FUNCTION outbox_publier(p_type text, p_payload jsonb)
RETURNS uuid
LANGUAGE sql SECURITY DEFINER SET search_path = public, pg_temp AS $$
    INSERT INTO outbox_events (id, tenant_id, event_type, payload)
    VALUES (gen_random_uuid(), current_setting('app.tenant_id')::uuid, p_type, p_payload)
    RETURNING id;
$$;

-- Réclame un lot ; un événement resté « processing » plus de cinq minutes
-- (worker interrompu) redevient éligible.
CREATE FUNCTION outbox_reclamer(p_limite integer)
RETURNS TABLE (id uuid, tenant_id uuid, event_type text, payload jsonb, attempts integer)
LANGUAGE sql SECURITY DEFINER SET search_path = public, pg_temp AS $$
    UPDATE outbox_events e
       SET status = 'processing', attempts = e.attempts + 1,
           available_at = now() + interval '5 minutes'
     WHERE e.id IN (
        SELECT o.id FROM outbox_events o
         WHERE o.status IN ('pending', 'processing') AND o.available_at <= now()
         ORDER BY o.available_at
         LIMIT least(greatest(p_limite, 1), 200)
         FOR UPDATE SKIP LOCKED)
    RETURNING e.id, e.tenant_id, e.event_type, e.payload, e.attempts;
$$;

CREATE FUNCTION outbox_terminer(p_id uuid, p_erreur text)
RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = public, pg_temp AS $$
    UPDATE outbox_events
       SET status = CASE WHEN p_erreur IS NULL THEN 'done'
                         WHEN attempts >= 8 THEN 'dead' ELSE 'pending' END,
           processed_at = CASE WHEN p_erreur IS NULL THEN now() END,
           last_error = left(p_erreur, 500),
           available_at = now() + make_interval(secs => least(3600, 15 * (2 ^ attempts)::integer))
     WHERE id = p_id;
$$;
REVOKE ALL ON FUNCTION outbox_publier(text, jsonb) FROM PUBLIC;
REVOKE ALL ON FUNCTION outbox_reclamer(integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION outbox_terminer(uuid, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION outbox_publier(text, jsonb) TO app_rw;
GRANT EXECUTE ON FUNCTION outbox_reclamer(integer) TO app_rw;
GRANT EXECUTE ON FUNCTION outbox_terminer(uuid, text) TO app_rw;
