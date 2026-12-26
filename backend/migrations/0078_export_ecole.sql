-- Migration 0078 (FR-SAAS-005, FR-SBS-006, BR-TEN-05, BR-SBS-05, NFR-020) : les données
-- d'une école lui appartiennent. Son propriétaire en reçoit une copie complète, même
-- quand l'école est suspendue ou archivée.

-- Une demande, puis ses archives. Une école d'une centaine d'élèves tient en un fichier ;
-- au-delà de quelques dizaines de mégaoctets, la copie est coupée en plusieurs, préparés
-- l'un après l'autre : une reprise ne recommence que le dernier.
CREATE TABLE school_exports (
    id                uuid        NOT NULL,
    tenant_id         uuid        NOT NULL REFERENCES tenants (id),
    requested_by      uuid        NOT NULL REFERENCES users (id),
    -- `platform` : lancé par la plateforme à la demande écrite de l'école. Il est remis au
    -- propriétaire, jamais à la personne qui l'a lancé.
    origin            text        NOT NULL,
    reason            text,
    with_documents    boolean     NOT NULL,
    status            text        NOT NULL DEFAULT 'queued',
    error             text,
    -- Reprise : ce qui reste à joindre après les tableaux, et le dernier fichier joint.
    step              text        NOT NULL DEFAULT 'tables',
    step_cursor       uuid,
    started_at        timestamptz,
    attempts          integer     NOT NULL DEFAULT 0,
    -- Archives des étapes terminées : une reprise réécrit les suivantes à leur place.
    files_done        integer     NOT NULL DEFAULT 0,
    row_count         bigint      NOT NULL DEFAULT 0,
    table_count       integer     NOT NULL DEFAULT 0,
    document_count    integer     NOT NULL DEFAULT 0,
    -- Fichiers que le stockage n'a pas rendus : dits à l'écran et listés dans l'archive.
    missing_count     integer     NOT NULL DEFAULT 0,
    requested_at      timestamptz NOT NULL DEFAULT now(),
    completed_at      timestamptz,
    expires_at        timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT school_exports_origin_check CHECK (
        origin IN ('owner', 'platform') AND (origin = 'owner' OR reason IS NOT NULL)),
    CONSTRAINT school_exports_status_check CHECK (
        status IN ('queued', 'running', 'completed', 'failed')
        AND (status <> 'completed' OR (completed_at IS NOT NULL AND expires_at IS NOT NULL))
        AND (status <> 'failed' OR error IS NOT NULL)),
    CONSTRAINT school_exports_step_check CHECK (step IN ('tables', 'documents', 'photos')),
    CONSTRAINT school_exports_attempts_check CHECK (attempts BETWEEN 0 AND 3)
);
-- Une seule copie en préparation par école : deux clics, ou l'école et la plateforme au
-- même instant, n'en lancent pas deux.
CREATE UNIQUE INDEX school_exports_en_cours_idx ON school_exports (tenant_id)
    WHERE status IN ('queued', 'running');
CREATE INDEX school_exports_recents_idx ON school_exports (tenant_id, requested_at DESC);
SELECT isoler_table('school_exports');

CREATE TABLE school_export_files (
    id            uuid        NOT NULL,
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    export_id     uuid        NOT NULL,
    sequence      integer     NOT NULL,
    file_name     text        NOT NULL,
    -- Vide une fois le fichier effacé ; la ligne garde la trace de ce qui a été remis.
    storage_path  text,
    size_bytes    bigint      NOT NULL,
    sha256        text        NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    downloaded_at timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT school_export_files_sequence_unique UNIQUE (tenant_id, export_id, sequence),
    CONSTRAINT school_export_files_export_fkey FOREIGN KEY (tenant_id, export_id)
        REFERENCES school_exports (tenant_id, id),
    CONSTRAINT school_export_files_taille_check CHECK (sequence > 0 AND size_bytes > 0)
);
-- Lu chaque heure par l'entretien du worker.
CREATE INDEX school_export_files_a_effacer_idx ON school_export_files (tenant_id, export_id)
    WHERE storage_path IS NOT NULL;
SELECT isoler_table('school_export_files');

