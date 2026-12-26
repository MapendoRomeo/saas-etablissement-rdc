-- Migration 0065 (FR-SAAS-001 à 003, UC-SAS-001 et 002, UX-PLT-01 à 03) : une école
-- demande elle-même son inscription, la plateforme tranche.
--
--   * `school_applications` : demandes déposées sans compte, avant qu'aucune école
--     n'existe. C'est une table de plateforme : `app_rw` n'y a aucun privilège direct,
--     il passe par les fonctions ci-dessous, qui revérifient la permission globale de
--     l'acteur. Elle porte des données personnelles : une demande à laquelle la
--     plateforme a répondu s'efface après un délai (`saas_effacer_demandes`, appelée par
--     le worker).
--   * `saas_cle_nom_ecole` : nom d'une école sans casse, accents ni ponctuation, pour
--     reconnaître un doublon probable. `tenants` et `tenant_invitations` reçoivent
--     chacune un index pour cette recherche, rien d'autre.
--
-- Aucune donnée existante n'est modifiée. Accepter une demande passe par
-- `iam_creer_tenant_plateforme` (0018), comme une création à la main.

-- Les capitales accentuées sont nommées : `lower` les laisse telles quelles dans une
-- base de locale `C`.
CREATE FUNCTION saas_cle_nom_ecole(p_nom text)
RETURNS text
LANGUAGE sql
IMMUTABLE
PARALLEL SAFE
SET search_path = public, pg_temp
AS $$
    SELECT btrim(regexp_replace(
        replace(replace(translate(lower(p_nom),
            'ÀÁÂÃÄÅÇÈÉÊËÌÍÎÏÑÒÓÔÕÖÙÚÛÜÝŸŒÆàáâãäåçèéêëìíîïñòóôõöùúûüýÿ',
            'aaaaaaceeeeiiiinooooouuuuyyœæaaaaaaceeeeiiiinooooouuuuyy'),
            'œ', 'oe'), 'æ', 'ae'),
        '[^a-z0-9]+', ' ', 'g'));
$$;

CREATE TABLE school_applications (
    id               uuid        PRIMARY KEY,
    -- Tirée au sort : un numéro qui se suit dirait à tous combien d'écoles s'inscrivent.
    reference        text        NOT NULL,
    -- Le jeton de suivi ne part que par e-mail ; seul son hachage est gardé. L'adresse
    -- peut être celle d'un tiers : les envois se comptent et s'espacent.
    tracking_hash    text        NOT NULL,
    tracking_sent_at timestamptz NOT NULL DEFAULT now(),
    tracking_sends   integer     NOT NULL DEFAULT 1,
    school_name      text        NOT NULL,
    school_key       text        GENERATED ALWAYS AS (saas_cle_nom_ecole(school_name)) STORED,
    levels           text[]      NOT NULL,
    province         text        NOT NULL,
    city             text        NOT NULL,
    address          text        NOT NULL,
    student_estimate integer     NOT NULL,
    contact_name     text        NOT NULL,
    contact_role     text        NOT NULL,
    contact_email    text        NOT NULL,
    contact_phone    text        NOT NULL,
    -- Facultatif : ce que la personne ajoute en déposant sa demande.
    message          text,
    -- Ce qu'une mise en attente demandait et ce que la personne a répondu :
    -- `[{question, answer, answered_at}]`.
    exchanges        jsonb       NOT NULL DEFAULT '[]',
    consented_at     timestamptz NOT NULL DEFAULT now(),
    status           text        NOT NULL DEFAULT 'received',
    -- Lu par le demandeur : pourquoi un refus, ou ce qui manque.
    decision_reason  text,
    decided_by       uuid        REFERENCES users (id),
    decided_at       timestamptz,
    -- École née de l'acceptation. La demande est verrouillée et tranchée avant que
    -- l'école n'existe, dans la même transaction : la clé se vérifie à la fin.
    tenant_id        uuid        REFERENCES tenants (id) DEFERRABLE INITIALLY DEFERRED,
    created_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    CONSTRAINT school_applications_reference_unique UNIQUE (reference),
    CONSTRAINT school_applications_tracking_unique UNIQUE (tracking_hash),
    CONSTRAINT school_applications_reference_check
        CHECK (reference ~ '^[A-HJKMNP-Z2-9]{4}-[A-HJKMNP-Z2-9]{4}$'),
    CONSTRAINT school_applications_tracking_check CHECK (tracking_hash ~ '^[0-9a-f]{64}$'),
    CONSTRAINT school_applications_levels_check CHECK (
        cardinality(levels) BETWEEN 1 AND 3
        AND levels <@ ARRAY['maternelle', 'primaire', 'secondaire']),
    CONSTRAINT school_applications_students_check CHECK (student_estimate BETWEEN 1 AND 50000),
    CONSTRAINT school_applications_texts_check CHECK (
        char_length(school_name) BETWEEN 2 AND 200
        AND char_length(province) BETWEEN 2 AND 50
        AND char_length(city) BETWEEN 2 AND 100
        AND char_length(address) BETWEEN 5 AND 300
        AND char_length(contact_name) BETWEEN 2 AND 150
        AND char_length(contact_role) BETWEEN 2 AND 100
        AND char_length(contact_email) BETWEEN 5 AND 254
        AND char_length(contact_phone) BETWEEN 8 AND 30
        AND char_length(message) BETWEEN 1 AND 1000),
    CONSTRAINT school_applications_status_check
        CHECK (status IN ('received', 'on_hold', 'accepted', 'refused')),
    CONSTRAINT school_applications_decision_check CHECK (
        (status = 'received') = (decided_at IS NULL)
        AND (decided_at IS NULL) = (decided_by IS NULL)
        AND (status IN ('on_hold', 'refused')) = (decision_reason IS NOT NULL)
        AND (status = 'accepted') = (tenant_id IS NOT NULL))
);

