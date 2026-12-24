-- Migration 0037 (E-12) : précision et unicité des bulletins.

-- DM-INV-042 : le pourcentage affiché est arrondi une seule fois. Avec six
-- décimales, 73,8499999… % devenait 73,85 en base puis 73,9 à l'écran.
ALTER TABLE report_cards
    ALTER COLUMN general_total      TYPE numeric(28,16),
    ALTER COLUMN general_max        TYPE numeric(28,16),
    ALTER COLUMN general_percentage TYPE numeric(28,16);

-- Une seule version publiée à la fois pour un élève et une période : les
-- familles ne voient jamais deux bulletins contradictoires.
CREATE UNIQUE INDEX report_cards_publie_unique
    ON report_cards (tenant_id, enrollment_id, period_id, report_card_type)
    NULLS NOT DISTINCT WHERE status = 'published';

-- Et une seule version en préparation (premier bulletin ou avenant).
CREATE UNIQUE INDEX report_cards_en_cours_unique
    ON report_cards (tenant_id, enrollment_id, period_id, report_card_type)
    NULLS NOT DISTINCT WHERE status IN ('draft', 'generated', 'reviewed');

-- Un seul modèle actif par établissement.
CREATE UNIQUE INDEX report_card_templates_actif_unique
    ON report_card_templates (tenant_id) WHERE active;
