-- Migration 0008 (US-02-05) : rotation des jetons de rafraîchissement,
-- détection de réutilisation et révocation de la famille de jetons
-- (FR-AUTH-002, FR-AUTH-009, architecture § 7.2).
--
--   * session_refresh_history : historique des hachages SHA-256 des jetons de
--     rafraîchissement déjà consommés (rotation). Chaque session porte sa
--     propre famille : un jeton présenté qui n'est plus le jeton courant mais
--     figure dans cet historique est une réutilisation, qui révoque toute la
--     session (tous ses jetons d'accès et de rafraîchissement). Seul le
--     hachage est stocké, jamais le jeton brut. Table de plateforme : aucun
--     accès direct pour `app_rw`, uniquement les fonctions `iam_*`.
--   * iam_rafraichir_session : consomme atomiquement un jeton de
--     rafraîchissement courant (session, compte, établissement et appartenance
--     actifs, session non expirée), enregistre son hachage dans l'historique,
--     remplace `sessions.refresh_token_hash` par le nouveau hachage et retourne
--     le contexte de session (version inchangée : les jetons d'accès restent
--     courts et expirent naturellement en 15 minutes). Si le jeton présenté
--     appartient à l'historique d'une session (réutilisation d'un ancien
--     jeton), la famille est révoquée (`status = 'revoked'`, `revoked_reason =
--     'refresh_token_reuse'`, version incrémentée) afin de rendre tout jeton
--     d'accès ou de rafraîchissement de cette session immédiatement invalide.
--
-- La durée de vie absolue de la session (`refresh_expires_at`, 30 jours à la
-- création) n'est pas prolongée par la rotation : chaque nouveau jeton hérite
-- de l'expiration restante de la session. `iam_session_valide` et
-- `iam_revoquer_session` (migration 0007) refusent déjà immédiatement toute
-- session révoquée, tout compte désactivé, tout établissement suspendu et
-- toute appartenance révoquée.

CREATE TABLE session_refresh_history (
    token_hash  text        PRIMARY KEY,
    session_id  uuid        NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    consumed_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT session_refresh_history_token_hash_check CHECK (token_hash ~ '^[0-9a-f]{64}$')
);

CREATE INDEX session_refresh_history_session_idx
    ON session_refresh_history (session_id, consumed_at DESC);

-- Aucun privilège direct pour le rôle applicatif : la table n'est atteinte que
-- par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE session_refresh_history FROM PUBLIC;
REVOKE ALL ON TABLE session_refresh_history FROM app_rw;

CREATE OR REPLACE FUNCTION iam_rafraichir_session(
    p_ancien_hash text,
    p_nouveau_hash text
)
RETURNS TABLE (
    resultat text,
    famille_revoquee boolean,
    session_id uuid,
    user_id uuid,
    tenant_id uuid,
    membership_id uuid,
    tenant_nom text,
    email text,
    version bigint,
    refresh_expires_in bigint
)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_session public.sessions%ROWTYPE;
    v_historique public.session_refresh_history%ROWTYPE;
    v_tenant_nom text;
    v_email text;
    v_revoque_id uuid;
    v_revoque_user uuid;
    v_revoque_tenant uuid;
    v_revoque_membership uuid;
    v_revoque_version bigint;
    v_revoque_expiration timestamptz;
    v_session_courante public.sessions%ROWTYPE;
BEGIN
    IF p_ancien_hash IS NULL
       OR p_nouveau_hash IS NULL
       OR p_ancien_hash !~ '^[0-9a-f]{64}$'
       OR p_nouveau_hash !~ '^[0-9a-f]{64}$'
       OR p_ancien_hash = p_nouveau_hash THEN
        RETURN QUERY
        SELECT 'invalide'::text, false, NULL::uuid, NULL::uuid, NULL::uuid,
               NULL::uuid, NULL::text, NULL::text, NULL::bigint, NULL::bigint;
        RETURN;
    END IF;

    -- Verrouille la session dont le jeton courant correspond au hachage
    -- présenté. La réévaluation après verrou (READ COMMITTED) fait échouer la
    -- recherche si un autre appel a déjà fait tourner le jeton entre-temps :
    -- le second appel bascule alors dans la détection de réutilisation.
    SELECT s.* INTO v_session
    FROM public.sessions s
    WHERE s.refresh_token_hash = p_ancien_hash
    FOR UPDATE;

    IF FOUND THEN
        IF v_session.status <> 'active'
           OR v_session.expires_at <= now()
           OR v_session.refresh_expires_at <= now()
        THEN
            RETURN QUERY
            SELECT 'invalide'::text,
                   false,
                   v_session.id,
                   v_session.user_id,
                   v_session.tenant_id,
                   v_session.membership_id,
                   NULL::text,
                   NULL::text,
                   v_session.version,
                   GREATEST(0, FLOOR(EXTRACT(EPOCH FROM (v_session.refresh_expires_at - now()))))::bigint;
            RETURN;
        END IF;

        -- Re-vérification serveur du compte, de l'établissement et de
        -- l'appartenance : une désactivation ou révocation est refusée
        -- immédiatement, sans rotation (FR-AUTH-009).
        SELECT t.name, lower(u.email) INTO v_tenant_nom, v_email
        FROM public.tenant_memberships tm
        JOIN public.tenants t ON t.id = tm.tenant_id
        JOIN public.users u ON u.id = tm.user_id
        WHERE tm.id = v_session.membership_id
          AND tm.user_id = v_session.user_id
          AND tm.tenant_id = v_session.tenant_id
          AND tm.status = 'active'
          AND t.status = 'active'
          AND u.status = 'active';

        IF NOT FOUND THEN
            RETURN QUERY
            SELECT 'invalide'::text,
                   false,
                   v_session.id,
                   v_session.user_id,
                   v_session.tenant_id,
                   v_session.membership_id,
                   NULL::text,
                   NULL::text,
                   v_session.version,
                   GREATEST(0, FLOOR(EXTRACT(EPOCH FROM (v_session.refresh_expires_at - now()))))::bigint;
            RETURN;
        END IF;

        INSERT INTO public.session_refresh_history (token_hash, session_id, user_id, tenant_id)
        VALUES (p_ancien_hash, v_session.id, v_session.user_id, v_session.tenant_id);

        -- Rotation : le jeton consommé n'est plus courant ; la version de
        -- session n'est pas incrémentée (les jetons d'accès restent courts).
        UPDATE public.sessions s
        SET refresh_token_hash = p_nouveau_hash,
            last_activity_at = now()
        WHERE s.id = v_session.id;

        RETURN QUERY
        SELECT 'ok'::text,
               false,
               v_session.id,
               v_session.user_id,
               v_session.tenant_id,
               v_session.membership_id,
               v_tenant_nom,
               v_email,
               v_session.version,
               GREATEST(0, FLOOR(EXTRACT(EPOCH FROM (v_session.refresh_expires_at - now()))))::bigint;
        RETURN;
    END IF;

    -- Jetons consommés : la présence du hachage dans l'historique signale une
    -- réutilisation d'un ancien jeton de la famille.
    SELECT h.* INTO v_historique
    FROM public.session_refresh_history h
    WHERE h.token_hash = p_ancien_hash;

    IF FOUND THEN
        UPDATE public.sessions s
        SET status = 'revoked',
            revoked_at = now(),
            revoked_reason = 'refresh_token_reuse',
            version = s.version + 1
        WHERE s.id = v_historique.session_id
          AND s.status = 'active'
        RETURNING s.id, s.user_id, s.tenant_id, s.membership_id, s.version, s.refresh_expires_at
        INTO v_revoque_id, v_revoque_user, v_revoque_tenant, v_revoque_membership,
             v_revoque_version, v_revoque_expiration;

        IF FOUND THEN
            RETURN QUERY
            SELECT 'reutilisation'::text,
                   true,
                   v_revoque_id,
                   v_revoque_user,
                   v_revoque_tenant,
                   v_revoque_membership,
                   NULL::text,
                   NULL::text,
                   v_revoque_version,
                   GREATEST(0, FLOOR(EXTRACT(EPOCH FROM (v_revoque_expiration - now()))))::bigint;
            RETURN;
        END IF;

        -- Famille déjà révoquée (déconnexion, bascule ou réutilisation
        -- antérieure) : simple refus, aucun nouvel événement à auditer.
        SELECT s.* INTO v_session_courante
        FROM public.sessions s
        WHERE s.id = v_historique.session_id;

        IF FOUND THEN
            RETURN QUERY
            SELECT 'reutilisation'::text,
                   false,
                   v_session_courante.id,
                   v_session_courante.user_id,
                   v_session_courante.tenant_id,
                   v_session_courante.membership_id,
                   NULL::text,
                   NULL::text,
                   v_session_courante.version,
                   GREATEST(0, FLOOR(EXTRACT(EPOCH FROM (v_session_courante.refresh_expires_at - now()))))::bigint;
            RETURN;
        END IF;

        RETURN QUERY
        SELECT 'reutilisation'::text, false, NULL::uuid, NULL::uuid, NULL::uuid,
               NULL::uuid, NULL::text, NULL::text, NULL::bigint, NULL::bigint;
        RETURN;
    END IF;

    RETURN QUERY
    SELECT 'invalide'::text, false, NULL::uuid, NULL::uuid, NULL::uuid,
           NULL::uuid, NULL::text, NULL::text, NULL::bigint, NULL::bigint;
END;
$$;

REVOKE ALL ON FUNCTION iam_rafraichir_session(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_rafraichir_session(text, text) TO app_rw;
