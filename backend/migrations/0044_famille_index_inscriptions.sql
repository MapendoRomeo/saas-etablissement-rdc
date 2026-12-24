-- Migration 0044 (UX-PAR-01) : retrouver les inscriptions d'un élève.
--
-- L'accueil famille lit les inscriptions de chaque enfant, toutes années
-- confondues, sur des connexions souvent lentes. Le seul index par élève était
-- partiel (inscriptions actives) : chaque lecture parcourait donc toutes les
-- inscriptions de l'établissement.
CREATE INDEX enrollments_eleve_idx ON enrollments (tenant_id, student_id);
