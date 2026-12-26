-- Migration 0079 (US-02-04, US-03-05, US-03-06, FR-IAM-001, FR-IAM-007, FR-IAM-008,
-- PRD § 9.2, UX-AUTH-02, UX-AUTH-06, UX-IAM-02) : invitations qui disent où vaut le
-- rôle, statut de l'école, droits des rôles fournis, écoles d'un compte.
--
--   * `tenant_invitations.role_grants` : les rôles promis et leur portée. Une
--     invitation donnait toujours toute l'école, même au surveillant de deux classes.
--     `role_code` reste le premier rôle ; une liste vide vaut `role_code` partout,
--     comme avant.
--   * `tenant_invitations.person_name` : le nom que donne l'inviteur. Un compte sans
--     fiche de personne n'était connu que par son adresse.
--   * `membership_role_assignments.version` : la portée d'un rôle attribué se change,
--     et deux personnes ne s'écrasent pas.
--   * `schools.ownership` : privée, conventionnée ou publique. Rien n'est supposé des
--     écoles existantes : sans réponse, aucun rôle n'est fermé.
--   * Rôles fournis : le surveillant traite les justificatifs de ses classes, le
--     comptable ne crée ni ne modifie d'employé, le bibliothécaire ne lit plus le
--     personnel. Les comptes en place suivent dès leur prochaine requête.

ALTER TABLE tenant_invitations
    ADD COLUMN role_grants jsonb NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN person_name text,
    ADD CONSTRAINT tenant_invitations_role_grants_check
        CHECK (jsonb_typeof(role_grants) = 'array'),
    ADD CONSTRAINT tenant_invitations_person_name_check
        CHECK (char_length(btrim(person_name)) BETWEEN 1 AND 200);

COMMENT ON COLUMN tenant_invitations.role_grants IS
    'Rôles promis : [{role_code, scopes: [{type, id}]}] ; vide : role_code dans toute l''école';

-- Le nom d'un membre sans fiche se lit sur l'invitation qu'il a acceptée.
CREATE INDEX tenant_invitations_nom_accepte_idx
    ON tenant_invitations (tenant_id, accepted_by) WHERE person_name IS NOT NULL;

ALTER TABLE membership_role_assignments
    ADD COLUMN version bigint NOT NULL DEFAULT 1;

ALTER TABLE schools
    ADD COLUMN ownership text,
    ADD CONSTRAINT schools_ownership_check
        CHECK (ownership IN ('private', 'subsidized', 'public'));

COMMENT ON COLUMN schools.ownership IS
    'private (privée), subsidized (conventionnée) ou public (publique) ; NULL : pas encore dit';

INSERT INTO system_role_permissions (role_code, permission_code) VALUES
    ('SURVEILLANT', 'attendance.justify');
DELETE FROM system_role_permissions
 WHERE role_code = 'COMPTABLE' AND permission_code IN ('employee.create', 'employee.update');
DELETE FROM system_role_permissions
 WHERE role_code = 'BIBLIOTHECAIRE' AND permission_code IN ('employee.read');

-- Ce que montre le choix de l'école : ce qu'on y est, et quand on y était. L'appelant
-- ne passe que le compte dont il vient de prouver l'identité.
CREATE FUNCTION iam_apercu_appartenances(p_user_id uuid)
RETURNS TABLE (tenant_id uuid, proprietaire boolean, roles text[], derniere_ouverture text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT tm.tenant_id,
           tm.is_owner,
           ARRAY(SELECT DISTINCT coalesce(sr.name, cr.name)
                   FROM public.membership_role_assignments a
                   LEFT JOIN public.system_roles sr ON sr.code = a.role_code
                   LEFT JOIN public.custom_roles cr
                     ON cr.tenant_id = a.tenant_id AND cr.id = a.custom_role_id AND cr.active
                  WHERE a.tenant_id = tm.tenant_id AND a.membership_id = tm.id
                    AND coalesce(sr.name, cr.name) IS NOT NULL
                  ORDER BY 1),
           (SELECT to_char(max(s.last_activity_at) AT TIME ZONE 'UTC',
                           'YYYY-MM-DD"T"HH24:MI:SS"Z"')
              FROM public.sessions s
             WHERE s.user_id = tm.user_id AND s.tenant_id = tm.tenant_id)
      FROM public.tenant_memberships tm
     WHERE tm.user_id = p_user_id AND tm.status = 'active';
$$;

-- Un compte activé avant la migration 0055 peut ne pas avoir prouvé son adresse : il ne
-- reçoit alors aucun message. Son titulaire l'apprend dans « Mon compte ».
CREATE FUNCTION iam_adresse_verifiee(p_user_id uuid)
RETURNS boolean
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT u.email_verified_at IS NOT NULL FROM public.users u WHERE u.id = p_user_id;
$$;

REVOKE ALL ON FUNCTION iam_apercu_appartenances(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION iam_adresse_verifiee(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION iam_apercu_appartenances(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION iam_adresse_verifiee(uuid) TO app_rw;
