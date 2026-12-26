import { relayerDepot } from "@/features/demandes/relais";

/** Dépôt d'une demande d'inscription d'école, sans session (FR-SAAS-001). */
export async function POST(request: Request): Promise<Response> {
  return relayerDepot(request);
}
