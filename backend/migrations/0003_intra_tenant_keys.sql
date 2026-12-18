-- Migration 0003 (US-04-02) : clés et références intra-tenant.
--
-- Architecture § 6.3 : les clés primaires et étrangères des tables métier sont
-- composites lorsque pertinent — `UNIQUE (tenant_id, id)` côté parent et
-- `FOREIGN KEY (tenant_id, parent_id) REFERENCES parent (tenant_id, id)` côté
-- enfant — pour qu'une référence inter-tenant soit structurellement impossible,
-- indépendamment de la RLS.
--
-- `tenant_memberships` (table métier de jointure) reçoit la clé primaire
-- composite `(tenant_id, id)`, cible des futures clés étrangères intra-tenant
-- des modules métier. Les clés étrangères vers les tables de plateforme
-- (`tenants` : racine, dont l'identifiant de ligne est le tenant lui-même ;
-- `users` : compte global non rattaché à un tenant) restent simples par nature.
--
-- Règle pour toute nouvelle table métier (contrôlée en CI par
-- `verifier_cles_intra_tenant` et `verifier_couverture_rls`) :
--   * `PRIMARY KEY (tenant_id, id)` (ou `UNIQUE (tenant_id, id)`) ;
--   * `FOREIGN KEY (tenant_id, <parent_id>) REFERENCES <parent> (tenant_id, id)`.

ALTER TABLE tenant_memberships
    DROP CONSTRAINT tenant_memberships_pkey;

ALTER TABLE tenant_memberships
    ADD CONSTRAINT tenant_memberships_pkey PRIMARY KEY (tenant_id, id);
