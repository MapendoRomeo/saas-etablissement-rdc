-- Migration 0062 (US-16-03, US-21-07, US-22-07) : téléphones inscrits aux
-- notifications, un envoi par téléphone, et les mesures de ces envois.
--
-- Le jeton remis par Firebase ou par Apple permet d'écrire à un téléphone : c'est
-- un secret. Il n'est gardé que tant qu'il sert, puis effacé ; son empreinte suffit
-- à reconnaître un téléphone qui revient.

CREATE TABLE device_tokens (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    user_id         uuid        NOT NULL REFERENCES users (id),
    -- Session ouverte sur ce téléphone : quand elle se ferme, plus rien n'arrive.
    session_id      uuid        NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    platform        text        NOT NULL,
    environment     text        NOT NULL DEFAULT 'production',
    token           text,
    token_hash      text        NOT NULL,
    device_name     text,
    registered_at   timestamptz NOT NULL DEFAULT now(),
    disabled_at     timestamptz,
    disabled_reason text,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT device_tokens_unique UNIQUE (tenant_id, user_id, token_hash),
    CONSTRAINT device_tokens_platform_check CHECK (platform IN ('android', 'ios')),
    -- Seul Apple sépare les applications d'essai de celles de l'App Store.
    CONSTRAINT device_tokens_environment_check
        CHECK (environment = 'production' OR (environment = 'sandbox' AND platform = 'ios')),
    CONSTRAINT device_tokens_hash_check CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT device_tokens_name_check CHECK (char_length(device_name) BETWEEN 1 AND 100),
    -- replaced : le téléphone a reçu un nouveau jeton ; moved : il sert un autre
    -- compte ou une autre école ; removed : retiré par son propriétaire ;
    -- rejected : refusé par le fournisseur (application désinstallée).
    CONSTRAINT device_tokens_reason_check CHECK (disabled_reason IN
        ('replaced', 'moved', 'removed', 'session_closed', 'rejected')),
    CONSTRAINT device_tokens_etat_check CHECK (
        (disabled_at IS NULL) = (token IS NOT NULL)
        AND (disabled_at IS NULL) = (disabled_reason IS NULL))
);
-- Un jeton n'a qu'un compte, toutes écoles confondues, et une session qu'un
-- téléphone. L'index porte sur l'empreinte : un jeton est trop long pour un index.
CREATE UNIQUE INDEX device_tokens_un_seul_compte
    ON device_tokens (token_hash) WHERE disabled_at IS NULL;
CREATE UNIQUE INDEX device_tokens_un_par_session
    ON device_tokens (session_id) WHERE disabled_at IS NULL;
CREATE INDEX device_tokens_refuses_idx
    ON device_tokens (disabled_at) WHERE disabled_reason = 'rejected';
SELECT isoler_table('device_tokens');