CREATE INDEX school_applications_status_idx ON school_applications (status, created_at DESC);
CREATE INDEX school_applications_email_idx ON school_applications (contact_email, created_at);
CREATE INDEX school_applications_key_idx ON school_applications (school_key);
CREATE INDEX tenants_cle_nom_idx ON tenants (saas_cle_nom_ecole(name));
CREATE INDEX tenant_invitations_premier_admin_idx
    ON tenant_invitations (email) WHERE is_initial_admin;

REVOKE ALL ON TABLE school_applications FROM PUBLIC, app_rw;

-- Dépôt, sans compte : `gardee`, ou ce qui fait que rien ne l'est. `repetee` : un envoi
-- répété après une coupure porte la même référence. `saturee` : au plus `p_par_adresse`
-- demandes par adresse e-mail en vingt-quatre heures. Le verrou empêche deux dépôts
-- simultanés de passer ensemble.
CREATE FUNCTION saas_deposer_demande(
    p_id uuid,
    p_reference text,
    p_tracking_hash text,
    p_school_name text,
    p_levels text[],
    p_province text,
    p_city text,
    p_address text,
    p_student_estimate integer,
    p_contact_name text,
    p_contact_role text,
    p_contact_email text,
    p_contact_phone text,
    p_message text,
    p_par_adresse integer
)
RETURNS text
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(
        hashtextextended('school_applications:' || p_contact_email, 0));
    IF EXISTS (SELECT 1 FROM public.school_applications d
                WHERE d.reference = p_reference AND d.contact_email = p_contact_email) THEN
        RETURN 'repetee';
    END IF;
    IF (SELECT count(*) FROM public.school_applications d
         WHERE d.contact_email = p_contact_email
           AND d.created_at > now() - interval '24 hours') >= p_par_adresse THEN
        RETURN 'saturee';
    END IF;
    INSERT INTO public.school_applications (
        id, reference, tracking_hash, school_name, levels, province, city, address,
        student_estimate, contact_name, contact_role, contact_email, contact_phone, message)
    VALUES (
        p_id, p_reference, p_tracking_hash, p_school_name, p_levels, p_province, p_city,
        p_address, p_student_estimate, p_contact_name, p_contact_role, p_contact_email,
        p_contact_phone, p_message);
    RETURN 'gardee';
END;
$$;

