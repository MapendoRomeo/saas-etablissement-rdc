-- Migration 0032 (US-07-03, FR-STD-011) : relier une personne à son compte.
--
-- Une invitation ne connaît qu'une adresse e-mail et un rôle. Retrouver la
-- personne par son adresse à l'acceptation serait fragile (adresse familiale
-- partagée, faute de frappe) et ouvrirait le dossier d'un enfant au mauvais
-- compte. La personne garde donc l'identifiant de l'invitation qui lui a été
-- envoyée ; son acceptation renseigne `persons.user_id` dans la même
-- transaction, sans aucun rapprochement par texte.
--
-- Vaut pour tous les profils d'une personne (tuteur, élève, enseignant,
-- employé) : il suffit de renseigner `persons.invitation_id`.

ALTER TABLE persons ADD COLUMN invitation_id uuid;
ALTER TABLE persons ADD CONSTRAINT persons_invitation_fk
    FOREIGN KEY (tenant_id, invitation_id) REFERENCES tenant_invitations (tenant_id, id);
CREATE UNIQUE INDEX persons_invitation_unique
    ON persons (tenant_id, invitation_id) WHERE invitation_id IS NOT NULL;
COMMENT ON COLUMN persons.invitation_id IS
    'Dernière invitation envoyée à cette personne ; son acceptation renseigne user_id';

-- Exécutée avec les droits de l'appelant (`app_rw`, contexte du tenant) : la
-- RLS s'applique. Une personne déjà rattachée n'est jamais modifiée, et un
-- compte déjà rattaché à une autre personne ne l'est pas une seconde fois :
-- l'activation du compte aboutit alors sans rattachement.
CREATE FUNCTION tenant_invitations_rattacher_personne()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
DECLARE
    v_personne uuid;
BEGIN
    UPDATE persons p
       SET user_id = NEW.accepted_by, updated_at = now(), version = p.version + 1
     WHERE p.tenant_id = NEW.tenant_id AND p.invitation_id = NEW.id AND p.user_id IS NULL
       AND NOT EXISTS (SELECT 1 FROM persons autre
                        WHERE autre.tenant_id = NEW.tenant_id
                          AND autre.user_id = NEW.accepted_by)
    RETURNING p.id INTO v_personne;
    IF v_personne IS NOT NULL THEN
        INSERT INTO audit_events
            (id, tenant_id, actor_user_id, action, resource_type, resource_id,
             before_data, after_data, metadata)
        VALUES (gen_random_uuid(), NEW.tenant_id, NEW.accepted_by, 'person.account_linked',
                'person', v_personne, jsonb_build_object('user_id', NULL),
                jsonb_build_object('user_id', NEW.accepted_by),
                jsonb_build_object('source', 'invitation', 'invitation_id', NEW.id));
    END IF;
    RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION tenant_invitations_rattacher_personne() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION tenant_invitations_rattacher_personne() TO app_rw;

CREATE TRIGGER tenant_invitations_rattachement
    AFTER UPDATE OF status ON tenant_invitations
    FOR EACH ROW
    WHEN (OLD.status = 'pending' AND NEW.status = 'accepted' AND NEW.accepted_by IS NOT NULL)
    EXECUTE FUNCTION tenant_invitations_rattacher_personne();
