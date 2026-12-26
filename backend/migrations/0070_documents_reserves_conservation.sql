-- Migration 0070 (FR-DOC-001, FR-DOC-004, FR-DOC-006, FR-HR-004, FR-STD-001) :
-- documents réservés, partage avec les familles d'une classe, effacement des fichiers
-- supprimés, et photo facultative d'un élève.

-- 1. Un contrat signé porte un salaire. Déposé sur la fiche d'un employé, il
-- s'ouvrait à qui lit les contrats, même sans voir les salaires. Il devient réservé,
-- comme celui qui est rattaché au contrat lui-même.
-- Une pièce d'identité au niveau « équipe », proposé d'office jusqu'ici, devient
-- réservée aussi. Celle que l'école a partagée avec la famille le reste pour elle :
-- c'était un choix, et la lui retirer lui ferait perdre un document qu'elle a déjà.
-- L'équipe, elle, n'y a plus droit (`module-document/src/acces.rs`).
UPDATE documents
   SET access_level = 'restricted', updated_at = now()
 WHERE ((owner_type = 'contract' OR category = 'contract') AND access_level <> 'restricted')
    OR (category = 'identity' AND access_level = 'staff');

-- Le bordereau d'un virement nomme chacun et son salaire. Faute de catégorie pour lui,
-- il se rangeait dans « Autre document », ouvert à toute l'équipe. Un versement qui le
-- cite dit ce qu'il est : ceux d'hier sont réservés ici, les suivants dès qu'on les cite.
UPDATE documents d
   SET category = 'payroll_proof', access_level = 'restricted', updated_at = now()
 WHERE d.owner_type = 'school'
   AND (EXISTS (SELECT 1 FROM payroll_payments v
                 WHERE v.tenant_id = d.tenant_id AND v.document_id = d.id)
        OR EXISTS (SELECT 1 FROM payslip_payments v
                    WHERE v.tenant_id = d.tenant_id AND v.document_id = d.id));

CREATE FUNCTION documents_reserver_preuve_de_paie()
RETURNS trigger LANGUAGE plpgsql SET search_path = public, pg_temp AS $$
BEGIN
    UPDATE documents
       SET category = 'payroll_proof', access_level = 'restricted', updated_at = now()
     WHERE tenant_id = NEW.tenant_id AND id = NEW.document_id
       AND owner_type = 'school' AND category <> 'payroll_proof';
    RETURN NULL;
END;
$$;
CREATE TRIGGER payroll_payments_piece_reservee AFTER INSERT ON payroll_payments
    FOR EACH ROW WHEN (NEW.document_id IS NOT NULL)
    EXECUTE FUNCTION documents_reserver_preuve_de_paie();
CREATE TRIGGER payslip_payments_piece_reservee AFTER INSERT ON payslip_payments
    FOR EACH ROW WHEN (NEW.document_id IS NOT NULL)
    EXECUTE FUNCTION documents_reserver_preuve_de_paie();

-- Le même filet que pour un document médical (0041).
ALTER TABLE documents
    ADD CONSTRAINT documents_contrat_check CHECK (
        (owner_type <> 'contract' AND category NOT IN ('contract', 'payroll_proof'))
        OR access_level = 'restricted'),
    ADD CONSTRAINT documents_identite_check CHECK (
        category <> 'identity' OR access_level <> 'staff');

-- 2. Un document d'une classe (horaire d'examens, liste de fournitures) se partage
-- aussi avec ses familles. La liste ne fait que s'étendre : aucune ligne existante ne
-- peut être refusée.
ALTER TABLE documents
    DROP CONSTRAINT documents_famille_check,
    ADD CONSTRAINT documents_famille_check CHECK (
        access_level <> 'family' OR owner_type IN ('student', 'class'));

-- 3. Le fichier d'un document supprimé restait pour toujours dans le stockage. Le
-- worker l'efface après un délai réglé sur le serveur ; la fiche reste et dit quand.
-- La base tient le plancher de trente jours, quel que soit le réglage : en heures,
-- pour ne pas dépendre du fuseau de la connexion.
ALTER TABLE documents
    ADD COLUMN purged_at timestamptz,
    ADD CONSTRAINT documents_efface_check CHECK (
        purged_at IS NULL
        OR (status = 'deleted' AND deleted_at IS NOT NULL
            AND purged_at >= deleted_at + interval '720 hours'));

-- Lue chaque heure par l'entretien du worker, école par école.
CREATE INDEX documents_a_effacer_idx ON documents (tenant_id, deleted_at)
    WHERE status = 'deleted' AND purged_at IS NULL;

-- 4. Photo d'un élève, facultative : une par élève, carrée et légère. En base comme
-- le logo (0050), car elle se relit à chaque liste ; mais elle se remplace et se
-- retire pour de bon : c'est l'image d'un enfant, aucune version n'en est gardée.
CREATE TABLE student_photos (
    id          uuid        NOT NULL,
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    student_id  uuid        NOT NULL,
    content     bytea       NOT NULL,
    sha256      text        NOT NULL,
    side        integer     NOT NULL,
    uploaded_by uuid        NOT NULL REFERENCES users (id),
    uploaded_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_photos_unique UNIQUE (tenant_id, student_id),
    CONSTRAINT student_photos_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT student_photos_content_check CHECK (octet_length(content) BETWEEN 1 AND 262144),
    CONSTRAINT student_photos_side_check CHECK (side BETWEEN 96 AND 1024)
);
SELECT isoler_table('student_photos');
