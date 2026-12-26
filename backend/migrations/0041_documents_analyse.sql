-- Migration 0041 (E-15) : recherche, reprise d'analyse et cohérence des
-- documents.

-- Titre, nom de fichier et catégorie sans accents ni casse, calculés par
-- l'application (kernel::texte::normaliser).
ALTER TABLE documents ADD COLUMN search_text text NOT NULL DEFAULT '';
-- Analyse restée sans résultat après toutes les reprises : le document reste
-- indisponible et l'analyse peut être relancée.
ALTER TABLE documents ADD COLUMN scan_error text;

-- Jamais « disponible » sans analyse favorable enregistrée.
ALTER TABLE documents ADD CONSTRAINT documents_disponible_check CHECK (
    status <> 'available'
    OR (scan_result = 'clean' AND scanned_at IS NOT NULL AND checksum_sha256 IS NOT NULL));
ALTER TABLE documents ADD CONSTRAINT documents_etablissement_check CHECK (
    (owner_type = 'school') = (owner_id IS NULL));
-- Seul un document rattaché à un élève peut être partagé avec sa famille.
ALTER TABLE documents ADD CONSTRAINT documents_famille_check CHECK (
    access_level <> 'family' OR owner_type = 'student');
CREATE INDEX documents_recents_idx ON documents (tenant_id, created_at DESC);
-- Un document médical n'est jamais ouvert à toute l'équipe ni à la famille.
ALTER TABLE documents ADD CONSTRAINT documents_medical_check CHECK (
    category <> 'medical' OR access_level = 'restricted');
