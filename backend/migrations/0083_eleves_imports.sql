-- Migration 0083 (FR-STD-014, US-07-07, US-23-01) : importer ses élèves depuis un
-- fichier. Le fichier déposé est un brouillon : ses lignes attendent ici, avec leurs
-- corrections, et aucun élève n'existe avant la confirmation.
--
-- Une ligne garde le texte lu, jamais son interprétation : elle est relue avec les
-- classes, les catégories et les élèves du moment à chaque affichage et à la
-- confirmation. Une erreur corrigée ailleurs disparaît donc d'elle-même.

CREATE TABLE student_imports (
    id               uuid        NOT NULL,
    tenant_id        uuid        NOT NULL REFERENCES tenants (id),
    -- Les classes du fichier sont celles de cette année.
    academic_year_id uuid        NOT NULL,
    file_name        text        NOT NULL,
    -- Dit qu'un même fichier a déjà servi.
    file_sha256      text        NOT NULL,
    -- Titres de colonnes que l'import ne connaît pas : l'écran prévient qu'ils sont
    -- laissés de côté.
    ignored_columns  text[]      NOT NULL DEFAULT '{}',
    status           text        NOT NULL DEFAULT 'draft',
    -- Reste vrai une fois les lignes effacées.
    imported_count   integer     NOT NULL DEFAULT 0,
    created_by       uuid        NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    confirmed_at     timestamptz,
    cancelled_at     timestamptz,
    updated_at       timestamptz NOT NULL DEFAULT now(),
    version          bigint      NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_imports_year_fk FOREIGN KEY (tenant_id, academic_year_id)
        REFERENCES academic_years (tenant_id, id),
    CONSTRAINT student_imports_file_check CHECK (char_length(file_name) BETWEEN 1 AND 200),
    CONSTRAINT student_imports_status_check CHECK (
        (status = 'draft' AND confirmed_at IS NULL AND cancelled_at IS NULL)
        OR (status = 'imported' AND confirmed_at IS NOT NULL AND cancelled_at IS NULL)
        OR (status = 'cancelled' AND confirmed_at IS NOT NULL AND cancelled_at IS NOT NULL))
);
SELECT isoler_table('student_imports');
CREATE INDEX student_imports_date_idx ON student_imports (tenant_id, created_at DESC);

CREATE TABLE student_import_rows (
    id           uuid    NOT NULL,
    tenant_id    uuid    NOT NULL REFERENCES tenants (id),
    import_id    uuid    NOT NULL,
    -- Numéro de la ligne dans le fichier, celui que montre le tableur.
    line         integer NOT NULL,
    -- Texte de chaque colonne. Vidé une fois l'élève créé : sa fiche fait foi.
    content      jsonb   NOT NULL,
    -- `create` : créer malgré un doublon probable ; `skip` : laisser de côté.
    decision     text,
    student_id   uuid,
    -- Fiches de tuteurs créées avec cette ligne, à retirer si l'import s'annule. Un
    -- tuteur déjà enregistré n'y figure pas.
    guardian_ids uuid[]  NOT NULL DEFAULT '{}',
    -- Deux personnes peuvent corriger le même fichier : chacune sa ligne, jamais la
    -- même en silence.
    version      bigint  NOT NULL DEFAULT 1,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT student_import_rows_line_unique UNIQUE (tenant_id, import_id, line),
    CONSTRAINT student_import_rows_import_fk FOREIGN KEY (tenant_id, import_id)
        REFERENCES student_imports (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT student_import_rows_student_fk FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT student_import_rows_content_check CHECK (jsonb_typeof(content) = 'object'),
    CONSTRAINT student_import_rows_decision_check CHECK (
        decision IS NULL OR decision IN ('create', 'skip'))
);
SELECT isoler_table('student_import_rows');
-- Retrouve l'import d'un élève, et accompagne la clé étrangère.
CREATE INDEX student_import_rows_eleve_idx ON student_import_rows (tenant_id, student_id)
    WHERE student_id IS NOT NULL;

-- Les numéros d'un fichier entier, pris d'un coup. Demandés un par un, la même ligne de
-- `document_sequences` serait réécrite deux mille fois dans une transaction, de plus en
-- plus lentement. Le premier vient de `prochain_numero`, qui seule décide du préfixe et du
-- nombre de chiffres, et garde la séquence verrouillée jusqu'à la fin de la transaction ;
-- les suivants reprennent sa forme.
CREATE FUNCTION prochains_numeros(p_tenant uuid, p_type text, p_annee integer, p_nombre integer)
RETURNS SETOF text
LANGUAGE plpgsql
SET search_path = public, pg_temp
AS $$
DECLARE
    v_premier text;
    v_base    text;
    v_dernier bigint;
BEGIN
    IF p_nombre < 1 THEN
        RETURN;
    END IF;
    v_premier := prochain_numero(p_tenant, p_type, p_annee);
    v_base := regexp_replace(v_premier, '[0-9]+$', '');
    UPDATE document_sequences d
       SET last_number = d.last_number + p_nombre - 1, updated_at = now()
      FROM numbering_rules r
     WHERE d.tenant_id = p_tenant AND d.document_type = p_type
       AND r.tenant_id = p_tenant AND r.document_type = p_type
       AND d.year_label = CASE WHEN r.per_year THEN p_annee::text ELSE '' END
    RETURNING d.last_number INTO STRICT v_dernier;
    RETURN NEXT v_premier;
    RETURN QUERY
        SELECT v_base || lpad(n::text,
                              greatest(length(v_premier) - length(v_base), length(n::text)), '0')
          FROM generate_series(v_dernier - p_nombre + 2, v_dernier) AS n;
END;
$$;
REVOKE ALL ON FUNCTION prochains_numeros(uuid, text, integer, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION prochains_numeros(uuid, text, integer, integer) TO app_rw;
