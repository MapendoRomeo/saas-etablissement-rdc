-- Migration 0069 (UX-RCP-03) : vérifier un bulletin imprimé.
--
-- Un bulletin publié porte un code QR qui mène à une page publique. Le code est tiré au
-- sort à la publication (UUIDv4, 122 bits) et figé dans l'instantané : on ne devine ni
-- celui d'un autre élève, ni combien de bulletins l'école a publiés. Les bulletins
-- publiés avant cette migration n'en ont pas : leur contenu et leur empreinte ne
-- changent plus.

ALTER TABLE report_cards ADD COLUMN verification_code uuid;
CREATE UNIQUE INDEX report_cards_verification_unique
    ON report_cards (verification_code) WHERE verification_code IS NOT NULL;

-- La page publique ne connaît pas l'école. Cette fonction ne rend que des identifiants :
-- le bulletin se relit ensuite sous l'isolation de son établissement.
CREATE FUNCTION bulletin_a_verifier(p_code uuid)
RETURNS TABLE (tenant_id uuid, report_card_id uuid)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
    SELECT b.tenant_id, b.id
      FROM public.report_cards b
     WHERE b.verification_code = p_code AND b.status IN ('published', 'amended');
$$;
REVOKE ALL ON FUNCTION bulletin_a_verifier(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION bulletin_a_verifier(uuid) TO app_rw;
