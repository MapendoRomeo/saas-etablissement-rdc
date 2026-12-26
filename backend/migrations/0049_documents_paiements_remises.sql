-- Migration 0049 (US-15-01, US-13-06) : une pièce se joint aussi à un paiement
-- (bordereau de virement, preuve de mobile money) et à une remise (justificatif).
--
-- La liste des entités ne fait que s'étendre : aucune ligne existante ne peut
-- être refusée. `documents_famille_check` reste en place : ces pièces sont
-- internes à l'école, la base interdit donc de les partager avec une famille.
ALTER TABLE documents
    DROP CONSTRAINT documents_owner_check,
    ADD CONSTRAINT documents_owner_check CHECK (owner_type IN
        ('school', 'student', 'employee', 'contract', 'expense', 'justification', 'class',
         'payment', 'discount'));
