-- Migration 0042 (E-16) : annonces, journal des envois et branchement de la
-- boîte de notifications sur la file d'événements.
--
-- Toute notification déposée produit, dans la même transaction, un événement
-- `notification.created` : aucun module n'a à publier lui-même pour que l'e-mail
-- parte. Le worker décide ensuite des canaux (préférences, type obligatoire).

CREATE TABLE announcements (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    title           text        NOT NULL,
    body            text        NOT NULL,
    link            text,
    class_ids       uuid[]      NOT NULL DEFAULT '{}',
    roles           text[]      NOT NULL DEFAULT '{}',
    recipient_count integer     NOT NULL,
    created_by      uuid        NOT NULL REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT announcements_title_check CHECK (char_length(title) BETWEEN 1 AND 160),
    CONSTRAINT announcements_body_check CHECK (char_length(body) BETWEEN 1 AND 1000),
    CONSTRAINT announcements_link_check CHECK (link IS NULL OR link ~ '^/[^/]'),
    CONSTRAINT announcements_cible_check CHECK (cardinality(class_ids) + cardinality(roles) > 0),
    CONSTRAINT announcements_destinataires_check CHECK (recipient_count > 0)
);
CREATE INDEX announcements_recentes_idx ON announcements (tenant_id, created_at DESC);
SELECT isoler_table('announcements', true);

-- Un envoi par notification et par canal : la contrainte d'unicité rend la
-- reprise d'un événement idempotente. L'adresse du destinataire n'y figure pas.
CREATE TABLE notification_deliveries (
    id              uuid        NOT NULL,
    tenant_id       uuid        NOT NULL REFERENCES tenants (id),
    notification_id uuid        NOT NULL,
    channel         text        NOT NULL,
    status          text        NOT NULL DEFAULT 'pending',
    attempts        integer     NOT NULL DEFAULT 0,
    last_error      text,
    sent_at         timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT notification_deliveries_notification_fk FOREIGN KEY (tenant_id, notification_id)
        REFERENCES notifications (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT notification_deliveries_unique UNIQUE (tenant_id, notification_id, channel),
    CONSTRAINT notification_deliveries_channel_check CHECK (channel IN ('email', 'push')),
    -- pending : à envoyer ou à reprendre ; skipped : canal désactivé, non
    -- configuré ou sans adresse vérifiée ; failed : abandon après huit essais.
    CONSTRAINT notification_deliveries_status_check
        CHECK (status IN ('pending', 'sent', 'skipped', 'failed')),
    CONSTRAINT notification_deliveries_sent_check CHECK ((status = 'sent') = (sent_at IS NOT NULL))
);
SELECT isoler_table('notification_deliveries');

CREATE FUNCTION notifications_publier_envois()
RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
BEGIN
    INSERT INTO outbox_events (id, tenant_id, event_type, payload)
    SELECT gen_random_uuid(), n.tenant_id, 'notification.created',
           jsonb_build_object('notification_id', n.id)
      FROM nouvelles n;
    RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION notifications_publier_envois() FROM PUBLIC;
CREATE TRIGGER notifications_vers_outbox
    AFTER INSERT ON notifications
    REFERENCING NEW TABLE AS nouvelles
    FOR EACH STATEMENT EXECUTE FUNCTION notifications_publier_envois();

-- Adresse d'envoi d'une notification de l'établissement courant : compte actif,
-- membre actif, adresse vérifiée. `app_rw` ne lit pas la table `users`.
CREATE FUNCTION notification_adresse(p_notification uuid)
RETURNS text
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT u.email
      FROM notifications n
      JOIN tenant_memberships m
        ON m.tenant_id = n.tenant_id AND m.user_id = n.recipient_user_id AND m.status = 'active'
      JOIN users u ON u.id = n.recipient_user_id
     WHERE n.tenant_id = current_setting('app.tenant_id')::uuid AND n.id = p_notification
       AND u.status = 'active' AND u.email_verified_at IS NOT NULL;
$$;
REVOKE ALL ON FUNCTION notification_adresse(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION notification_adresse(uuid) TO app_rw;

-- Remet un événement en attente sans consommer de tentative : la dépendance
-- (analyseur, stockage) n'est pas configurée, ce n'est pas un échec.
CREATE FUNCTION outbox_reporter(p_id uuid, p_delai_secondes integer, p_motif text)
RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = public, pg_temp AS $$
    UPDATE outbox_events
       SET status = 'pending', attempts = greatest(attempts - 1, 0),
           last_error = left(p_motif, 500),
           available_at = now() + make_interval(secs => least(greatest(p_delai_secondes, 1), 86400))
     WHERE id = p_id AND status = 'processing';
$$;

-- Les événements traités ne servent plus ; les abandons sont conservés pour
-- l'exploitation.
CREATE FUNCTION outbox_purger(p_jours integer)
RETURNS bigint
LANGUAGE sql SECURITY DEFINER SET search_path = public, pg_temp AS $$
    WITH supprimes AS (
        DELETE FROM outbox_events
         WHERE id IN (SELECT o.id FROM outbox_events o
                       WHERE o.status = 'done'
                         AND o.processed_at < now() - make_interval(days => greatest(p_jours, 1))
                       LIMIT 5000)
        RETURNING 1)
    SELECT count(*) FROM supprimes;
$$;
REVOKE ALL ON FUNCTION outbox_reporter(uuid, integer, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION outbox_purger(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION outbox_reporter(uuid, integer, text) TO app_rw;
GRANT EXECUTE ON FUNCTION outbox_purger(integer) TO app_rw;