-- Renvoi du lien de suivi, pour qui donne la référence et l'adresse d'une même demande. Au
-- plus `p_envois` par demande, l'accusé compris, et `p_minutes` entre deux. Le hachage se
-- réécrit : le lien ne change qu'avec le secret du serveur. Rend `false`, sans dire
-- pourquoi, quand rien ne doit partir.
CREATE FUNCTION saas_renvoyer_suivi(
    p_reference text,
    p_contact_email text,
    p_tracking_hash text,
    p_envois integer,
    p_minutes integer
)
RETURNS boolean
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    WITH renvoyee AS (
        UPDATE public.school_applications
           SET tracking_hash = p_tracking_hash,
               tracking_sent_at = now(),
               tracking_sends = tracking_sends + 1
         WHERE reference = p_reference
           AND contact_email = p_contact_email
           AND tracking_sends < p_envois
           AND tracking_sent_at <= now() - make_interval(mins => p_minutes)
        RETURNING 1
    )
    SELECT EXISTS (SELECT 1 FROM renvoyee);
$$;

-- Réponse de la personne à une mise en attente, par son lien de suivi : la demande revient
-- parmi celles à traiter, avec la question et sa réponse. `ok`, ou ce qui l'empêche.
CREATE FUNCTION saas_repondre_demande(p_tracking_hash text, p_answer text)
RETURNS text
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_statut text;
BEGIN
    SELECT d.status INTO v_statut
      FROM public.school_applications d
     WHERE d.tracking_hash = p_tracking_hash
       FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'introuvable';
    END IF;
    IF v_statut <> 'on_hold' THEN
        RETURN 'sans_question';
    END IF;
    UPDATE public.school_applications
       SET exchanges = exchanges || jsonb_build_object(
               'question', decision_reason, 'answer', p_answer, 'answered_at', now()),
           status = 'received',
           decision_reason = NULL,
           decided_by = NULL,
           decided_at = NULL,
           version = version + 1
     WHERE tracking_hash = p_tracking_hash;
    RETURN 'ok';
END;
$$;