-- Un envoi par notification et par téléphone : la contrainte d'unicité empêche une
-- reprise de renvoyer un message déjà parti.
CREATE TABLE push_deliveries (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    notification_id uuid        NOT NULL,
    device_id       uuid        NOT NULL,
    status          text        NOT NULL DEFAULT 'pending',
    attempts        integer     NOT NULL DEFAULT 0,
    last_error      text,
    sent_at         timestamptz,
    opened_at       timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT push_deliveries_notification_fk FOREIGN KEY (tenant_id, notification_id)
        REFERENCES notifications (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT push_deliveries_device_fk FOREIGN KEY (tenant_id, device_id)
        REFERENCES device_tokens (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT push_deliveries_unique UNIQUE (tenant_id, notification_id, device_id),
    CONSTRAINT push_deliveries_status_check CHECK (status IN ('pending', 'sent', 'failed')),
    CONSTRAINT push_deliveries_sent_check CHECK ((status = 'sent') = (sent_at IS NOT NULL)),
    CONSTRAINT push_deliveries_opened_check CHECK (opened_at IS NULL OR status = 'sent')
);
CREATE INDEX push_deliveries_telephone_idx ON push_deliveries (tenant_id, device_id);
CREATE INDEX push_deliveries_recentes_idx ON push_deliveries (created_at);
SELECT isoler_table('push_deliveries');

-- Une session se ferme par bien des chemins : déconnexion, changement d'école, mot
-- de passe réinitialisé, membre retiré, école suspendue. Un déclencheur les couvre
-- tous, y compris ceux qui viendront.
CREATE FUNCTION sessions_retirer_telephone()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    UPDATE device_tokens
       SET token = NULL, disabled_at = now(), disabled_reason = 'session_closed'
     WHERE session_id = NEW.id AND disabled_at IS NULL;
    RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION sessions_retirer_telephone() FROM PUBLIC;
CREATE TRIGGER sessions_fermees_sans_telephone
    AFTER UPDATE OF status ON sessions
    FOR EACH ROW WHEN (OLD.status = 'active' AND NEW.status <> 'active')
    EXECUTE FUNCTION sessions_retirer_telephone();

-- Une session échue ne change pas d'état : le déclencheur ne la voit pas. Le worker
-- efface chaque heure les jetons restés derrière elle.
CREATE FUNCTION telephones_retirer_echus()
RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = public, pg_temp AS $$
    WITH retires AS (
        UPDATE device_tokens d
           SET token = NULL, disabled_at = now(), disabled_reason = 'session_closed'
          FROM sessions s
         WHERE s.id = d.session_id AND s.expires_at <= now() AND d.disabled_at IS NULL
        RETURNING 1)
    SELECT count(*) FROM retires;
$$;

-- Avant d'inscrire un téléphone : sa session doit être encore ouverte, et son jeton
-- quitte tout autre compte ou école. `app_rw` ne voit ni les sessions, ni les
-- autres établissements. Rend `false` si la session vient d'être fermée.
CREATE FUNCTION telephone_preparer(p_session uuid, p_empreinte text)
RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
    v_ecole  uuid := current_setting('app.tenant_id')::uuid;
    v_compte uuid;
BEGIN
    -- Une autre inscription de cette session attend son tour ; une fermeture
    -- simultanée attend la fin de celle-ci, puis la défait.
    SELECT s.user_id INTO v_compte FROM sessions s
     WHERE s.id = p_session AND s.tenant_id = v_ecole AND s.status = 'active'
       FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    -- Deux inscriptions du même jeton passent l'une après l'autre.
    PERFORM pg_advisory_xact_lock(hashtextextended(p_empreinte, 0));
    UPDATE device_tokens
       SET token = NULL, disabled_at = now(), disabled_reason = 'moved'
     WHERE token_hash = p_empreinte AND disabled_at IS NULL
       AND (tenant_id <> v_ecole OR user_id <> v_compte);
    RETURN true;
END;
$$;

-- Téléphones à prévenir pour une notification de l'établissement courant : session
-- ouverte et non échue, membre et compte actifs, comme pour lire la notification.
CREATE FUNCTION notification_telephones(p_notification uuid)
RETURNS TABLE (id uuid, platform text, sandbox boolean, token text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT d.id, d.platform, d.environment = 'sandbox', d.token
      FROM notifications n
      JOIN device_tokens d
        ON d.tenant_id = n.tenant_id AND d.user_id = n.recipient_user_id AND d.disabled_at IS NULL
      JOIN sessions s
        ON s.id = d.session_id AND s.tenant_id = d.tenant_id AND s.user_id = d.user_id
       AND s.status = 'active' AND s.expires_at > now()
      JOIN tenant_memberships m
        ON m.tenant_id = s.tenant_id AND m.id = s.membership_id AND m.status = 'active'
      JOIN users u ON u.id = d.user_id AND u.status = 'active'
     WHERE n.tenant_id = current_setting('app.tenant_id')::uuid AND n.id = p_notification
     ORDER BY d.registered_at DESC
     LIMIT 20;
$$;

-- École d'une notification reçue par ce compte dans un autre de ses établissements :
-- le téléphone peut alors proposer d'en changer. Vide pour toute autre personne.
CREATE FUNCTION notification_autre_ecole(p_notification uuid, p_compte uuid)
RETURNS TABLE (tenant_id uuid, name text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT t.id, t.name
      FROM tenant_memberships m
      JOIN tenants t ON t.id = m.tenant_id AND t.status = 'active'
      JOIN notifications n
        ON n.tenant_id = m.tenant_id AND n.id = p_notification AND n.recipient_user_id = m.user_id
     WHERE m.user_id = p_compte AND m.status = 'active'
       AND m.tenant_id <> current_setting('app.tenant_id')::uuid;
$$;

-- Vingt-quatre dernières heures, toutes écoles réunies : des nombres par plateforme,
-- sans école, ni compte, ni message.
CREATE FUNCTION push_mesures()
RETURNS TABLE (platform text, sent bigint, refused bigint, disabled bigint, opened bigint)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT p.platform, e.sent, e.refused, r.disabled, e.opened
      FROM (VALUES ('android'), ('ios')) AS p (platform)
     CROSS JOIN LATERAL (
        SELECT count(*) FILTER (WHERE l.status = 'sent')   AS sent,
               count(*) FILTER (WHERE l.status = 'failed') AS refused,
               count(l.opened_at)                          AS opened
          FROM push_deliveries l
          JOIN device_tokens d ON d.tenant_id = l.tenant_id AND d.id = l.device_id
         WHERE l.created_at > now() - interval '24 hours' AND d.platform = p.platform) e
     CROSS JOIN LATERAL (
        SELECT count(*) AS disabled
          FROM device_tokens d
         WHERE d.disabled_reason = 'rejected' AND d.disabled_at > now() - interval '24 hours'
           AND d.platform = p.platform) r;
$$;

REVOKE ALL ON FUNCTION telephones_retirer_echus() FROM PUBLIC;
REVOKE ALL ON FUNCTION telephone_preparer(uuid, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION notification_telephones(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION notification_autre_ecole(uuid, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION push_mesures() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION telephones_retirer_echus() TO app_rw;
GRANT EXECUTE ON FUNCTION telephone_preparer(uuid, text) TO app_rw;
GRANT EXECUTE ON FUNCTION notification_telephones(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION notification_autre_ecole(uuid, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION push_mesures() TO app_rw;