-- Comptes de l'école en contexte, pour écrire une adresse à la place d'un identifiant.
-- `iam_lister_membres_tenant` ne rend rien d'une école fermée. La dernière connexion n'y
-- est pas : elle a pu avoir lieu dans une autre école.
CREATE FUNCTION export_comptes_ecole()
RETURNS TABLE (user_id uuid, email text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT m.user_id, lower(u.email)
      FROM tenant_memberships m JOIN users u ON u.id = m.user_id
     WHERE m.tenant_id = current_setting('app.tenant_id')::uuid;
$$;
REVOKE ALL ON FUNCTION export_comptes_ecole() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION export_comptes_ecole() TO app_rw;

-- Écoles fermées dont ce compte est propriétaire. Rien d'autre ne s'ouvre à lui :
-- `iam_creer_session` et `iam_session_valide` exigent toujours une école active.
CREATE FUNCTION iam_ecoles_fermees(p_user_id uuid)
RETURNS TABLE (tenant_id uuid, tenant_nom text, statut text, membership_id uuid, email text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = public, pg_temp AS $$
    SELECT t.id, t.name, t.status, m.id, lower(u.email)
      FROM tenant_memberships m
      JOIN tenants t ON t.id = m.tenant_id
      JOIN users u ON u.id = m.user_id
     WHERE m.user_id = p_user_id AND m.is_owner AND m.status = 'active'
       AND u.status = 'active' AND t.status IN ('suspended', 'archived')
     ORDER BY t.name, t.id;
$$;
REVOKE ALL ON FUNCTION iam_ecoles_fermees(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_ecoles_fermees(uuid) TO app_rw;

-- Le propriétaire d'une école fermée qui a perdu son téléphone et ses codes de secours
-- resterait devant ses données sans pouvoir les prendre : le support peut l'autoriser à
-- remplacer son second facteur, comme pour une école ouverte (0063).
CREATE OR REPLACE FUNCTION iam_autoriser_remplacement_mfa(
    p_acteur uuid,
    p_email text,
    p_lien_hash text,
    p_minutes integer
)
RETURNS TABLE (statut text, user_id uuid, expire_le text)
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_compte uuid;
    v_etat text;
    v_protege boolean;
    v_expire timestamptz := now() + make_interval(mins => p_minutes);
BEGIN
    IF NOT EXISTS (SELECT 1 FROM public.iam_permissions_globales_utilisateur(p_acteur) p
                    WHERE p.permission_code = 'saas.support.access') THEN
        RETURN QUERY SELECT 'permission_refusee'::text, NULL::uuid, NULL::text;
        RETURN;
    END IF;

    SELECT u.id, u.status,
           u.mfa_enabled AND EXISTS (SELECT 1 FROM public.mfa_credentials mc
                                      WHERE mc.user_id = u.id AND mc.enabled_at IS NOT NULL)
      INTO v_compte, v_etat, v_protege
      FROM public.users u
     WHERE lower(u.email) = lower(btrim(p_email))
       FOR UPDATE OF u;
    IF NOT FOUND THEN
        RETURN QUERY SELECT 'introuvable'::text, NULL::uuid, NULL::text;
        RETURN;
    END IF;
    IF v_compte = p_acteur THEN
        RETURN QUERY SELECT 'soi_meme'::text, v_compte, NULL::text;
        RETURN;
    END IF;
    -- Sans école ouverte, la personne ne pourrait pas se connecter, sauf pour reprendre
    -- les données d'une école fermée qui est à elle.
    IF v_etat <> 'active' OR NOT (
        EXISTS (SELECT 1 FROM public.tenant_memberships tm
                  JOIN public.tenants t ON t.id = tm.tenant_id AND t.status = 'active'
                 WHERE tm.user_id = v_compte AND tm.status = 'active')
        OR EXISTS (SELECT 1 FROM public.iam_ecoles_fermees(v_compte))) THEN
        RETURN QUERY SELECT 'sans_acces'::text, v_compte, NULL::text;
        RETURN;
    END IF;
    IF NOT v_protege THEN
        RETURN QUERY SELECT 'sans_second_facteur'::text, v_compte, NULL::text;
        RETURN;
    END IF;

    UPDATE public.mfa_replacements r
       SET closed_at = now(), secret_encrypted = NULL, secret_prepared_at = NULL
     WHERE r.user_id = v_compte AND r.closed_at IS NULL;
    INSERT INTO public.mfa_replacements (user_id, link_hash, link_expires_at, authorized_by)
    VALUES (v_compte, p_lien_hash, v_expire, p_acteur);
    RETURN QUERY SELECT 'ok'::text, v_compte,
        to_char(v_expire AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"');
END;
$$;