-- Suivi, sans compte : le jeton désigne la demande, et rien de ce que la personne a
-- saisi n'est rendu.
CREATE FUNCTION saas_suivre_demande(p_tracking_hash text)
RETURNS TABLE (
    reference text,
    status text,
    submitted_at timestamptz,
    decided_at timestamptz,
    reason text
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT d.reference, d.status, d.created_at, d.decided_at, d.decision_reason
      FROM public.school_applications d
     WHERE d.tracking_hash = p_tracking_hash;
$$;

-- Toutes les demandes, pour qui lit les établissements de la plateforme ; aucune sinon.
CREATE FUNCTION saas_demandes(p_acteur uuid)
RETURNS TABLE (
    id uuid,
    reference text,
    school_name text,
    -- Pour trier par nom sans que les accents ni la casse comptent.
    school_key text,
    levels text[],
    province text,
    city text,
    address text,
    student_estimate integer,
    contact_name text,
    contact_role text,
    contact_email text,
    contact_phone text,
    message text,
    exchanges jsonb,
    status text,
    decision_reason text,
    decided_by jsonb,
    decided_at timestamptz,
    tenant_id uuid,
    submitted_at timestamptz,
    version bigint
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT d.id, d.reference, d.school_name, d.school_key, d.levels, d.province, d.city,
           d.address, d.student_estimate, d.contact_name, d.contact_role, d.contact_email,
           d.contact_phone, d.message, d.exchanges, d.status, d.decision_reason,
           CASE WHEN u.id IS NOT NULL
                THEN jsonb_build_object('user_id', u.id, 'label', u.email) END,
           d.decided_at, d.tenant_id, d.created_at, d.version
      FROM public.school_applications d
      LEFT JOIN public.users u ON u.id = d.decided_by
     WHERE EXISTS (SELECT 1 FROM public.iam_permissions_globales_utilisateur(p_acteur) p
                    WHERE p.permission_code = 'saas.tenant.read');
$$;

-- Écoles et autres demandes au même nom ou à la même adresse. L'adresse n'est comparée
-- qu'à celles que la plateforme voit déjà : les autres demandes et les invitations des
-- premiers administrateurs. Qu'elle ait un compte dans une école n'est pas dit.
CREATE FUNCTION saas_doublons_demandes(p_acteur uuid, p_demandes uuid[])
RETURNS TABLE (
    application_id uuid,
    kind text,
    id uuid,
    name text,
    status text,
    same_name boolean,
    same_email boolean
)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    WITH demandes AS (
        SELECT d.id, d.school_key, d.contact_email, d.tenant_id
          FROM public.school_applications d
         WHERE d.id = ANY (p_demandes)
           AND EXISTS (SELECT 1 FROM public.iam_permissions_globales_utilisateur(p_acteur) p
                        WHERE p.permission_code = 'saas.tenant.read')
    ), ecoles AS (
        SELECT d.id AS demande, t.id AS ecole, true AS par_nom, false AS par_adresse
          FROM demandes d
          JOIN public.tenants t ON public.saas_cle_nom_ecole(t.name) = d.school_key
        UNION ALL
        SELECT d.id, i.tenant_id, false, true
          FROM demandes d
          JOIN public.tenant_invitations i
            ON i.email = d.contact_email AND i.is_initial_admin
    )
    SELECT d.id, 'application', a.id, a.school_name, a.status,
           a.school_key = d.school_key, a.contact_email = d.contact_email
      FROM demandes d
      JOIN public.school_applications a
        ON a.id <> d.id
       AND (a.school_key = d.school_key OR a.contact_email = d.contact_email)
    UNION ALL
    SELECT d.id, 'school', t.id, t.name, t.status, bool_or(e.par_nom), bool_or(e.par_adresse)
      FROM ecoles e
      JOIN demandes d ON d.id = e.demande
      JOIN public.tenants t ON t.id = e.ecole AND t.id IS DISTINCT FROM d.tenant_id
     GROUP BY d.id, t.id, t.name, t.status;
$$;

-- Tranche une demande, verrouillée d'abord : de deux décisions prises au même instant,
-- la seconde lit ce que la première a laissé, et ne passe pas.
CREATE FUNCTION saas_trancher_demande(
    p_acteur uuid,
    p_id uuid,
    p_version bigint,
    p_statut text,
    p_motif text,
    p_tenant_id uuid
)
RETURNS text
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_statut text;
    v_version bigint;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM public.iam_permissions_globales_utilisateur(p_acteur) p
                    WHERE p.permission_code = 'saas.tenant.approve') THEN
        RETURN 'permission_refusee';
    END IF;
    SELECT d.status, d.version INTO v_statut, v_version
      FROM public.school_applications d
     WHERE d.id = p_id
       FOR UPDATE;
    IF NOT FOUND THEN
        RETURN 'introuvable';
    END IF;
    IF v_statut IN ('accepted', 'refused') THEN
        RETURN 'deja_tranchee';
    END IF;
    IF v_version <> p_version THEN
        RETURN 'version_perimee';
    END IF;
    UPDATE public.school_applications
       SET status = p_statut,
           decision_reason = p_motif,
           decided_by = p_acteur,
           decided_at = now(),
           tenant_id = p_tenant_id,
           version = version + 1
     WHERE id = p_id;
    RETURN 'ok';
END;
$$;

-- Données personnelles : une demande acceptée ou refusée n'est plus utile, ni une mise en
-- attente restée sans réponse. L'école née d'une acceptation en garde la trace dans son
-- journal. `decided_at` est nul tant que la demande est à traiter : elle, elle reste.
CREATE FUNCTION saas_effacer_demandes(p_jours integer)
RETURNS bigint
LANGUAGE sql
VOLATILE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    WITH effacees AS (
        DELETE FROM public.school_applications
         WHERE decided_at < now() - make_interval(days => p_jours)
        RETURNING 1
    )
    SELECT count(*) FROM effacees;
$$;

REVOKE ALL ON FUNCTION saas_cle_nom_ecole(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_deposer_demande(
    uuid, text, text, text, text[], text, text, text, integer, text, text, text, text, text,
    integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_renvoyer_suivi(text, text, text, integer, integer) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_repondre_demande(text, text) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_suivre_demande(text) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_demandes(uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_doublons_demandes(uuid, uuid[]) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_trancher_demande(uuid, uuid, bigint, text, text, uuid) FROM PUBLIC;
REVOKE ALL ON FUNCTION saas_effacer_demandes(integer) FROM PUBLIC;

GRANT EXECUTE ON FUNCTION saas_deposer_demande(
    uuid, text, text, text, text[], text, text, text, integer, text, text, text, text, text,
    integer) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_renvoyer_suivi(text, text, text, integer, integer) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_repondre_demande(text, text) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_suivre_demande(text) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_demandes(uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_doublons_demandes(uuid, uuid[]) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_trancher_demande(uuid, uuid, bigint, text, text, uuid) TO app_rw;
GRANT EXECUTE ON FUNCTION saas_effacer_demandes(integer) TO app_rw;
