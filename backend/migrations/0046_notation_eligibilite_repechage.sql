-- Migration 0046 (US-12-08) : éligibilité au repêchage, réglable par l'école.
--
-- Le repêchage d'un cours n'est ouvert qu'à l'élève dont le pourcentage dans ce
-- cours, avant repêchage, est inférieur à ce seuil. NULL : l'école n'a rien
-- réglé, toute note de repêchage compte. Chaque changement est audité avec ses
-- valeurs avant et après (`grading.scheme_saved`) ; un bulletin publié garde le
-- résultat calculé avec la règle du jour.
ALTER TABLE assessment_schemes
    ADD COLUMN remedial_max_percentage numeric(5,2),
    ADD CONSTRAINT assessment_schemes_remedial_max_check
        CHECK (remedial_max_percentage > 0 AND remedial_max_percentage <= 100);
