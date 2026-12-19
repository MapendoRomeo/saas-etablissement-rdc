-- Migration 0005 (US-02-02) : limitation progressive des tentatives de
-- connexion et chemins applicatifs de l'authentification e-mail/mot de passe.
--
--   * login_throttles : compteurs d'échecs par clé de limitation (hachage
--     SHA-256 de l'adresse e-mail normalisée — jamais l'e-mail en clair,
--     aucune PII). Table de plateforme (comme users/tenants) : aucune donnée
--     de tenant, aucun accès direct pour `app_rw`.
--   * iam_credentials_utilisateur : lecture du compte global (id, statut,
--     hachage Argon2id) par e-mail.
--   * iam_appartenances_utilisateur : appartenances actives d'un utilisateur
--     joignables avec l'état et le nom de leur tenant (chemin plateforme
--     explicite pour la connexion ; la RLS reste active pour les requêtes
--     métier ordinaires via TenantDb).
--   * iam_marquer_connexion_utilisateur : mise à jour de `last_login_at`.
--   * iam_secondes_verrou_connexion / iam_enregistrer_echec_connexion /
--     iam_reinitialiser_throttle_connexion : verrouillage progressif.
--
-- Barème du verrouillage (UX-AUTH-01 : « après cinq échecs, message générique
-- + délai progressif ») : les 4 premiers échecs ne bloquent pas ; à partir du
-- 5e échec, le compte est refusé pendant 5 s, délai doublé à chaque échec
-- suivant et plafonné à 300 s (5 minutes). Le compteur repart de zéro après
-- une heure sans échec. La clé de limitation est identique pour un compte
-- existant ou inconnu : le verrouillage ne révèle donc pas l'existence d'un
-- compte.

CREATE TABLE login_throttles (
    key_hash        text        PRIMARY KEY,
    failed_attempts integer     NOT NULL DEFAULT 0,
    locked_until    timestamptz,
    last_attempt_at timestamptz NOT NULL DEFAULT now(),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT login_throttles_key_hash_check CHECK (key_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT login_throttles_failed_attempts_check CHECK (failed_attempts >= 0)
);

-- Aucun privilège direct pour le rôle applicatif : la table n'est atteinte que
-- par les fonctions SECURITY DEFINER ci-dessous.
REVOKE ALL ON TABLE login_throttles FROM PUBLIC;
REVOKE ALL ON TABLE login_throttles FROM app_rw;

CREATE OR REPLACE FUNCTION iam_credentials_utilisateur(p_email text)
RETURNS TABLE (user_id uuid, statut text, password_hash text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT u.id, u.status, u.password_hash
    FROM public.users u
    WHERE lower(u.email) = lower(trim(p_email));
$$;

CREATE OR REPLACE FUNCTION iam_appartenances_utilisateur(p_user_id uuid)
RETURNS TABLE (
    membership_id uuid,
    tenant_id uuid,
    tenant_nom text,
    statut_tenant text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tm.id, t.id, t.name, t.status
    FROM public.tenant_memberships tm
    JOIN public.tenants t ON t.id = tm.tenant_id
    WHERE tm.user_id = p_user_id
      AND tm.status = 'active'
    ORDER BY t.name, tm.id;
$$;

CREATE OR REPLACE FUNCTION iam_marquer_connexion_utilisateur(p_user_id uuid)
RETURNS void
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    UPDATE public.users
    SET last_login_at = now(),
        updated_at = now(),
        version = version + 1
    WHERE id = p_user_id AND status = 'active';
$$;

CREATE OR REPLACE FUNCTION iam_secondes_verrou_connexion(p_key_hash text)
RETURNS integer
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT COALESCE(
        (
            SELECT GREATEST(
                CEIL(EXTRACT(EPOCH FROM (lt.locked_until - now())))::integer,
                1
            )
            FROM public.login_throttles lt
            WHERE lt.key_hash = p_key_hash
              AND lt.locked_until > now()
        ),
        0
    );
$$;

CREATE OR REPLACE FUNCTION iam_enregistrer_echec_connexion(p_key_hash text)
RETURNS TABLE (tentatives integer, verrou_secondes integer)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_tentatives integer;
    v_verrou timestamptz;
    v_dernier timestamptz;
    v_secondes integer;
BEGIN
    INSERT INTO public.login_throttles (key_hash)
    VALUES (p_key_hash)
    ON CONFLICT (key_hash) DO NOTHING;

    SELECT lt.failed_attempts, lt.locked_until, lt.last_attempt_at
      INTO v_tentatives, v_verrou, v_dernier
      FROM public.login_throttles lt
     WHERE lt.key_hash = p_key_hash
       FOR UPDATE;

    IF v_dernier < now() - interval '1 hour' THEN
        v_tentatives := 0;
    END IF;

    v_tentatives := LEAST(v_tentatives + 1, 1000);

    IF v_tentatives >= 5 THEN
        v_verrou := now() + make_interval(
            secs => LEAST(5 * power(2, v_tentatives - 5), 300)
        );
    ELSE
        v_verrou := NULL;
    END IF;

    UPDATE public.login_throttles
    SET failed_attempts = v_tentatives,
        locked_until = v_verrou,
        last_attempt_at = now(),
        updated_at = now()
    WHERE key_hash = p_key_hash;

    IF v_verrou IS NULL THEN
        v_secondes := 0;
    ELSE
        v_secondes := GREATEST(
            CEIL(EXTRACT(EPOCH FROM (v_verrou - now())))::integer,
            1
        );
    END IF;

    RETURN QUERY SELECT v_tentatives, v_secondes;
END;
$$;

CREATE OR REPLACE FUNCTION iam_reinitialiser_throttle_connexion(p_key_hash text)
RETURNS void
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    DELETE FROM public.login_throttles WHERE key_hash = p_key_hash;
$$;

REVOKE ALL ON FUNCTION iam_credentials_utilisateur(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_appartenances_utilisateur(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_marquer_connexion_utilisateur(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_secondes_verrou_connexion(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_enregistrer_echec_connexion(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_reinitialiser_throttle_connexion(text) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION iam_credentials_utilisateur(text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_appartenances_utilisateur(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_marquer_connexion_utilisateur(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_secondes_verrou_connexion(text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_enregistrer_echec_connexion(text) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_reinitialiser_throttle_connexion(text) TO app_rw;
